//! Read-only Linux physical disk, local mount and NVMe thermal readings.
//! Units: byte/s (diskstats sectors are always 512 bytes); bytes; degrees Celsius.
//! Missing or reset readings are None, never fabricated zeroes.
use std::{collections::{BTreeMap,BTreeSet}, ffi::{CString,OsString}, fs, os::unix::ffi::{OsStrExt,OsStringExt}, path::{Path,PathBuf}, time::Instant};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Counters { major:u32, minor:u32, read:u64, write:u64, sequence:Option<u64> }
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct DiskRate { pub read_bytes_sec:f64, pub write_bytes_sec:f64 }
#[derive(Clone,Debug,PartialEq)]
pub struct MountUsage {
    pub mount:PathBuf, pub source:String, pub filesystem:String,
    pub total_bytes:Option<u64>, pub used_bytes:Option<u64>, pub available_bytes:Option<u64>,
    /// User-visible percentage: used / (used + unprivileged available).
    pub used_pct:Option<f64>,
}
#[derive(Clone,Debug,PartialEq)]
pub struct NvmeTemperature {
    pub controller:String, pub sensor:String, pub celsius:Option<f64>,
}
#[derive(Clone,Debug,Default)]
pub struct DiskReading {
    /// All detected physical whole disks are present; invalid measurements have value None.
    pub disks:BTreeMap<String,Option<DiskRate>>,
    /// Present only if every physical disk has a valid rate and membership is unchanged.
    pub physical_total:Option<DiskRate>,
    pub mounts:Vec<MountUsage>,
    pub nvme:Vec<NvmeTemperature>,
}
#[derive(Default)]
pub struct DiskSampler { old:Option<BTreeMap<String,Option<Counters>>>, last:Option<Instant> }

