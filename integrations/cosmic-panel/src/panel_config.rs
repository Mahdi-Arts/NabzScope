//! Panel model. Preserve all 13 optional item kinds, two rows of up to four,
//! explicit targets and independent alarm thresholds. No UI or kernel access.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind {Cpu,CpuTemp,Ram,Swap,Gpu,GpuTemp,Vram,DiskUsage,DiskRead,DiskWrite,NvmeTemp,Download,Upload}
impl Kind { pub const ALL:[Self;13]=[Self::Cpu,Self::CpuTemp,Self::Ram,Self::Swap,Self::Gpu,Self::GpuTemp,Self::Vram,Self::DiskUsage,Self::DiskRead,Self::DiskWrite,Self::NvmeTemp,Self::Download,Self::Upload];
 pub fn slug(self)->&'static str{["cpu","cpu_temp","ram","swap","gpu","gpu_temp","vram","disk_usage","disk_read","disk_write","nvme_temp","download","upload"][self as usize]}
 pub fn from_slug(s:&str)->Option<Self>{Self::ALL.into_iter().find(|k|k.slug()==s)}
 pub fn needs_target(self)->bool{matches!(self,Self::Gpu|Self::GpuTemp|Self::Vram|Self::DiskUsage|Self::DiskRead|Self::DiskWrite|Self::NvmeTemp|Self::Download|Self::Upload)}
}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct Item{pub kind:Kind,pub target:Option<String>}
impl Item{pub fn new(kind:Kind)->Self{Self{kind,target:None}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Layout{Stacked,OneLine}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum PopupLayout{Auto,OneColumn,TwoColumns}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Alarm{pub enabled:bool,pub limit:u16}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct Config{pub rows:[Vec<Item>;2],pub layout:Layout,pub popup:PopupLayout,pub battery_interval:u16,pub ac_interval:u16,pub alarms:[Alarm;7]}
impl Default for Config{fn default()->Self{use Kind::*;Self{rows:[vec![Item::new(Cpu),Item::new(CpuTemp),Item::new(Upload)],vec![Item::new(Ram),Item::new(Swap),Item::new(Download)]],layout:Layout::Stacked,popup:PopupLayout::Auto,battery_interval:4,ac_interval:2,alarms:[Alarm{enabled:true,limit:80},Alarm{enabled:false,limit:85},Alarm{enabled:true,limit:90},Alarm{enabled:true,limit:50},Alarm{enabled:false,limit:90},Alarm{enabled:false,limit:90},Alarm{enabled:false,limit:70}]}}}
impl Config{
 pub fn add(&mut self,row:usize,item:Item)->bool{let Some(r)=self.rows.get_mut(row)else{return false};if r.len()==4||(!item.kind.needs_target()&&item.target.is_some()){return false}r.push(item);true}
 pub fn remove(&mut self,row:usize,index:usize)->bool{let Some(r)=self.rows.get_mut(row)else{return false};if index>=r.len(){return false}r.remove(index);true}
 pub fn move_item(&mut self,row:usize,index:usize,to_row:usize,to_index:usize)->bool{if row>1||to_row>1||index>=self.rows[row].len(){return false}if row!=to_row&&self.rows[to_row].len()>=4{return false}let v=self.rows[row].remove(index);let pos=to_index.min(self.rows[to_row].len());self.rows[to_row].insert(pos,v);true}
 pub fn retarget(&mut self,row:usize,index:usize,target:Option<String>)->bool{let Some(i)=self.rows.get_mut(row).and_then(|r|r.get_mut(index))else{return false};if !i.kind.needs_target()||target.as_ref().is_some_and(|s|s.is_empty()||s.len()>256||s.chars().any(char::is_control)){return false}i.target=target;true}
 pub fn needs_gpu(&self)->bool{self.rows.iter().flatten().any(|x|matches!(x.kind,Kind::Gpu|Kind::GpuTemp|Kind::Vram))}
 pub fn needs_disk(&self)->bool{self.rows.iter().flatten().any(|x|matches!(x.kind,Kind::DiskUsage|Kind::DiskRead|Kind::DiskWrite|Kind::NvmeTemp))}
}
fn target_encode(t: &str) -> String {t.as_bytes().iter().map(|b|format!("{b:02x}")).collect()}
fn target_decode(t: &str) -> Option<String> {if t.len()>512||t.len()%2!=0{return None}let v=(0..t.len()).step_by(2).map(|i|u8::from_str_radix(t.get(i..i+2)?,16).ok()).collect::<Option<Vec<_>>>()?;let s=String::from_utf8(v).ok()?;if s.is_empty()||s.chars().any(char::is_control){return None}Some(s)}
impl Config {
    pub fn encode(&self)->String{
        let mut out=format!("version=1\nlayout={}\npopup={}\nac={}\nbattery={}\n",if self.layout==Layout::Stacked{"stacked"}else{"line"},match self.popup{PopupLayout::Auto=>"auto",PopupLayout::OneColumn=>"one",PopupLayout::TwoColumns=>"two"},self.ac_interval,self.battery_interval);
        for (i,a) in self.alarms.iter().enumerate(){out+=&format!("alarm{i}={}:{}\n",a.enabled,a.limit);}
        for (n,row) in self.rows.iter().enumerate(){for item in row{out+=&format!("row{n}={}:{}\n",item.kind.slug(),item.target.as_deref().map(target_encode).unwrap_or_default())}}
        out
    }
    pub fn decode(raw:&str)->Option<Self>{
        if raw.len()>16384||!raw.starts_with("version=1\n"){return None}let mut c=Self::default();c.rows=[vec![],vec![]];
        for line in raw.lines().skip(1){let (key,v)=line.split_once('=')?;match key{
         "layout"=>c.layout=match v{"stacked"=>Layout::Stacked,"line"=>Layout::OneLine,_=>return None},"popup"=>c.popup=match v{"auto"=>PopupLayout::Auto,"one"=>PopupLayout::OneColumn,"two"=>PopupLayout::TwoColumns,_=>return None},
         "ac"=>c.ac_interval=v.parse::<u16>().ok()?.clamp(1,60),"battery"=>c.battery_interval=v.parse::<u16>().ok()?.clamp(1,60),
         "row0"|"row1"=>{let (k,t)=v.split_once(':')?;let kind=Kind::from_slug(k)?;let target=if t.is_empty(){None}else{Some(target_decode(t)?)};if !c.add(if key=="row0"{0}else{1},Item{kind,target}){return None}},
         _=>{if let Some(i)=key.strip_prefix("alarm").and_then(|n|n.parse::<usize>().ok()){let (on,value)=v.split_once(':')?;let Some(a)=c.alarms.get_mut(i)else{return None};a.enabled=on.parse().ok()?;a.limit=value.parse::<u16>().ok()?.clamp(1,150)}},}}
        Some(c)
    }
    fn path()->Option<std::path::PathBuf>{let base=std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(||std::env::var_os("HOME").map(|h|std::path::PathBuf::from(h).join(".config")))?;Some(base.join("nabzscope-panel/config-v1"))}
    pub fn load()->Self{Self::path().and_then(|p|std::fs::read_to_string(p).ok()).and_then(|s|Self::decode(&s)).unwrap_or_default()}
    pub fn save(&self)->std::io::Result<()>{use std::io::Write;use std::os::unix::fs::OpenOptionsExt;let path=Self::path().ok_or(std::io::Error::other("no config directory"))?;let parent=path.parent().ok_or(std::io::Error::other("invalid config path"))?;std::fs::create_dir_all(parent)?;let tmp=parent.join(format!(".config-{}",std::process::id()));let mut f=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;let result=f.write_all(self.encode().as_bytes()).and_then(|_|f.sync_all()).and_then(|_|std::fs::rename(&tmp,&path));if result.is_err(){let _=std::fs::remove_file(&tmp);}result}
}
#[cfg(test)]mod tests{use super::*;#[test]fn persistence_roundtrip_and_corrupt_input(){let mut c=Config::default();assert!(c.add(0,Item{kind:Kind::Gpu,target:Some("0000:00:02.0".into())}));assert_eq!(Config::decode(&c.encode()),Some(c));assert!(Config::decode("version=1\nrow0=gpu:zz\n").is_none());assert!(Config::decode("version=9\n").is_none());}#[test]fn complete_options_and_six_defaults(){let c=Config::default();assert_eq!(Kind::ALL.len(),13);assert_eq!(c.rows.iter().map(Vec::len).sum::<usize>(),6);assert!(!c.needs_gpu()&&!c.needs_disk());for k in Kind::ALL{assert_eq!(Kind::from_slug(k.slug()),Some(k));}}#[test]fn reorder_cap_and_target(){let mut c=Config::default();assert!(c.add(0,Item::new(Kind::Gpu)));assert!(!c.add(0,Item::new(Kind::Vram)));assert!(c.retarget(0,3,Some("0000:00:02.0".into())));assert!(c.move_item(0,3,1,0));assert_eq!(c.rows[1][0].target.as_deref(),Some("0000:00:02.0"));assert!(!c.move_item(0,1,1,0));assert!(c.remove(1,0));assert!(!c.needs_gpu());}}
