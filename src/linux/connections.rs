//! Open ports and connections, and which program owns each one.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Exposure {
    /// Wildcard or non-private binding; not proof of reachability.
    Network,
    /// Binding to a private or link-local address; routing/firewall may differ.
    Lan,
    /// Loopback binding in the current network namespace.
    Local,
    /// Legacy category retained for compatibility. A port number alone cannot
    /// identify temporary UDP sockets, so current observations never assign it.
    Temporary,
    /// Not listening.
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub proto: &'static str,
    pub local: IpAddr,
    pub local_port: u16,
    pub remote: IpAddr,
    pub remote_port: u16,
    pub state: &'static str,
    pub uid: u32,
    pub pid: Option<i32>,
    pub process: String,
    pub exposure: Exposure,
}

const STATES: [&str; 12] = [
    "?", "Established", "Connecting", "Handshake", "Closing (FIN 1)", "Closing (FIN 2)", "Time wait", "Closed", "Close wait", "Last ACK", "Listening", "Closing",
];

pub fn list() -> Result<Vec<Connection>, String> {
    let mut owners: HashMap<u64, i32> = HashMap::new();
    for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = p.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
        for f in std::fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten() {
            if let Ok(t) = std::fs::read_link(f.path())
                && let Some(i) = t.to_str().and_then(|t| t.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok())
            {
                owners.insert(i, pid);
            }
        }
    }
    // This is a snapshot of the current network namespace, not a firewall test.
    // A missing table or malformed row is an unavailable snapshot rather than
    // evidence that there are no listeners.
    list_with_tables(
        |path| std::fs::read_to_string(path),
        &owners,
        |pid| super::procs::stat(pid).map(|s| s.name),
    )
}

fn list_with_tables(
    mut read: impl FnMut(&str) -> std::io::Result<String>,
    owners: &HashMap<u64, i32>,
    mut process_name: impl FnMut(i32) -> Option<String>,
) -> Result<Vec<Connection>, String> {
    let mut out = vec![];
    for (file, proto) in [("tcp", "TCP"), ("tcp6", "TCP 6"), ("udp", "UDP"), ("udp6", "UDP 6")] {
        let path = format!("/proc/net/{file}");
        // Even NotFound is ambiguous (IPv6 unsupported, namespace or procfs
        // access issue); do not silently report an incomplete inventory.
        let s = read(&path).map_err(|e| format!("Cannot read {path}: {e}"))?;
        for (mut c, inode) in parse_table(&s, proto).map_err(|e| format!("{path}: {e}"))? {
            c.pid = owners.get(&inode).copied();
            c.process = c.pid.and_then(&mut process_name).unwrap_or_default();
            // Do not downgrade wildcard UDP binding based on ephemeral port
            // ranges or an unknown service name. Real services use those too.
            out.push(c);
        }
    }
    out.sort_by_key(|c| (c.exposure, c.local_port, c.proto));
    Ok(out)
}

/// Validate required table fields while allowing additional kernel columns.
fn parse_table(s: &str, proto: &'static str) -> Result<Vec<(Connection, u64)>, String> {
    let mut lines = s.lines();
    let header = lines.next().ok_or("Missing socket table header")?;
    let columns: Vec<_> = header.split_whitespace().collect();
    if columns.first() != Some(&"sl")
        || columns.get(1) != Some(&"local_address")
        || !matches!(columns.get(2), Some(&"rem_address") | Some(&"remote_address"))
        || columns.get(3) != Some(&"st")
        || !columns.contains(&"uid")
        || !columns.contains(&"inode")
    {
        return Err("Unrecognized socket table header".into());
    }
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row = parse(line, proto).ok_or_else(|| format!("Malformed socket row at line {}", i + 2))?;
        rows.push(row);
    }
    Ok(rows)
}

