//! Read-only bounded process and CPU samplers. No subprocesses or privileged access.
//! The caller must call ProcessSampler::sample only while its popup is open, and
//! call pause when the popup closes. CPU per process is percent of one logical CPU.
use std::{collections::BTreeMap,fs,path::Path,time::Instant};

pub const MAX_PROCESSES: usize = 4096;
const TOP:usize=5;
#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord)]
struct Identity { pid:u32, start_ticks:u64 }
#[derive(Clone,Debug)]
struct Process { id:Identity, name:String, cpu_ticks:u64, rss_pages:Option<u64> }
#[derive(Clone,Debug,PartialEq)]
pub struct TopProcess {
    pub pid:u32, pub start_ticks:u64, pub name:String,
    /// Percentage of one logical CPU; a multithreaded process may exceed 100%.
    pub cpu_pct:Option<f64>,
    /// Resident Set Size in bytes, including shared pages.
    pub rss_bytes:Option<u64>,
}
#[derive(Clone,Debug,Default)]
pub struct ProcessReading {
    pub cpu:Vec<TopProcess>, pub memory:Vec<TopProcess>,
    /// True if the configured scan cap was reached or a directory entry failed.
    pub scan_partial:bool,
    /// Number of PID directories whose stat records could not be read or parsed.
    /// Processes may exit during a scan; this is not proof of a host error.
    pub unavailable_count:usize,
    pub sampled_count:usize,
}
fn read_process(raw:&str,expected:u32)->Option<Process>{
    // comm can contain spaces and closing parentheses, even newline. The final
    // ") " separates comm from the fixed numeric/stat fields; never split comm.
    let (prefix,rest)=raw.rsplit_once(") ")?;
    let (pid,name)=prefix.split_once(" (")?;
    let pid=pid.trim().parse::<u32>().ok()?;
    if pid!=expected{return None}
    let fields:Vec<&str>=rest.split_whitespace().collect();
    // fields[0] = stat field 3; utime=14 stime=15 starttime=22 rss=24.
    if fields.len()<22{return None}
    if fields[0].len()!=1{return None}
    let cpu_ticks=fields[11].parse::<u64>().ok()?.checked_add(fields[12].parse().ok()?)?;
    let start_ticks=fields[19].parse().ok()?;
    let rss_pages=fields[21].parse::<i64>().ok().and_then(|v|u64::try_from(v).ok());
    let name=name.chars().map(|c|if c.is_control(){' '}else{c}).collect();
    Some(Process{id:Identity{pid,start_ticks},name,cpu_ticks,rss_pages})
}
fn sysconf(which:libc::c_int)->Option<u64>{
    // SAFETY: sysconf is a read-only libc query, using a defined _SC_* identifier.
    let n=unsafe{libc::sysconf(which)};
    u64::try_from(n).ok().filter(|n|*n>0)
}
fn process_cpu(old:u64,new:u64,elapsed:f64,hz:u64)->Option<f64>{
    if !elapsed.is_finite()||elapsed<=0.0||hz==0{return None}
    let value=100.0*new.checked_sub(old)? as f64/(elapsed*hz as f64);
    value.is_finite().then_some(value)
}
fn scan(proc:&Path,limit:usize)->Option<(Vec<Process>,usize,bool)>{
    let mut items=Vec::new();let mut unavailable=0;let mut partial=false;let mut attempted=0;
    for entry in fs::read_dir(proc).ok()?{
        let entry=match entry{Ok(v)=>v,Err(_)=>{partial=true;continue}};
        let Some(pid)=entry.file_name().to_str().and_then(|s|s.parse::<u32>().ok())else{continue};
        if attempted>=limit{partial=true;break}
        attempted+=1;
        let p=fs::read_to_string(entry.path().join("stat")).ok().and_then(|s|read_process(&s,pid));
        if let Some(p)=p{items.push(p)}else{unavailable+=1}
    }
    Some((items,unavailable,partial))
}
#[derive(Default)]
pub struct ProcessSampler { previous:BTreeMap<Identity,u64>, last:Option<Instant> }
impl ProcessSampler {
    pub fn pause(&mut self){self.previous.clear();self.last=None;}
    pub fn sample(&mut self)->ProcessReading{
        self.sample_at(Path::new("/proc"),Instant::now(),sysconf(libc::_SC_CLK_TCK),sysconf(libc::_SC_PAGESIZE),MAX_PROCESSES)
    }
    pub fn sample_at(&mut self,proc:&Path,now:Instant,hz:Option<u64>,page_size:Option<u64>,limit:usize)->ProcessReading{
        let Some((processes,unavailable_count,scan_partial))=scan(proc,limit.min(MAX_PROCESSES))else{
            self.pause();return ProcessReading{scan_partial:true,..ProcessReading::default()}
        };
        let elapsed=self.last.and_then(|old|now.checked_duration_since(old)).map(|d|d.as_secs_f64());
        let mut fresh=BTreeMap::new();
        let records:Vec<TopProcess>=processes.iter().map(|p|{
            fresh.insert(p.id.clone(),p.cpu_ticks);
            let cpu_pct=self.previous.get(&p.id).copied().zip(elapsed).zip(hz).and_then(|((old,dt),hz)|process_cpu(old,p.cpu_ticks,dt,hz));
            let rss_bytes=p.rss_pages.zip(page_size.filter(|p|*p>0)).and_then(|(pages,size)|pages.checked_mul(size));
            TopProcess{pid:p.id.pid,start_ticks:p.id.start_ticks,name:p.name.clone(),cpu_pct,rss_bytes}
        }).collect();
        self.previous=fresh;self.last=Some(now);
        let mut cpu:Vec<_>=records.iter().filter(|p|p.cpu_pct.is_some()).cloned().collect();
        cpu.sort_by(|a,b|b.cpu_pct.unwrap().total_cmp(&a.cpu_pct.unwrap()).then(a.pid.cmp(&b.pid)));
        cpu.truncate(TOP);
        let mut memory:Vec<_>=records.iter().filter(|p|p.rss_bytes.is_some()).cloned().collect();
        memory.sort_by(|a,b|b.rss_bytes.cmp(&a.rss_bytes).then(a.pid.cmp(&b.pid)));
        memory.truncate(TOP);
        ProcessReading{cpu,memory,scan_partial,unavailable_count,sampled_count:records.len()}
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct CpuTicks{total:u64,idle:u64,fields:usize}
fn cpu_ticks(fields:&[&str])->Option<CpuTicks>{
    let ticks:Vec<u64>=fields.iter().take(8).map(|s|s.parse()).collect::<Result<_,_>>().ok()?;
    if ticks.len()<4{return None}
    let idle=ticks[3].checked_add(*ticks.get(4).unwrap_or(&0))?;
    let total=ticks.iter().try_fold(0u64,|s,v|s.checked_add(*v))?;
    Some(CpuTicks{total,idle,fields:ticks.len()})
}
fn parse_cpu(raw:&str)->BTreeMap<String,CpuTicks>{
    raw.lines().filter_map(|line|{
        let f:Vec<_>=line.split_whitespace().collect();
        let name=*f.first()?;
        if name!="cpu"&&!name.strip_prefix("cpu").is_some_and(|s|!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())){return None}
        Some((name.into(),cpu_ticks(&f[1..])?))
    }).collect()
}
fn cpu_delta(a:CpuTicks,b:CpuTicks)->Option<f64>{
    if a.fields!=b.fields{return None}
    let total=b.total.checked_sub(a.total)?;
    let idle=b.idle.checked_sub(a.idle)?;
    if total==0||idle>total{return None}
    Some(100.0*(total-idle) as f64/total as f64)
}
fn positive_number(s:&str)->Option<f64>{
    let v=s.parse::<f64>().ok()?;
    (v.is_finite()&&v>=0.0).then_some(v)
}
fn parse_uptime(raw:&str)->Option<f64>{positive_number(raw.split_whitespace().next()?)}
fn parse_load(raw:&str)->Option<[f64;3]>{
    let mut x=raw.split_whitespace();
    Some([positive_number(x.next()?)?,positive_number(x.next()?)?,positive_number(x.next()?)?])
}
#[derive(Clone,Debug,Default)]
pub struct CpuReading{
    pub total_pct:Option<f64>,
    /// Keys are Linux logical CPU IDs; new or reset CPUs have None.
    pub per_core:BTreeMap<u32,Option<f64>>,
    pub uptime_seconds:Option<f64>,
    pub load_average:Option<[f64;3]>,
}
#[derive(Default)]
pub struct CpuSampler{old:BTreeMap<String,CpuTicks>}
impl CpuSampler{
    pub fn sample(&mut self)->CpuReading{self.sample_at(Path::new("/proc"))}
    pub fn sample_at(&mut self,proc:&Path)->CpuReading{
        let now=fs::read_to_string(proc.join("stat")).ok().map(|s|parse_cpu(&s)).unwrap_or_default();
        // With CPU hotplug, cumulative aggregate can change discontinuously.
        let unchanged=self.old.keys().eq(now.keys());
        let total_pct=unchanged.then(||self.old.get("cpu").zip(now.get("cpu")).and_then(|(a,b)|cpu_delta(*a,*b))).flatten();
        let per_core=now.iter().filter_map(|(k,v)|{
            let id=k.strip_prefix("cpu")?.parse::<u32>().ok()?;
            Some((id,self.old.get(k).and_then(|a|cpu_delta(*a,*v))))
        }).collect();
        self.old=now;
        CpuReading{total_pct,per_core,uptime_seconds:fs::read_to_string(proc.join("uptime")).ok().and_then(|s|parse_uptime(&s)),load_average:fs::read_to_string(proc.join("loadavg")).ok().and_then(|s|parse_load(&s))}
    }
}

#[cfg(test)]mod tests{
 use super::*;
 fn stat(pid:u32,name:&str,cpu:u64,start:u64,rss:i64)->String{
    let mut fields=vec!["0".to_string();22];fields[0]="S".into();fields[11]=cpu.to_string();fields[12]="3".into();fields[19]=start.to_string();fields[21]=rss.to_string();
    format!("{pid} ({name}) {}",fields.join(" "))
 }
 #[test]fn stat_comm_and_identity(){let p=read_process(&stat(7,"odd ) name\n",9,123,11),7).unwrap();assert_eq!(p.id,Identity{pid:7,start_ticks:123});assert_eq!(p.name,"odd ) name ");assert_eq!(p.cpu_ticks,12);assert_eq!(p.rss_pages,Some(11));assert!(read_process(&stat(7,"name",9,123,-1),8).is_none());assert_eq!(read_process(&stat(7,"name",9,123,-1),7).unwrap().rss_pages,None);}
 #[test]fn process_reset_and_multicore(){assert_eq!(process_cpu(10,210,1.,100),Some(200.));assert_eq!(process_cpu(20,10,1.,100),None);assert_eq!(process_cpu(10,10,1.,100),Some(0.));assert_eq!(process_cpu(10,20,0.,100),None);}
 #[test]fn cpu_ticks_guest_excluded(){let a=parse_cpu("cpu 10 0 10 80 0 0 0 0 9 9\ncpu0 10 0 10 80\nintr 5 4");let b=parse_cpu("cpu 30 0 30 140 0 0 0 0 70 80");assert_eq!(cpu_delta(a["cpu"],b["cpu"]),Some(40.));assert_eq!(cpu_delta(b["cpu"],a["cpu"]),None);assert_eq!(cpu_delta(a["cpu"],a["cpu"]),None);assert_eq!(a.len(),2);}
 #[test]fn load_and_uptime(){assert_eq!(parse_load("0.1 1.3 3.2 8/999 32"),Some([0.1,1.3,3.2]));assert_eq!(parse_uptime("151.1 42"),Some(151.1));assert_eq!(parse_uptime("-1"),None);assert_eq!(parse_load("NaN 1 2"),None);}
 #[test]fn live_cpu_first_unknown(){let mut c=CpuSampler::default();let a=c.sample();assert!(a.total_pct.is_none());assert!(a.per_core.values().all(Option::is_none));}
 #[test]fn synthetic_pid_reuse_cap_and_top_five(){
   let tmp=std::env::temp_dir().join(format!("nabzscope-proc-test-{}",std::process::id()));
   let _=fs::remove_dir_all(&tmp);fs::create_dir(&tmp).unwrap();
   for i in 1..=6{let d=tmp.join(i.to_string());fs::create_dir(&d).unwrap();fs::write(d.join("stat"),stat(i,"task",i as u64,123,i as i64)).unwrap();}
   let mut s=ProcessSampler::default();let now=Instant::now();let first=s.sample_at(&tmp,now,Some(100),Some(4096),20);assert!(first.cpu.is_empty());assert_eq!(first.memory.len(),5);assert_eq!(first.memory[0].rss_bytes,Some(24576));
   for i in 1..=6{fs::write(tmp.join(i.to_string()).join("stat"),stat(i,"task",100+i as u64,if i==6{124}else{123},i as i64)).unwrap();}
   let second=s.sample_at(&tmp,now+std::time::Duration::from_secs(1),Some(100),Some(4096),20);assert_eq!(second.cpu.len(),5);assert!(second.cpu.iter().all(|p|p.pid!=6&&p.cpu_pct==Some(100.)));
   let capped=s.sample_at(&tmp,now+std::time::Duration::from_secs(2),Some(100),Some(4096),2);assert!(capped.scan_partial);assert_eq!(capped.sampled_count,2);
   s.pause();let again=s.sample_at(&tmp,now+std::time::Duration::from_secs(3),Some(100),Some(4096),20);assert!(again.cpu.is_empty());fs::remove_dir_all(&tmp).unwrap();
 }
}
