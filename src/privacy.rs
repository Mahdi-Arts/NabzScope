//! Explicit projection for data that can leave the local live UI.
//! Never serialize raw Snapshots to stdout, trace files or remote DTOs.
//! Numeric measurements, missing variants and time axes are preserved;
//! this is privacy reduction, not a guarantee of anonymity.
use crate::model::{ProcFacts, ProcId, Reading, Snapshot};
use std::{collections::HashMap, sync::Arc};

const MAX_PROCESS_ALIASES: usize = 65_536;
const MAX_DEVICE_ALIASES: usize = 4096;
// Linux pid_max is at most 4,194,304. These synthetic positive IDs cannot
// identify a live Linux process, unlike raw or small randomly chosen PIDs.
const ALIAS_PID_BASE: i32 = 1_000_000_000;

#[derive(Default)]
pub struct PublicSnapshot {
    processes: HashMap<ProcId,u32>,
    devices: HashMap<(&'static str,String,String),u32>,
}
impl PublicSnapshot {
    fn process(&mut self,id:ProcId)->Result<u32,String>{
        if let Some(n)=self.processes.get(&id){return Ok(*n);}
        if self.processes.len()>=MAX_PROCESS_ALIASES{return Err("Public snapshot process alias limit reached.".into());}
        let n=self.processes.len() as u32+1;self.processes.insert(id,n);Ok(n)
    }
    fn device(&mut self,kind:&'static str,first:&str,second:&str)->Result<String,String>{
        let key=(kind,first.to_owned(),second.to_owned());
        if let Some(n)=self.devices.get(&key){return Ok(format!("{kind} {n}"));}
        if self.devices.len()>=MAX_DEVICE_ALIASES{return Err("Public snapshot device alias limit reached.".into());}
        let n=self.devices.len() as u32+1;self.devices.insert(key,n);Ok(format!("{kind} {n}"))
    }
    /// For a trace keep one projector per recording, not per frame.
    /// For one-shot CLI/mobile results use a fresh projector.
    pub fn project(&mut self,s:&Snapshot)->Result<Snapshot,String>{
        let mut out=s.clone();
        let mut current=HashMap::new();
        for p in &s.procs{let n=self.process(p.id())?;current.insert(p.pid,ALIAS_PID_BASE+n as i32);}
        for p in &mut out.procs{
            let n=self.process(p.id())?;
            p.ppid=current.get(&p.ppid).copied().unwrap_or(0);
            p.pid=ALIAS_PID_BASE+n as i32;
            // Preserve the relative kernel start time for replay age/identity;
            // no raw PID, UID or process/application name remains.
            p.facts=Arc::new(ProcFacts{name:format!("Process {n}"),kernel:p.facts.kernel,uid:u32::MAX,..Default::default()});
            if !matches!(p.state,'R'|'S'|'I'|'D'|'Z'|'T'|'t'){p.state='?';}
            denied(&mut p.read_bps);denied(&mut p.write_bps);denied(&mut p.net_bps);denied(&mut p.gpu);
        }
        for d in &mut out.disks{d.name=self.device("Disk",&d.name,"")?;}
        for n in &mut out.nets{n.name=self.device("Interface",&n.name,"")?;}
        for g in &mut out.gpus{g.name=self.device("GPU",&g.name,"")?;g.driver.clear();denied(&mut g.busy);}
        for n in &mut out.npus{n.name=self.device("NPU",&n.name,"")?;denied(&mut n.busy);}
        for x in &mut out.temps{
            let alias=self.device("Sensor",&x.chip,&x.label)?;
            x.chip=self.device("Chip",&x.chip,"")?;x.label=alias;
        }
        for f in &mut out.fans{f.label=self.device("Fan",&f.label,"")?;}
        denied(&mut out.power.watts);
        out.power.source=known(&out.power.source,&["Whole computer (battery)","CPU package (RAPL)","Processor chip (amdgpu)"]).unwrap_or_default();
        for (name,_) in &mut out.power.domains{*name=self.device("Power domain",name,"")?;}
        for b in &mut out.power.batteries{
            b.name=self.device("Battery",&b.name,"")?;
            b.status=known(&b.status,&["Charging","Discharging","Not charging","Full","Unknown"]).unwrap_or_else(||"Unknown".into());
        }
        out.power.profile=out.power.profile.as_deref().and_then(|x|known(x,&["balanced","performance","power-saver","quiet","low-power","cool","balanced-performance"]));
        out.power.governor=out.power.governor.as_deref().and_then(|x|known(x,&["performance","powersave","schedutil","ondemand","conservative","userspace"]));
        out.power.driver=None;
        out.power.preference=out.power.preference.as_deref().and_then(|x|known(x,&["default","performance","balance_performance","balance_power","power"]));
        Ok(out)
    }
}
fn known(s:&str,allow:&[&str])->Option<String>{allow.contains(&s).then(||s.to_owned())}
fn denied<T>(r:&mut Reading<T>){if let Reading::Denied(reason)=r{*reason="Access restricted".into();}}

/// Public benchmark copies retain scores, units and known non-sensitive
/// assessment notes, but not arbitrary device paths or error text.
pub fn public_benchmark(r:&crate::bench::Report)->crate::bench::Report{
    let mut out=r.clone();
    let valid_version=out.version.len()<=32 && out.version.split('.').count()>=2 && out.version.split('.').all(|v|!v.is_empty()&&v.bytes().all(|b|b.is_ascii_digit()));
    if !valid_version{out.version="unknown".into();}
    if !out.cpu.is_empty(){out.cpu="CPU".into();}
    if !out.gpu.is_empty(){out.gpu="GPU".into();}
    if !out.disk.is_empty(){out.disk="Disk".into();}
    out.conditions.clear();
    out.results.retain(|m|crate::bench::test(&m.id).is_some());
    for m in &mut out.results{
        if !m.note.is_empty() && known(&m.note,&["This filesystem has no direct access, so caching may help the result.","No GPU driver: this ran on the processor."]).is_none(){
            m.note="Details withheld; see the local result.".into();
        }
    }
    out
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::model::*;
    const SECRET:&str="MARKED_PRIVATE_FIXTURE";
    fn marked()->Snapshot{
        let mut s=Snapshot::default();
        s.t=123.0;s.cpu.usage=Some(16.0);
        s.procs=vec![
            Proc{pid:1234,ppid:2345,start:9,facts:Arc::new(ProcFacts{name:SECRET.into(),cmdline:SECRET.into(),exe:SECRET.into(),user:SECRET.into(),uid:4242,kernel:false,app:Some(SECRET.into())}),read_bps:Reading::Denied(SECRET.into()),cpu:12.0,..Default::default()},
            Proc{pid:2345,start:7,facts:Arc::new(ProcFacts{name:SECRET.into(),..Default::default()}),..Default::default()}
        ];
        s.disks.push(Disk{name:SECRET.into(),read_bps:Some(20.0),..Default::default()});
        s.nets.push(Net{name:SECRET.into(),physical:true,rx_bps:Some(10.0),..Default::default()});
        s.gpus.push(Gpu{name:SECRET.into(),driver:SECRET.into(),busy:Reading::Denied(SECRET.into()),..Default::default()});
        s.npus.push(Npu{name:SECRET.into(),busy:Reading::Denied(SECRET.into())});
        s.temps.push(Temp{chip:SECRET.into(),label:SECRET.into(),celsius:44.0,..Default::default()});
        s.fans.push(Fan{label:SECRET.into(),rpm:1000.0});
        s.power.watts=Reading::Denied(SECRET.into());s.power.source=SECRET.into();s.power.profile=Some(SECRET.into());s.power.governor=Some(SECRET.into());s.power.driver=Some(SECRET.into());s.power.preference=Some(SECRET.into());
        s.power.domains.push((SECRET.into(),7.0));s.power.batteries.push(Battery{name:SECRET.into(),status:SECRET.into(),..Default::default()});
        s
    }
    #[test]fn markers_removed_and_local_unchanged(){
        let s=marked();let mut p=PublicSnapshot::default();let q=p.project(&s).unwrap();
        let json=serde_json::to_string(&q).unwrap();assert!(!json.contains(SECRET));
        assert!(serde_json::to_string(&s).unwrap().contains(SECRET));
        assert_eq!(q.cpu.usage,s.cpu.usage);assert_eq!(q.procs[0].cpu,12.0);assert_eq!(q.disks[0].read_bps,Some(20.0));
        assert_eq!(q.procs[0].facts.uid,u32::MAX);assert_eq!(q.procs[0].ppid,q.procs[1].pid);
        assert!(q.procs[0].pid>4_194_304);assert_eq!(q.procs[0].read_bps,Reading::Denied("Access restricted".into()));
        assert_eq!(q.gpus[0].busy.get(),None);assert_eq!(q.temps[0].celsius,44.0);
    }
    #[test]fn stable_aliases_order_and_pid_reuse(){
        let mut s=marked();let mut p=PublicSnapshot::default();let a=p.project(&s).unwrap();
        s.procs.reverse();let b=p.project(&s).unwrap();assert_eq!(a.procs[0].id(),b.procs[1].id());assert_eq!(a.procs[0].facts.name,b.procs[1].facts.name);
        s.procs[1].start+=1;let c=p.project(&s).unwrap();assert_ne!(a.procs[0].pid,c.procs[1].pid);
        s.procs.truncate(1);s.procs[0].ppid=1234;let d=p.project(&s).unwrap();assert_eq!(d.procs[0].ppid,0);
    }
    #[test]fn public_benchmark_notes_and_paths_removed(){
        let r=crate::bench::Report{version:"0.2.0".into(),cpu:SECRET.into(),gpu:SECRET.into(),disk:SECRET.into(),conditions:SECRET.into(),results:vec![
            crate::bench::Measurement{id:"mem.read".into(),value:Some(80.0),spread:0.5,note:SECRET.into()},
            crate::bench::Measurement{id:SECRET.into(),value:None,spread:0.0,note:SECRET.into()},
        ],..Default::default()};
        let q=public_benchmark(&r);assert!(!serde_json::to_string(&q).unwrap().contains(SECRET));assert_eq!(q.results.len(),1);assert_eq!(q.results[0].value,Some(80.0));assert!(serde_json::to_string(&r).unwrap().contains(SECRET));
    }
}