/// Addresses are hex words in the machine's own byte order.
fn addr(s: &str) -> Option<(IpAddr, u16)> {
    let (a, p) = s.split_once(':')?;
    if !matches!(a.len(), 8 | 32) || p.len() != 4 {
        return None;
    }
    let mut b = vec![];
    for i in (0..a.len()).step_by(8) {
        b.extend(u32::from_str_radix(a.get(i..i + 8)?, 16).ok()?.to_ne_bytes());
    }
    let ip = match b.len() {
        4 => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(b).ok()?)),
        16 => {
            let v6 = Ipv6Addr::from(<[u8; 16]>::try_from(b).ok()?);
            v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4)
        }
        _ => return None,
    };
    Some((ip, u16::from_str_radix(p, 16).ok()?))
}

fn exposure(ip: IpAddr) -> Exposure {
    if ip.is_loopback() {
        return Exposure::Local;
    }
    let private = match ip {
        // Multicast groups like mDNS stay on the local network.
        IpAddr::V4(v) => v.is_private() || v.is_link_local() || v.is_multicast(),
        IpAddr::V6(v) => (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    };
    if private { Exposure::Lan } else { Exposure::Network }
}

fn parse(line: &str, proto: &'static str) -> Option<(Connection, u64)> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let _: u32 = f.first()?.strip_suffix(':')?.parse().ok()?;
    let expected_addr_len = if proto.ends_with(" 6") { 32 } else { 8 };
    let local_field = f.get(1)?;
    let remote_field = f.get(2)?;
    if local_field.split_once(':')?.0.len() != expected_addr_len
        || remote_field.split_once(':')?.0.len() != expected_addr_len
        || f.get(3)?.len() != 2
    {
        return None;
    }
    let (local, local_port) = addr(local_field)?;
    let (remote, remote_port) = addr(remote_field)?;
    let st = usize::from_str_radix(f.get(3)?, 16).ok()?;
    let udp = proto.starts_with("UDP");
    // UDP has no listening state: a socket without a peer accepts from anyone.
    let listening = if udp { remote_port == 0 } else { st == 10 };
    Some((
        Connection {
            proto,
            local,
            local_port,
            remote,
            remote_port,
            state: if udp { if listening { "Open" } else { "Connected" } } else { STATES.get(st).unwrap_or(&"?") },
            uid: f.get(7)?.parse().ok()?,
            pid: None,
            process: String::new(),
            exposure: if listening { exposure(local) } else { Exposure::None },
        },
        f.get(9)?.parse().ok()?,
    ))
}

/// Names for ports people actually meet.
pub fn port_name(p: u16) -> &'static str {
    match p {
        22 => "SSH", 25 => "Mail (SMTP)", 53 => "DNS", 67 | 68 => "DHCP", 80 => "HTTP", 123 => "Time (NTP)", 137..=139 => "NetBIOS", 443 => "HTTPS",
        445 => "File sharing (SMB)", 546 | 547 => "DHCPv6", 631 => "Printing (CUPS)", 1714..=1764 => "KDE Connect", 1900 => "SSDP", 2049 => "NFS", 3000 => "Dev server",
        3306 => "MySQL", 3389 => "Remote Desktop", 5353 => "mDNS", 5355 => "LLMNR", 5432 => "PostgreSQL", 5900..=5905 => "VNC", 6379 => "Redis",
        8080 | 8000 => "HTTP (alt)", 8384 | 22000 | 21027 => "Syncthing", 11434 => "Ollama", 27036 | 27040 => "Steam", 41641 => "Tailscale", 51820 => "WireGuard", 53317 => "LocalSend",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_endian = "little")]
    fn proc_net_lines() {
        let l = "   0: 0100007F:0277 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 12345 1 0 100 0";
        let (c, inode) = parse(l, "TCP").unwrap();
        assert_eq!((c.local.to_string().as_str(), c.local_port, c.state, inode), ("127.0.0.1", 631, "Listening", 12345));
        assert_eq!(c.exposure, Exposure::Local);
        let l = "   1: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 0:0 00:0 0 0 0 7 1";
        assert_eq!(parse(l, "TCP 6").unwrap().0.exposure, Exposure::Network);
        let l = "   1: 0501A8C0:C000 08080808:01BB 01 0:0 00:0 0 1000 0 7 1";
        let c = parse(l, "TCP").unwrap().0;
        assert_eq!((c.local.to_string().as_str(), c.exposure), ("192.168.1.5", Exposure::None));
    }

    const HEADER: &str = "sl local_address rem_address st tx_queue rx_queue tr tm->when retrnsmt uid timeout inode";
    const HIGH_UDP: &str = "0: 00000000:C350 00000000:0000 07 0:0 00:0 0 1000 0 42 1";

    #[test]
    fn table_errors_are_not_empty_or_partial_results() {
        assert!(parse_table("", "TCP").is_err());
        assert!(parse_table("not a table header", "TCP").is_err());
        assert!(parse_table(HEADER, "TCP").unwrap().is_empty());
        let valid_then_invalid = format!("{HEADER}\n{HIGH_UDP}\nmalformed row");
        assert_eq!(parse_table(&valid_then_invalid, "UDP").unwrap_err(), "Malformed socket row at line 3");
        for fail in [std::io::ErrorKind::PermissionDenied, std::io::ErrorKind::NotFound, std::io::ErrorKind::Other] {
            let result = list_with_tables(
                |path| if path.ends_with("/udp6") { Err(std::io::Error::from(fail)) } else { Ok(HEADER.into()) },
                &HashMap::new(),
                |_| None,
            );
            assert!(result.unwrap_err().contains("/proc/net/udp6"));
        }
        let partial = list_with_tables(
            |path| if path.ends_with("/udp") { Ok(format!("{HEADER}\n{HIGH_UDP}")) } else if path.ends_with("/udp6") { Ok(format!("{HEADER}\ninvalid")) } else { Ok(HEADER.into()) },
            &HashMap::new(),
            |_| None,
        );
        assert!(partial.unwrap_err().contains("Malformed socket row"));
        let empty = list_with_tables(|_| Ok(HEADER.into()), &HashMap::new(), |_| None);
        assert!(empty.unwrap().is_empty());
    }

    #[test]
    fn high_udp_listener_keeps_binding_scope_even_with_known_owner() {
        let owners = HashMap::from([(42, 321)]);
        let rows = list_with_tables(
            |path| if path.ends_with("/udp") { Ok(format!("{HEADER}\n{HIGH_UDP}")) } else { Ok(HEADER.into()) },
            &owners,
            |_| Some("fixture-service".into()),
        ).unwrap();
        assert_eq!(rows.len(), 1);
        let c = &rows[0];
        assert_eq!((c.local_port, c.state, c.pid, c.exposure), (50000, "Open", Some(321), Exposure::Network));
        assert_eq!(c.process, "fixture-service");
        assert!(parse_table(&format!("{HEADER}\n{HIGH_UDP}"), "UDP 6").is_err());
        assert!(parse_table(&format!("{HEADER}\n{}", HIGH_UDP.replace("C350", "350")), "UDP").is_err());
        assert_eq!(parse_table(&HEADER.replace("rem_address", "remote_address"), "TCP 6").unwrap(), vec![]);
    }

    #[test]
    fn binding_scope_is_not_a_reachability_claim() {
        assert_eq!(exposure("0.0.0.0".parse().unwrap()), Exposure::Network);
        assert_eq!(exposure("::".parse().unwrap()), Exposure::Network);
        assert_eq!(exposure("127.0.0.1".parse().unwrap()), Exposure::Local);
        assert_eq!(exposure("::1".parse().unwrap()), Exposure::Local);
        assert_eq!(exposure("192.168.1.2".parse().unwrap()), Exposure::Lan);
        assert_eq!(exposure("fd00::2".parse().unwrap()), Exposure::Lan);
    }

    #[test]
    fn finds_our_own_listener() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let all = list().unwrap();
        let c = all.iter().find(|c| c.local_port == port && c.state == "Listening").unwrap();
        assert_eq!(c.pid, Some(std::process::id() as i32));
    }
}