fn read(path:impl AsRef<Path>)->Option<String>{fs::read_to_string(path).ok()}
fn physical(sys:&Path)->Option<BTreeSet<String>>{
    let mut names=BTreeSet::new();
    for entry in fs::read_dir(sys.join("class/block")).ok()? {
        let entry=entry.ok()?;
        let path=entry.path();
        // Exclude partitions and virtual devices (dm, md, loop, zram, RAM disks).
        if path.join("partition").exists() || !path.join("device").exists(){continue}
        let canonical=fs::canonicalize(&path).ok()?;
        if canonical.starts_with(sys.join("devices/virtual")) {continue}
        names.insert(entry.file_name().into_string().ok()?);
    }
    Some(names)
}
fn parse_diskstats(raw:&str)->BTreeMap<String,Counters>{
    raw.lines().filter_map(|line|{
        let p:Vec<&str>=line.split_whitespace().collect();
        if p.len()<14{return None}
        Some((p[2].to_owned(),Counters{major:p[0].parse().ok()?,minor:p[1].parse().ok()?,read:p[5].parse().ok()?,write:p[9].parse().ok()?,sequence:None}))
    }).collect()
}
fn snapshot(proc:&Path,sys:&Path)->Option<BTreeMap<String,Option<Counters>>>{
    let names=physical(sys)?;
    let raw=read(proc.join("diskstats"));
    let stats=raw.as_deref().map(parse_diskstats).unwrap_or_default();
    Some(names.into_iter().map(|name|{
        let mut c=stats.get(&name).copied();
        if let Some(ref mut c)=c {
            c.sequence=read(sys.join("class/block").join(&name).join("diskseq")).and_then(|n|n.trim().parse().ok());
        }
        (name,c)
    }).collect())
}
fn delta(a:Counters,b:Counters,seconds:f64)->Option<DiskRate>{
    if (a.major,a.minor,a.sequence)!=(b.major,b.minor,b.sequence)||!seconds.is_finite()||seconds<=0.0{return None}
    let r=b.read.checked_sub(a.read)? as f64*512.0/seconds;
    let w=b.write.checked_sub(a.write)? as f64*512.0/seconds;
    (r.is_finite()&&w.is_finite()).then_some(DiskRate{read_bytes_sec:r,write_bytes_sec:w})
}
fn rates(old:Option<&BTreeMap<String,Option<Counters>>>,new:&BTreeMap<String,Option<Counters>>,seconds:Option<f64>)->(BTreeMap<String,Option<DiskRate>>,Option<DiskRate>){
    let disks:BTreeMap<_,_>=new.iter().map(|(name,c)|{
        let value=old.and_then(|o|o.get(name)).copied().flatten().zip(*c).zip(seconds).and_then(|((a,b),dt)|delta(a,b,dt));
        (name.clone(),value)
    }).collect();
    let total=if disks.is_empty()||old.map(|a|a.keys().eq(new.keys()))!=Some(true){None}else{
        disks.values().try_fold(DiskRate{read_bytes_sec:0.0,write_bytes_sec:0.0},|sum,v|{
            let v=(*v)?;
            let r=sum.read_bytes_sec+v.read_bytes_sec;
            let w=sum.write_bytes_sec+v.write_bytes_sec;
            (r.is_finite()&&w.is_finite()).then_some(DiskRate{read_bytes_sec:r,write_bytes_sec:w})
        })
    };
    (disks,total)
}
/// mountinfo uses octal escaping for spaces, tabs, backslashes and newlines.
/// Preserve raw Unix bytes for paths, including non-UTF8 mount names.
fn unescape(raw:&[u8])->Option<OsString>{
    let mut out=Vec::new();let mut i=0;
    while i<raw.len(){
        if raw[i]==b'\\'{
            let d=raw.get(i+1..i+4)?;
            if !d.iter().all(|c|(b'0'..=b'7').contains(c)){return None}
            let n=(d[0]-b'0') as u16*64+(d[1]-b'0') as u16*8+(d[2]-b'0') as u16;
            if n==0||n>255{return None}
            out.push(n as u8);i+=4;
        }else{out.push(raw[i]);i+=1}
    }
    Some(OsString::from_vec(out))
}
fn mount_entries(raw:&[u8])->Vec<(PathBuf,String,String)>{
    // Only known local disk filesystems; never touch NFS/CIFS/FUSE/autofs mounts from polling.
    const LOCAL:&[&str]=&["btrfs","ext2","ext3","ext4","xfs","f2fs","vfat","msdos","exfat","ntfs3","jfs","reiserfs","bcachefs","nilfs2","zfs","udf","iso9660"];
    let mut out=BTreeMap::new();
    for line in raw.split(|b|*b==b'\n'){
        let fields:Vec<&[u8]>=line.split(|b|*b==b' ').collect();
        let Some(sep)=fields.iter().position(|f|*f==b"-") else {continue};
        if sep<6||fields.len()<sep+4{continue}
        let Ok(kind)=std::str::from_utf8(fields[sep+1])else{continue};
        let Some(path)=unescape(fields[4]).map(PathBuf::from)else{continue};
        let Some(source)=unescape(fields[sep+2])else{continue};
        // A later record for the same mount path can hide a previous local filesystem.
        // Remember the last visible type even when it is intentionally skipped.
        let source=source.to_string_lossy().into_owned();
        let local=LOCAL.contains(&kind)&&path.is_absolute()&&(source.starts_with("/dev/")||kind=="zfs");
        out.insert(path,local.then_some((source,kind.to_owned())));
    }
    out.into_iter().filter_map(|(path,v)|v.map(|(source,kind)|(path,source,kind))).collect()
}
fn usage_values(blocks:u64,free:u64,avail:u64,block_size:u64)->Option<(u64,u64,u64,Option<f64>)>{
    if blocks==0||block_size==0||avail>free||free>blocks{return None}
    let used=blocks.checked_sub(free)?;
    let denom=used.checked_add(avail)?;
    let pct=(denom>0).then(||100.0*used as f64/denom as f64);
    Some((blocks.checked_mul(block_size)?,used.checked_mul(block_size)?,avail.checked_mul(block_size)?,pct))
}
fn usage(path:&Path)->Option<(u64,u64,u64,Option<f64>)>{
    let path=CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s=std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: CString provides a valid NUL-terminated path; successful statvfs initializes s.
    if unsafe{libc::statvfs(path.as_ptr(),s.as_mut_ptr())}!=0{return None}
    let s=unsafe{s.assume_init()};
    let block_size=if s.f_frsize==0{s.f_bsize}else{s.f_frsize};
    usage_values(s.f_blocks as u64,s.f_bfree as u64,s.f_bavail as u64,block_size as u64)
}
fn mounts(proc:&Path)->Vec<MountUsage>{
    let Ok(raw)=fs::read(proc.join("self/mountinfo"))else{return Vec::new()};
    mount_entries(&raw).into_iter().map(|(mount,source,filesystem)|{
        let u=usage(&mount);
        MountUsage{mount,source,filesystem,total_bytes:u.map(|v|v.0),used_bytes:u.map(|v|v.1),available_bytes:u.map(|v|v.2),used_pct:u.and_then(|v|v.3)}
    }).collect()
}
fn millidegrees(raw:&str)->Option<f64>{
    let c=raw.trim().parse::<i64>().ok()? as f64/1000.0;
    // Reject invalid or plausible sentinel readings; do not turn them into 0 C.
    (-40.0..=150.0).contains(&c).then_some(c)
}
fn temperatures(sys:&Path)->Vec<NvmeTemperature>{
    let mut out=Vec::new();
    let Ok(entries)=fs::read_dir(sys.join("class/hwmon"))else{return out};
    for entry in entries.flatten(){
        let path=entry.path();
        if read(path.join("name")).as_deref().map(str::trim)!=Some("nvme"){continue}
        let controller=fs::canonicalize(path.join("device")).ok().and_then(|p|p.file_name().map(|n|n.to_string_lossy().into_owned())).unwrap_or_else(||entry.file_name().to_string_lossy().into_owned());
        let Ok(files)=fs::read_dir(&path)else{continue};
        for file in files.flatten(){
            let name=file.file_name().to_string_lossy().into_owned();
            let Some(n)=name.strip_prefix("temp").and_then(|x|x.strip_suffix("_input"))else{continue};
            if n.is_empty()||!n.bytes().all(|b|b.is_ascii_digit()){continue}
            let sensor=read(path.join(format!("temp{n}_label"))).map(|s|s.trim().to_owned()).filter(|s|!s.is_empty()).unwrap_or_else(||format!("temp{n}"));
            out.push(NvmeTemperature{controller:controller.clone(),sensor,celsius:read(file.path()).and_then(|s|millidegrees(&s))});
        }
    }
    out.sort_by(|a,b|(&a.controller,&a.sensor).cmp(&(&b.controller,&b.sensor)));
    out
}
impl DiskSampler{
    pub fn sample(&mut self)->DiskReading{self.sample_at(Path::new("/proc"),Path::new("/sys"),Instant::now())}
    pub fn sample_at(&mut self,proc:&Path,sys:&Path,now:Instant)->DiskReading{
        let new=snapshot(proc,sys);
        let elapsed=self.last.and_then(|t|now.checked_duration_since(t)).map(|t|t.as_secs_f64());
        let (disks,physical_total)=new.as_ref().map(|n|rates(self.old.as_ref(),n,elapsed)).unwrap_or_default();
        self.old=new; self.last=Some(now);
        DiskReading{disks,physical_total,mounts:mounts(proc),nvme:temperatures(sys)}
    }
}
#[cfg(test)]
mod tests{
 use super::*;
 fn c(r:u64,w:u64)->Counters{Counters{major:259,minor:0,read:r,write:w,sequence:Some(5)}}
 #[test]fn sectors_and_directions(){let d=parse_diskstats("259 0 nvme0n1 10 0 100 9 20 0 300 5 0 0 0\n");assert_eq!(d["nvme0n1"].read,100);assert_eq!(d["nvme0n1"].write,300);assert_eq!(delta(c(100,300),c(104,306),2.),Some(DiskRate{read_bytes_sec:1024.,write_bytes_sec:1536.}));}
 #[test]fn reset_and_hotplug(){assert_eq!(delta(c(100,300),c(99,301),1.),None);assert_eq!(delta(c(1,2),Counters{sequence:Some(6),..c(2,3)},1.),None);assert_eq!(delta(c(1,2),c(1,2),1.),Some(DiskRate{read_bytes_sec:0.,write_bytes_sec:0.}));assert_eq!(delta(c(1,2),c(2,3),0.),None);}
 #[test]fn no_partial_total(){let a=BTreeMap::from([("a".into(),Some(c(1,2))),("b".into(),Some(c(3,4)))]);let b=BTreeMap::from([("a".into(),Some(c(2,3))),("b".into(),None)]);let(r,t)=rates(Some(&a),&b,Some(1.));assert!(r["a"].is_some());assert!(r["b"].is_none()&&t.is_none());let b=BTreeMap::from([("a".into(),Some(c(2,3)))]);assert!(rates(Some(&a),&b,Some(1.)).1.is_none());assert!(rates(None,&a,Some(1.)).1.is_none());}
 #[test]fn local_mounts_only_and_escape(){let m=mount_entries(b"1 0 0:1 / /home\\040media rw - ext4 /dev/sda1 rw\n2 0 0:2 / /net rw - nfs server:/home rw\n3 0 0:3 / /old rw - ext4 /dev/sda2 rw\n4 0 0:4 / /old rw - tmpfs tmpfs rw\n");assert_eq!(m.len(),1);assert_eq!(m[0].0,PathBuf::from("/home media"));}
 #[test]fn capacity_and_reserved_blocks(){assert_eq!(usage_values(100,40,30,512),Some((51200,30720,15360,Some(100.*60./90.))));assert!(usage_values(100,40,41,512).is_none());assert!(usage_values(u64::MAX,0,0,512).is_none());}
 #[test]fn thermal_invalid(){assert_eq!(millidegrees("35600\n"),Some(35.6));assert_eq!(millidegrees("-273150"),None);assert_eq!(millidegrees("NaN"),None);}
 #[test]fn first_live_sample_unknown_rates(){let s=DiskSampler::default().sample();assert!(s.physical_total.is_none());assert!(s.disks.values().all(Option::is_none));}
}
