//! Read-only GPU selection and data provenance. An Intel RC6 residency
//! estimate is deliberately not presented as an engine busy counter.
use std::{fs,path::{Path,PathBuf},time::Instant};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum UsageSource { DriverBusyCounter, IntelGtNonRc6Estimate }
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Usage { pub percent:f64, pub source:UsageSource }
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Selection { Auto, Device(String) }
#[derive(Clone,Debug)]
pub struct Device { pub id:String,pub name:String,pub vendor:String,pub driver:String,card:PathBuf,pci:PathBuf }
#[derive(Clone,Debug)]
pub struct GpuReading {pub id:String,pub name:String,pub suspended:bool,pub usage:Option<Usage>,pub temp_c:Option<f64>,pub vram:Option<(u64,u64)>}
fn read(p:impl AsRef<Path>)->Option<String>{Some(fs::read_to_string(p).ok()?.trim().to_owned())}
fn num<T:std::str::FromStr>(p:impl AsRef<Path>)->Option<T>{read(p)?.parse().ok()}
fn name(vendor:&str,device:&str)->Option<String>{
 let path=["/usr/share/hwdata/pci.ids","/usr/share/misc/pci.ids","/usr/share/pci.ids"].into_iter().find(|p|Path::new(p).is_file())?;
 let data=fs::read_to_string(path).ok()?;let v=vendor.trim_start_matches("0x");let d=device.trim_start_matches("0x");let mut inside=false;
 for l in data.lines(){if l.starts_with(v)&&l.as_bytes().get(4)==Some(&b' '){inside=true;continue}if inside&&!l.starts_with(['\t','#']){break}if inside{if let Some(s)=l.strip_prefix('\t').and_then(|s|s.strip_prefix(d)).filter(|s|s.starts_with(" ")){return Some(s.trim().to_owned())}}}None
}
pub struct GpuSampler {devices:Vec<Device>,last:std::collections::BTreeMap<String,(Instant,Vec<(PathBuf,u64)>)>}
impl GpuSampler {
 pub fn discover()->Self{Self::discover_at(Path::new("/sys/class/drm"))}
 fn discover_at(root:&Path)->Self{
  let mut devices=vec![];
  if let Ok(dir)=fs::read_dir(root){for entry in dir.flatten(){let label=entry.file_name();let label=label.to_string_lossy();if !label.strip_prefix("card").is_some_and(|n|!n.is_empty()&&n.bytes().all(|c|c.is_ascii_digit())){continue}let card=entry.path();let Ok(pci)=fs::canonicalize(card.join("device")) else{continue};let Some(vendor)=read(pci.join("vendor")) else{continue};let device=read(pci.join("device")).unwrap_or_default();let driver=fs::read_link(pci.join("driver")).ok().and_then(|p|p.file_name().map(|p|p.to_string_lossy().into_owned())).unwrap_or_default();let id=pci.file_name().unwrap_or_default().to_string_lossy().into_owned();if driver.is_empty()||devices.iter().any(|d:&Device|d.id==id){continue}let mut model=name(&vendor,&device).unwrap_or_else(||format!("GPU {vendor}:{device}"));if vendor=="0x8086"&&!model.starts_with("Intel"){model=format!("Intel {model}")}devices.push(Device{id,name:model,vendor,driver,card,pci});}}
  devices.sort_by(|a,b|a.id.cmp(&b.id));Self{devices,last:Default::default()}
 }
 pub fn devices(&self)->&[Device]{&self.devices}
 pub fn sample(&mut self,selection:&Selection)->Option<GpuReading>{
  let d=match selection{Selection::Device(id)=>self.devices.iter().find(|d|&d.id==id),Selection::Auto=>self.devices.iter().find(|d|read(d.pci.join("power/runtime_status")).as_deref()==Some("active")).or_else(||self.devices.first())}?.clone();
  let status=read(d.pci.join("power/runtime_status"));let suspended=matches!(status.as_deref(),Some("suspended"|"suspending"));
  let mut result=GpuReading{id:d.id.clone(),name:d.name.clone(),suspended,usage:None,temp_c:None,vram:None};
  // Never touch sensor counters while discrete device is suspended or runtime state is unknown.
  if !matches!(status.as_deref(),Some("active"|"unsupported")){self.last.remove(&d.id);return Some(result)}
  if let Some(v)=num::<f64>(d.pci.join("gpu_busy_percent")).filter(|v|(0.0..=100.0).contains(v)){result.usage=Some(Usage{percent:v,source:UsageSource::DriverBusyCounter});self.last.remove(&d.id);}
  else if d.vendor=="0x8086"&&matches!(d.driver.as_str(),"i915"|"xe"){
   let mut counters:Vec<_>=fs::read_dir(d.card.join("gt")).into_iter().flatten().flatten().filter_map(|gt|{let p=gt.path().join("rc6_residency_ms");Some((p.clone(),num::<u64>(&p)?))}).collect();
   if counters.is_empty(){for p in [d.card.join("power/rc6_residency_ms"),d.pci.join("tile0/gt0/gtidle/idle_residency_ms")]{if let Some(x)=num(&p){counters.push((p,x));break}}}
   counters.sort_by(|a,b|a.0.cmp(&b.0));let now=Instant::now();
   if let Some((then,prev))=self.last.get(&d.id){let ms=now.saturating_duration_since(*then).as_secs_f64()*1000.0;result.usage=estimate(prev,&counters,ms).map(|percent|Usage{percent,source:UsageSource::IntelGtNonRc6Estimate});}
   if counters.is_empty(){self.last.remove(&d.id);}else{self.last.insert(d.id.clone(),(now,counters));}
  }
  result.vram=num::<u64>(d.pci.join("mem_info_vram_used")).zip(num::<u64>(d.pci.join("mem_info_vram_total"))).filter(|(u,t)|*t>0&&u<=t);
  result.temp_c=fs::read_dir(d.pci.join("hwmon")).into_iter().flatten().flatten().filter_map(|h|num::<f64>(h.path().join("temp1_input")).map(|v|v/1000.0).filter(|v|(-40.0..=150.0).contains(v))).reduce(f64::max);
  Some(result)
 }
}
fn estimate(prev:&[(PathBuf,u64)],now:&[(PathBuf,u64)],elapsed_ms:f64)->Option<f64>{if !elapsed_ms.is_finite()||elapsed_ms<100.0||prev.is_empty()||prev.len()!=now.len(){return None}let mut max=0.0f64;for ((a,x),(b,y)) in prev.iter().zip(now){if a!=b{return None}let idle=y.checked_sub(*x)? as f64;if idle>elapsed_ms*1.02{return None}max=max.max((1.0-idle/elapsed_ms).clamp(0.0,1.0)*100.0)}Some(max)}
#[cfg(test)]mod tests{use super::*;
 #[test]fn rc6_estimate_is_not_busy_counter(){let p=PathBuf::from("gt0");assert_eq!(estimate(&[(p.clone(),100)],&[(p.clone(),800)],1000.),Some(30.000000000000004));assert_eq!(estimate(&[(p.clone(),800)],&[(p.clone(),100)],1000.),None);assert_eq!(estimate(&[(p.clone(),100)],&[(p.clone(),3000)],1000.),None);assert_eq!(estimate(&[(p,1)],&[],1000.),None)}
 #[test]fn real_host_device_discovery_does_not_require_gpu_workload(){let mut s=GpuSampler::discover();if let Some(d)=s.devices().first(){let id=d.id.clone();if let Some(r)=s.sample(&Selection::Device(id.clone())){assert_eq!(r.id,id);assert!(r.usage.is_none_or(|v|(0.0..=100.0).contains(&v.percent)));}assert!(s.sample(&Selection::Device("missing-device".into())).is_none());}}
}
