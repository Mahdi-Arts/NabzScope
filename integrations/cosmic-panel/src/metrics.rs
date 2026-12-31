//! Independent, read-only host sampler for NabzScope Panel. No subprocesses,
//! no daemon, no privilege escalation, no process table scan, no network calls.
use std::{collections::BTreeMap,fs,path::{Path,PathBuf},time::Instant};

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub struct Cpu { total:u64, idle:u64 }
fn cpu(raw:&str)->Option<Cpu>{
 let mut line=raw.lines().next()?.split_whitespace(); if line.next()? != "cpu" {return None}
 let ticks:Vec<u64>=line.take(8).map(str::parse).collect::<Result<_,_>>().ok()?;
 if ticks.len()<4{return None} let total=ticks.iter().try_fold(0u64,|a,b|a.checked_add(*b))?;
 let idle=ticks[3].checked_add(*ticks.get(4).unwrap_or(&0))?;Some(Cpu{total,idle})
}
fn cpu_pct(old:Cpu,new:Cpu)->Option<f64>{let total=new.total.checked_sub(old.total)?;let idle=new.idle.checked_sub(old.idle)?;if total==0||idle>total{return None}Some(100.0*(total-idle) as f64/total as f64)}
fn fraction(used:u64,total:u64)->Option<f64>{(total>0&&used<=total).then(||100.0*used as f64/total as f64)}
fn mem(raw:&str)->(Option<f64>,Option<f64>){
 let fields:BTreeMap<_,_>=raw.lines().filter_map(|l|{let(k,v)=l.split_once(':')?;let mut it=v.split_whitespace();let n=it.next()?.parse::<u64>().ok()?;(it.next()==Some("kB")).then_some((k,n))}).collect();
 let used=|total:&str,available:&str|{let t=*fields.get(total)?;fraction(t.checked_sub(*fields.get(available)?)?,t)};
 (used("MemTotal","MemAvailable"),used("SwapTotal","SwapFree"))
}
#[derive(Clone,Copy,Debug,Default,PartialEq)]
struct Counters{rx:u64,tx:u64}
fn net(raw:&str)->BTreeMap<String,Counters>{raw.lines().filter_map(|l|{let(n,v)=l.split_once(':')?;let n=n.trim();if n.is_empty()||n=="lo"{return None}let v:Vec<u64>=v.split_whitespace().map(str::parse).collect::<Result<_,_>>().ok()?;if v.len()!=16{return None}Some((n.into(),Counters{rx:v[0],tx:v[8]}))}).collect()}
fn rate(old:Counters,new:Counters,secs:f64)->Option<(f64,f64)>{if !secs.is_finite()||secs<=0.0{return None}Some((new.rx.checked_sub(old.rx)? as f64/secs,new.tx.checked_sub(old.tx)? as f64/secs))}
#[derive(Clone,Debug,Default)]
pub struct Reading{pub cpu_pct:Option<f64>,pub ram_pct:Option<f64>,pub swap_pct:Option<f64>,pub cpu_c:Option<f64>,pub links:BTreeMap<String,(f64,f64)>,pub network_total:Option<(f64,f64)>}
fn read(path:impl AsRef<Path>)->Option<String>{fs::read_to_string(path).ok()}
fn cpu_temperature(sys:&Path)->Option<f64>{
 let zones=fs::read_dir(sys.join("class/thermal")).ok()?;
 zones.flatten().filter_map(|z|{let p=z.path();let t=read(p.join("type"))?;if !matches!(t.trim(),"x86_pkg_temp"|"cpu-thermal"|"cpu_thermal"|"soc_thermal"|"k10temp"){return None}let v=read(p.join("temp"))?.trim().parse::<f64>().ok()?/1000.0;(-40.0..=150.0).contains(&v).then_some(v)}).reduce(f64::max)
}
#[derive(Default)]
pub struct Sampler{last_cpu:Option<Cpu>,last_net:BTreeMap<String,Counters>,last_physical:std::collections::BTreeSet<String>,last_time:Option<Instant>}
impl Sampler{
 pub fn sample(&mut self)->Reading{self.sample_at(Path::new("/proc"),Path::new("/sys"),Instant::now())}
 fn sample_at(&mut self,proc:&Path,sys:&Path,now:Instant)->Reading{
  let current_cpu=read(proc.join("stat")).and_then(|r|cpu(&r));let cpu_pct=self.last_cpu.zip(current_cpu).and_then(|(a,b)|cpu_pct(a,b));self.last_cpu=current_cpu;
  let (ram_pct,swap_pct)=read(proc.join("meminfo")).map(|s|mem(&s)).unwrap_or_default();
  let current=read(proc.join("net/dev")).map(|s|net(&s)).unwrap_or_default();
  let seconds=self.last_time.and_then(|t|now.checked_duration_since(t)).map(|t|t.as_secs_f64());
  let mut links=BTreeMap::new();let mut physical=std::collections::BTreeSet::new();for (name,stats) in &current {let path:PathBuf=sys.join("class/net").join(name);if !path.join("device").exists(){continue}physical.insert(name.clone());if let Some(v)=self.last_net.get(name).zip(seconds).and_then(|(old,s)|rate(*old,*stats,s)){links.insert(name.clone(),v);}}
  let network_total=(!physical.is_empty()&&physical==self.last_physical&&links.len()==physical.len()).then(||links.values().fold((0.0,0.0),|(a,b),(x,y)|(a+x,b+y)));
  self.last_physical=physical;self.last_net=current;self.last_time=Some(now);
  Reading{cpu_pct,ram_pct,swap_pct,cpu_c:cpu_temperature(sys),links,network_total}
 }
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn cpu_excludes_guest_and_detects_reset(){let a=cpu("cpu 10 0 10 80 0 0 0 0 9 4").unwrap();let b=cpu("cpu 20 0 20 160 0 0 0 0 19 9").unwrap();assert_eq!(cpu_pct(a,b),Some(20.0));assert_eq!(cpu_pct(b,a),None);assert_eq!(cpu_pct(a,a),None)}
 #[test]fn memory_unknown_is_not_zero(){assert_eq!(mem("MemTotal: 1000 kB\nMemAvailable: 400 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB"),(Some(60.),None));assert_eq!(mem("MemTotal: 1000 kB\nMemAvailable: 2000 kB"),(None,None));}
 #[test]fn net_rates_direction_units_and_reset(){let n=net(" wlan0: 1000 1 2 3 4 5 6 7 3000 1 2 3 4 5 6 7\n lo: 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1");let c=n["wlan0"];assert_eq!(rate(c,Counters{rx:3000,tx:3800},2.),Some((1000.,400.)));assert_eq!(rate(c,Counters{rx:1,tx:1},2.),None);assert!(!n.contains_key("lo"));assert_eq!(rate(c,c,0.),None)}
 #[test]fn live_first_sample_does_not_invent_rates(){let mut s=Sampler::default();let a=s.sample();assert!(a.cpu_pct.is_none());assert!(a.links.is_empty());}
}
