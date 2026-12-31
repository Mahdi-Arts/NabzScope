//! Facts about the machine, plus storage and network details.

use super::{cpu_list, dir, file_name, read, read_num, run};
use crate::fmt;
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct CpuFacts {
    pub model: String,
    pub sockets: u32,
    pub cores: u32,
    pub threads: u32,
    pub l1: Option<u64>,
    pub l2: Option<u64>,
    pub l3: Option<u64>,
    pub virtualization: String,
    pub hypervisor: Option<String>,
    pub features: Vec<&'static str>,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryFacts {
    /// Empty with a reason when the firmware table isn't readable.
    pub modules: Vec<MemoryModule>,
    pub slots: u32,
    pub denied: bool,
    pub missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryModule {
    pub size: u64,
    pub kind: String,
    pub form: String,
    pub speed: u32,
    pub maker: String,
    pub part: String,
    pub slot: String,
}

#[derive(Clone, Debug)]
pub struct DiskFacts {
    pub name: String,
    pub model: String,
    pub size: u64,
    pub kind: String,
    pub removable: bool,
    pub system: bool,
    pub mounts: Vec<Mount>,
    /// (label, value) pairs from SMART, or why there are none.
    pub smart: Result<Vec<(String, String)>, String>,
    pub healthy: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mount {
    pub path: String,
    pub fs: String,
    pub size: u64,
    pub used: u64,
}

#[derive(Clone, Debug, Default)]
pub struct NetFacts {
    pub name: String,
    pub kind: String,
    pub mac: String,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub speed: Option<String>,
    /// Kernel operstate only; unknown is not a confirmed link or internet connection.
    pub up: Option<bool>,
    pub wifi: Vec<(String, String)>,
    pub driver: String,
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub sections: Vec<Section>,
    pub cpu: CpuFacts,
    pub memory: MemoryFacts,
    pub disks: Vec<DiskFacts>,
    pub nets: Vec<NetFacts>,
}

pub fn gather() -> Result<Facts, String> {
    let (cpu, memory, disks, nets) = (cpu(), memory(), disks(), nets());
    let mut f = Facts { cpu, memory, disks, nets, sections: vec![] };
    f.sections = sections(&f);
    Ok(f)
}

fn cache_total(level: &str, cpus: &[usize]) -> Option<u64> {
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    for c in cpus {
        for i in dir(format!("/sys/devices/system/cpu/cpu{c}/cache")) {
            if read(i.join("level")).as_deref() != Some(level) {
                continue;
            }
            let key = (read(i.join("type")), read(i.join("shared_cpu_list")));
            if seen.insert(key) {
                let s = read(i.join("size"))?;
                let n: u64 = s.trim_end_matches(['K', 'M']).parse().ok()?;
                total += n * if s.ends_with('M') { 1 << 20 } else { 1 << 10 };
            }
        }
    }
    (total > 0).then_some(total)
}

fn cpu() -> CpuFacts {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let get = |k: &str| info.lines().find_map(|l| l.split_once(':').filter(|(a, _)| a.trim() == k).map(|(_, v)| v.trim().to_owned()));
    let flags = get("flags").or_else(|| get("Features")).unwrap_or_default();
    let flags: Vec<&str> = flags.split(' ').collect();
    let has = |f: &str| flags.contains(&f);
    let cpus = read("/sys/devices/system/cpu/online").map(|s| cpu_list(&s)).unwrap_or_default();
    let topo = |f: &str| -> std::collections::HashSet<String> { cpus.iter().filter_map(|c| read(format!("/sys/devices/system/cpu/cpu{c}/topology/{f}"))).collect() };
    CpuFacts {
        model: get("model name").or_else(|| get("Model")).or_else(|| read("/proc/device-tree/model")).unwrap_or_else(|| std::env::consts::ARCH.into()).trim_end_matches('\0').into(),
        sockets: topo("physical_package_id").len().max(1) as u32,
        cores: topo("thread_siblings_list").len().max(1) as u32,
        threads: cpus.len() as u32,
        l1: cache_total("1", &cpus),
        l2: cache_total("2", &cpus),
        l3: cache_total("3", &cpus),
        virtualization: if has("svm") { "AMD-V" } else if has("vmx") { "Intel VT-x" } else if std::path::Path::new("/dev/kvm").exists() { "KVM" } else { "Not available" }.into(),
        hypervisor: has("hypervisor").then(|| run("systemd-detect-virt", &["--vm"]).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "Yes".into())),
        features: [("aes", "AES"), ("sha_ni", "SHA"), ("avx", "AVX"), ("avx2", "AVX2"), ("avx512f", "AVX-512"), ("fma", "FMA"), ("asimd", "NEON"), ("sve", "SVE")]
            .iter()
            .filter(|(f, _)| has(f))
            .map(|(_, n)| *n)
            .collect(),
    }
}

fn memory() -> MemoryFacts {
    match std::fs::read("/sys/firmware/dmi/tables/DMI") {
        Ok(t) => {
            let (modules, slots) = parse_dmi(&t);
            MemoryFacts { modules, slots, ..Default::default() }
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => MemoryFacts { denied: true, ..Default::default() },
        Err(_) => MemoryFacts { missing: true, ..Default::default() },
    }
}

/// SMBIOS "Memory Device" records (type 17).
fn parse_dmi(t: &[u8]) -> (Vec<MemoryModule>, u32) {
    let (mut v, mut slots, mut i) = (vec![], 0, 0);
    while i + 4 <= t.len() {
        let (kind, len) = (t[i], t[i + 1] as usize);
        if len < 4 || i + len > t.len() {
            break;
        }
        let rec = &t[i..i + len];
        // Strings follow the record and end with an empty one.
        let mut j = i + len;
        let mut strings = vec![];
        while j < t.len() && t[j] != 0 {
            let end = t[j..].iter().position(|b| *b == 0).map_or(t.len(), |e| j + e);
            strings.push(String::from_utf8_lossy(&t[j..end]).trim().to_owned());
            j = end + 1;
        }
        i = if strings.is_empty() { j + 2 } else { j + 1 };
        if kind == 127 {
            break;
        }
        if kind != 17 {
            continue;
        }
        slots += 1;
        let u16at = |o: usize| rec.get(o..o + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let u32at = |o: usize| rec.get(o..o + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let text = |o: usize| rec.get(o).and_then(|n| strings.get((*n as usize).checked_sub(1)?)).cloned().unwrap_or_default();
        let size = match u16at(0x0c) {
            0 | 0xffff => continue,
            0x7fff => (u32at(0x1c) as u64) << 20,
            s if s & 0x8000 != 0 => ((s & 0x7fff) as u64) << 10,
            s => (s as u64) << 20,
        };
        let speed = match u16at(0x20) {
            0 => u16at(0x15),
            s => s,
        };
        v.push(MemoryModule {
            size,
            kind: match rec.get(0x12).copied().unwrap_or(0) {
                0x18 => "DDR3",
                0x1a => "DDR4",
                0x1b => "LPDDR",
                0x1c => "LPDDR2",
                0x1d => "LPDDR3",
                0x1e => "LPDDR4",
                0x20 | 0x21 => "HBM",
                0x22 => "DDR5",
                0x23 => "LPDDR5",
                _ => "Unknown",
            }
            .into(),
            form: match rec.get(0x0e).copied().unwrap_or(0) {
                0x09 => "DIMM",
                0x0d => "SODIMM",
                0x0b => "Soldered (row of chips)",
                0x10 => "Die",
                _ => "Other",
            }
            .into(),
            speed: if speed == 0xffff { u32at(0x54) } else { speed as u32 },
            slot: text(0x10),
            maker: text(0x17),
            part: text(0x1a),
        });
    }
    (v, slots)
}

fn disks() -> Vec<DiskFacts> {
    let Ok(out) = run("lsblk", &["-J", "-b", "-o", "NAME,SIZE,TYPE,FSTYPE,MOUNTPOINTS,MODEL,ROTA,RM,TRAN,FSSIZE,FSUSED"]) else { return vec![] };
    let v: Value = serde_json::from_str(&out).unwrap_or_default();
    let ud = run("busctl", &["--json=short", "call", "org.freedesktop.UDisks2", "/org/freedesktop/UDisks2", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects"])
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    v["blockdevices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["type"] == "disk" && !["zram", "loop"].iter().any(|p| d["name"].as_str().unwrap_or("").starts_with(p)) && num(&d["size"]) > 0)
        .map(|d| {
            let name = d["name"].as_str().unwrap_or("").to_owned();
            let mut mounts = vec![];
            walk_mounts(d, &mut mounts);
            let rota = d["rota"] == true || d["rota"] == "1";
            let tran = d["tran"].as_str().unwrap_or("").to_uppercase();
            let (healthy, smart) = smart(ud.as_ref(), &name);
            DiskFacts {
                model: d["model"].as_str().unwrap_or("Unknown drive").trim().into(),
                size: num(&d["size"]),
                kind: if tran == "NVME" { "NVMe SSD".into() } else { format!("{tran} {}", if rota { "hard disk" } else { "SSD / flash" }).trim().into() },
                removable: d["rm"] == true || d["rm"] == "1",
                system: mounts.iter().any(|m| m.path == "/" || m.path == "/boot"),
                mounts,
                smart,
                healthy,
                name,
            }
        })
        .collect()
}

fn num(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}

fn walk_mounts(d: &Value, out: &mut Vec<Mount>) {
    let mut paths: Vec<&str> = d["mountpoints"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // One filesystem can be mounted many times (btrfs subvolumes): show it once, by its main path.
    paths.sort_by_key(|p| (*p != "/", p.len()));
    if let Some(p) = paths.first() {
        out.push(Mount { path: p.to_string(), fs: d["fstype"].as_str().unwrap_or("").into(), size: num(&d["fssize"]), used: num(&d["fsused"]) });
    }
    for c in d["children"].as_array().into_iter().flatten() {
        walk_mounts(c, out);
    }
}

type Smart = (Option<bool>, Result<Vec<(String, String)>, String>);

/// Drive health through UDisks2, which reads SMART as root on our behalf.
fn smart(objects: Option<&Value>, disk: &str) -> Smart {
    let none = |s: &str| (None, Err(s.to_owned()));
    let Some(map) = objects.and_then(|o| o["data"].get(0)?.as_object()) else { return none("Drive health needs UDisks2, which isn't running.") };
    let Some(drive) = map.get(&format!("/org/freedesktop/UDisks2/block_devices/{disk}")).and_then(|b| b["org.freedesktop.UDisks2.Block"]["Drive"]["data"].as_str()) else {
        return none("This drive doesn't report its health.");
    };
    let d = &map[drive];
    let mut rows = vec![];
    let hours = |h: u64| format!("{} h ({} days)", fmt::thousands(h), h / 24);
    if let Some(n) = d.get("org.freedesktop.UDisks2.NVMe.Controller") {
        if n["SmartUpdated"]["data"].as_u64().unwrap_or(0) == 0 {
            return none("The drive hasn't reported its health yet.");
        }
        let warn: Vec<&str> = n["SmartCriticalWarning"]["data"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        rows.push(("Health".into(), if warn.is_empty() { "Good".into() } else { format!("Warning: {}", warn.join(", ")) }));
        rows.push(("Powered on".into(), hours(n["SmartPowerOnHours"]["data"].as_u64().unwrap_or(0))));
        if let Some(k) = n["SmartTemperature"]["data"].as_f64().filter(|k| *k > 0.0) {
            rows.push(("Temperature".into(), format!("{:.0} °C", k - 273.15)));
        }
        if let Some(r) = n["NVMeRevision"]["data"].as_str() {
            rows.push(("NVMe version".into(), r.into()));
        }
        // Wear, spare blocks and unsafe shutdowns come from a separate call.
        if let Some(a) = run("busctl", &["--json=short", "call", "org.freedesktop.UDisks2", drive, "org.freedesktop.UDisks2.NVMe.Controller", "SmartGetAttributes", "a{sv}", "0"])
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        {
            let a = &a["data"][0];
            let g = |k: &str| a[k]["data"].as_u64();
            if let Some(p) = g("percent_used") {
                rows.push(("Wear".into(), format!("{p}% of rated life used")));
            }
            if let Some(p) = g("avail_spare") {
                rows.push(("Spare blocks".into(), format!("{p}%")));
            }
            for (k, l) in [("total_data_written", "Written in its life"), ("total_data_read", "Read in its life")] {
                if let Some(b) = g(k) {
                    rows.push((l.into(), fmt::bytes(b)));
                }
            }
            for (k, l) in [("power_cycles", "Power cycles"), ("unsafe_shutdowns", "Unsafe shutdowns"), ("media_errors", "Media errors")] {
                if let Some(b) = g(k) {
                    rows.push((l.into(), fmt::thousands(b)));
                }
            }
        }
        return (Some(warn.is_empty()), Ok(rows));
    }
    if let Some(a) = d.get("org.freedesktop.UDisks2.Drive.Ata").filter(|a| a["SmartSupported"]["data"] == true) {
        if a["SmartUpdated"]["data"].as_u64().unwrap_or(0) == 0 {
            return none("The drive hasn't reported its health yet.");
        }
        let failing = a["SmartFailing"]["data"] == true;
        rows.push(("Health".into(), if failing { "Failing: back up now".into() } else { "Good".into() }));
        rows.push(("Powered on".into(), hours(a["SmartPowerOnSeconds"]["data"].as_u64().unwrap_or(0) / 3600)));
        if let Some(k) = a["SmartTemperature"]["data"].as_f64().filter(|k| *k > 0.0) {
            rows.push(("Temperature".into(), format!("{:.0} °C", k - 273.15)));
        }
        if let Some(b) = a["SmartNumBadSectors"]["data"].as_i64().filter(|b| *b >= 0) {
            rows.push(("Bad sectors".into(), b.to_string()));
        }
        return (Some(!failing), Ok(rows));
    }
    none("This drive doesn't report its health.")
}

fn link_up(state: Option<&str>) -> Option<bool> {
    match state {
        Some("up") => Some(true),
        Some("down" | "lowerlayerdown" | "notpresent") => Some(false),
        _ => None,
    }
}

// The kernel may expose SPEED_UNKNOWN as -1 or U32_MAX.
fn link_speed(speed: Option<i64>) -> Option<String> {
    let speed = speed.filter(|s| (1..u32::MAX as i64).contains(s))?;
    Some(if speed >= 1000 { format!("{} Gbit/s", speed as f64 / 1000.0) } else { format!("{speed} Mbit/s") })
}

fn add_net_address(n: &mut NetFacts, a: &Value) {
    let Some(ip) = a["local"].as_str() else { return };
    let list = match a["family"].as_str() {
        Some("inet") if ip.parse::<std::net::Ipv4Addr>().is_ok() => &mut n.ipv4,
        Some("inet6") if ip.parse::<std::net::Ipv6Addr>().is_ok() => &mut n.ipv6,
        _ => return,
    };
    if !list.iter().any(|v| v == ip) {
        list.push(ip.to_owned());
    }
}

fn nets() -> Vec<NetFacts> {
    let ips: Value = run("ip", &["-j", "addr"]).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    dir("/sys/class/net")
        .into_iter()
        .filter(|d| file_name(d) != "lo")
        .map(|d| {
            let name = file_name(&d);
            let mut n = NetFacts {
                mac: read(d.join("address")).unwrap_or_default(),
                up: link_up(read(d.join("operstate")).as_deref()),
                speed: link_speed(read_num::<i64>(d.join("speed"))),
                driver: std::fs::read_link(d.join("device/driver")).map(|p| file_name(&p)).unwrap_or_default(),
                kind: if d.join("wireless").exists() || d.join("phy80211").exists() {
                    "Wi-Fi"
                } else if name.starts_with("tailscale") || name.starts_with("wg") || name.starts_with("tun") {
                    "VPN"
                } else if d.join("bridge").exists() {
                    "Bridge"
                } else if name.starts_with("veth") {
                    "Container"
                } else if d.join("device").exists() {
                    "Ethernet"
                } else {
                    "Virtual"
                }
                .into(),
                ..Default::default()
            };
            for i in ips.as_array().into_iter().flatten().filter(|i| i["ifname"] == name.as_str()) {
                for a in i["addr_info"].as_array().into_iter().flatten() {
                    add_net_address(&mut n, a);
                }
            }
            if n.kind == "Wi-Fi" {
                n.wifi = wifi(&name);
            }
            n.name = name;
            n
        })
        .collect()
}

fn wifi(dev: &str) -> Vec<(String, String)> {
    run("iw", &["dev", dev, "link"]).map(|s| parse_wifi(&s)).unwrap_or_default()
}

fn wifi_band(s: &str) -> Option<String> {
    let f: u32 = s.parse().ok()?;
    let band = match f {
        2400..=2500 => "2.4 GHz",
        4900..=5924 => "5 GHz",
        5925..=7125 => "6 GHz",
        57000..=71000 => "60 GHz",
        _ => return None,
    };
    Some(format!("{band} ({f} MHz)"))
}

fn wifi_signal(s: &str) -> Option<String> {
    let mut fields = s.split_whitespace();
    let n = fields.next()?;
    let value: f64 = n.parse().ok()?;
    if !value.is_finite() || fields.next()? != "dBm" || fields.next().is_some() {
        return None;
    }
    let q = match value {
        v if v >= -55.0 => "excellent",
        v if v >= -67.0 => "good",
        v if v >= -75.0 => "fair",
        _ => "weak",
    };
    Some(format!("{n} dBm ({q})"))
}

fn wifi_bitrate(s: &str) -> Option<String> {
    let mut fields = s.split_whitespace();
    let n = fields.next()?;
    let value: f64 = n.parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    // iw appends PHY details after the rate; retain the real rate unit.
    let unit = match fields.next()? {
        "Bit/s" | "bit/s" => "bit/s",
        "KBit/s" | "kbit/s" => "kbit/s",
        "MBit/s" | "Mbit/s" => "Mbit/s",
        "GBit/s" | "Gbit/s" => "Gbit/s",
        _ => return None,
    };
    Some(format!("{n} {unit}"))
}

fn parse_wifi(s: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    // Never report stray fields from a response marked disconnected.
    if s.lines().any(|l| l.trim() == "Not connected.") {
        return v;
    }
    for l in s.lines().map(str::trim) {
        let Some((k, x)) = l.split_once(':') else { continue };
        let x = x.trim();
        let (label, value) = match k {
            "SSID" if !x.is_empty() => ("Network", Some(x.to_owned())),
            "freq" => ("Band", wifi_band(x)),
            "signal" => ("Signal", wifi_signal(x)),
            "tx bitrate" => ("Send link speed", wifi_bitrate(x)),
            "rx bitrate" => ("Receive link speed", wifi_bitrate(x)),
            _ => continue,
        };
        if let Some(value) = value {
            v.push((label.into(), value));
        }
    }
    v
}

/// "root (sudo: alice)" when started through sudo, pkexec or doas.
pub fn running_as() -> String {
    let me = super::procs::user_name(unsafe { libc::geteuid() });
    let by = std::env::var("SUDO_USER")
        .map(|u| format!("sudo: {u}"))
        .or_else(|_| std::env::var("PKEXEC_UID").map(|u| format!("pkexec: {}", u.parse().map(super::procs::user_name).unwrap_or(u))))
        .or_else(|_| std::env::var("DOAS_USER").map(|u| format!("doas: {u}")));
    match by {
        Ok(b) => format!("{me} ({b})"),
        Err(_) => me,
    }
}

fn sections(f: &Facts) -> Vec<Section> {
    let os = read("/etc/os-release").unwrap_or_default();
    let osr = |k: &str| os.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(|v| v.trim_matches('"').to_owned());
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let dmi = |k: &str| read(format!("/sys/class/dmi/id/{k}")).filter(|v| !v.is_empty() && !v.contains("O.E.M") && v != "Default string" && v != "System Product Name");
    let mut v: Vec<Section> = vec![];
    let mut add = |title: &str, rows: Vec<(&str, Option<String>)>| {
        let rows: Vec<_> = rows.into_iter().filter_map(|(k, v)| Some((k.to_owned(), v?))).collect();
        if !rows.is_empty() {
            v.push(Section { title: title.into(), rows });
        }
    };
    add(
        "System",
        vec![
            ("Computer name", read("/proc/sys/kernel/hostname")),
            ("Operating system", osr("PRETTY_NAME")),
            ("Version", osr("VERSION_ID").or_else(|| osr("BUILD_ID"))),
            ("Kernel", read("/proc/sys/kernel/osrelease")),
            ("Architecture", Some(std::env::consts::ARCH.into())),
            ("Desktop", env("XDG_CURRENT_DESKTOP")),
            ("Session", env("XDG_SESSION_TYPE")),
            ("Shell", env("SHELL")),
            ("Service manager", Some(format!("{:?}", super::services::init()))),
            ("Running as", Some(running_as())),
        ],
    );
    let c = &f.cpu;
    let b = |v: Option<u64>| v.map(fmt::bytes);
    add(
        "Processor",
        vec![
            ("Model", Some(c.model.clone())),
            ("Sockets", Some(c.sockets.to_string())),
            ("Cores", Some(c.cores.to_string())),
            ("Logical processors", Some(c.threads.to_string())),
            ("L1 cache", b(c.l1)),
            ("L2 cache", b(c.l2)),
            ("L3 cache", b(c.l3)),
            ("Virtualization", Some(c.virtualization.clone())),
            ("Virtual machine", Some(c.hypervisor.clone().unwrap_or_else(|| "No".into()))),
            ("Instructions", (!c.features.is_empty()).then(|| c.features.join(", "))),
        ],
    );
    let m = &f.memory;
    let first = m.modules.first();
    let locked = |v: Option<String>| if m.denied { Some("Access restricted (see docs/linux-permissions.md)".to_owned()) } else if m.missing { None } else { v };
    add(
        "Memory",
        vec![
            ("Installed", read("/proc/meminfo").and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|k| format!("{} usable", fmt::bytes(k * 1024)))),
            ("Type", locked(first.map(|x| x.kind.clone()))),
            ("Speed", locked(first.map(|x| format!("{} MT/s", x.speed)))),
            ("Form factor", locked(first.map(|x| x.form.clone()))),
            ("Slots used", locked(Some(format!("{} of {}", m.modules.len(), m.slots)))),
        ],
    );
    for (i, x) in m.modules.iter().enumerate() {
        add(&format!("Memory module {}", i + 1), vec![("Slot", Some(x.slot.clone())), ("Size", Some(fmt::bytes(x.size))), ("Maker", Some(x.maker.clone())), ("Part number", Some(x.part.clone()))]);
    }
    add(
        "Motherboard and firmware",
        vec![
            ("Computer maker", dmi("sys_vendor")),
            ("Computer model", dmi("product_name")),
            ("Board maker", dmi("board_vendor")),
            ("Board", dmi("board_name")),
            ("BIOS maker", dmi("bios_vendor")),
            ("BIOS version", dmi("bios_version")),
            ("BIOS date", dmi("bios_date")),
            ("Boot mode", Some(if std::path::Path::new("/sys/firmware/efi").exists() { "UEFI" } else { "Legacy BIOS" }.into())),
            ("Secure Boot", secure_boot()),
        ],
    );
    let gpus = super::gpu::GpuSampler::new().sample(None, &[]);
    for (i, g) in gpus.iter().enumerate() {
        add(&format!("Graphics {i}"), vec![("Model", Some(g.name.clone())), ("Driver", Some(g.driver.clone())), ("Dedicated memory", b(g.vram_total)), ("Shared memory", b(g.shared_total))]);
    }
    for d in dir("/sys/class/drm").iter().filter(|d| read(d.join("status")).as_deref() == Some("connected")) {
        add(&format!("Display {}", file_name(d).split_once('-').map_or("", |x| x.1)), vec![("Largest mode", read(d.join("modes")).and_then(|m| m.lines().next().map(str::to_owned)))]);
    }
    for d in &f.disks {
        add(&format!("Drive {}", d.name), vec![("Model", Some(d.model.clone())), ("Capacity", Some(fmt::bytes(d.size))), ("Type", Some(d.kind.clone()))]);
    }
    v
}

fn secure_boot() -> Option<String> {
    let v = dir("/sys/firmware/efi/efivars").into_iter().find(|p| file_name(p).starts_with("SecureBoot-"))?;
    Some(if std::fs::read(v).ok()?.last() == Some(&1) { "On" } else { "Off" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_state_does_not_invent_connectivity() {
        assert_eq!(link_up(Some("up")), Some(true));
        for s in ["down", "lowerlayerdown", "notpresent"] {
            assert_eq!(link_up(Some(s)), Some(false));
        }
        for s in ["unknown", "testing", "dormant", "unexpected", ""] {
            assert_eq!(link_up(Some(s)), None);
        }
        assert_eq!(link_up(None), None);
    }

    #[test]
    fn link_speed_rejects_unknown_values() {
        for n in [-1, 0, u32::MAX as i64, i64::MAX] {
            assert_eq!(link_speed(Some(n)), None);
        }
        assert_eq!(link_speed(None), None);
        assert_eq!(link_speed(Some(100)), Some("100 Mbit/s".into()));
        assert_eq!(link_speed(Some(2500)), Some("2.5 Gbit/s".into()));
    }

    #[test]
    fn net_addresses_require_matching_families() {
        let mut n = NetFacts::default();
        for a in [
            serde_json::json!({"family":"inet","local":"192.0.2.1"}),
            serde_json::json!({"family":"inet","local":"192.0.2.1"}),
            serde_json::json!({"family":"inet6","local":"2001:db8::1"}),
            serde_json::json!({"family":"inet6","local":"192.0.2.2"}),
            serde_json::json!({"family":"inet","local":"2001:db8::2"}),
            serde_json::json!({"family":"alien","local":"2001:db8::3"}),
            serde_json::json!({"family":"inet6","local":""}),
            serde_json::json!({"family":"inet"}),
            serde_json::json!({"local":"2001:db8::4"}),
        ] {
            add_net_address(&mut n, &a);
        }
        assert_eq!(n.ipv4, vec!["192.0.2.1"]);
        assert_eq!(n.ipv6, vec!["2001:db8::1"]);
    }

    #[test]
    fn wifi_parser_rejects_fabricated_metadata() {
        let bad = "freq: unknown\nfreq: NaN\nfreq: 0\nfreq: 90000\nsignal: NaN dBm\nsignal: -63\nsignal: -63 dB\nsignal: Inf dBm\ntx bitrate: unknown\ntx bitrate: 0 MBit/s\nrx bitrate: -1 MBit/s\nrx bitrate: 1 nonsense";
        assert!(parse_wifi(bad).is_empty());
        assert!(parse_wifi("Not connected.\nfreq: 5180").is_empty());
        let ok = "Connected to 02:00:00:00:00:01 (on fixture)\nSSID: Test:network\nfreq: 5180\nsignal: -63 dBm\ntx bitrate: 72.2 MBit/s MCS 7\nrx bitrate: 1 GBit/s";
        assert_eq!(parse_wifi(ok), vec![
            ("Network".to_owned(), "Test:network".to_owned()),
            ("Band".to_owned(), "5 GHz (5180 MHz)".to_owned()),
            ("Signal".to_owned(), "-63 dBm (good)".to_owned()),
            ("Send link speed".to_owned(), "72.2 Mbit/s".to_owned()),
            ("Receive link speed".to_owned(), "1 Gbit/s".to_owned()),
        ]);
        assert_eq!(wifi_band("60480"), Some("60 GHz (60480 MHz)".into()));
    }

    #[test]
    fn dmi_memory() {
        // Record type 17, 0x22 bytes, then its strings.
        let mut r = vec![0u8; 0x22];
        (r[0], r[1]) = (17, 0x22);
        r[0x0c..0x0e].copy_from_slice(&8192u16.to_le_bytes());
        (r[0x0e], r[0x10], r[0x12], r[0x17], r[0x1a]) = (0x0d, 1, 0x22, 2, 3);
        r[0x15..0x17].copy_from_slice(&5600u16.to_le_bytes());
        r[0x20..0x22].copy_from_slice(&4800u16.to_le_bytes());
        let mut empty = r.clone();
        empty[0x0c] = 0;
        empty[0x0d] = 0;
        let mut t = r;
        t.extend(b"DIMM 0\0Maker\0PART \0\0");
        t.extend(&empty);
        t.extend(b"DIMM 1\0\0");
        t.extend([127, 4, 0, 0, 0, 0]);
        let (m, slots) = parse_dmi(&t);
        assert_eq!((m.len(), slots), (1, 2));
        assert_eq!(m[0], MemoryModule { size: 8 << 30, kind: "DDR5".into(), form: "SODIMM".into(), speed: 4800, maker: "Maker".into(), part: "PART".into(), slot: "DIMM 0".into() });
        parse_dmi(&[17, 200, 0]); // Truncated tables must not panic.
    }
}
