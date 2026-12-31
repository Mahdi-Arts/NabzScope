//! Pure parsers and no-side-effect guards. All quantities are KiB.
pub const DEVICE: &str = "/dev/zram0";
const MIN_RESERVE: u64 = 2 * 1024 * 1024;
const MIN_PAGE_CACHE: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swap { pub size: u64, pub used: u64, pub priority: i32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mem { pub total: u64, pub available: u64, pub cached: Option<u64>, pub shmem: Option<u64> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapPlan { Noop, Ready { before: Swap, reserve: u64 } }

pub fn parse_swap(s: &str) -> Result<Option<Swap>, String> {
    let mut lines=s.lines();
    if lines.next().map(|s|s.split_whitespace().collect::<Vec<_>>()) != Some(vec!["Filename","Type","Size","Used","Priority"]) {
        return Err("Cannot verify /proc/swaps format.".into());
    }
    let mut found=None;
    for line in lines {
        let f:Vec<_>=line.split_whitespace().collect();
        if f.first()!=Some(&DEVICE) { continue; }
        if found.is_some() || f.len()!=5 || f[1]!="partition" { return Err("Invalid or duplicate /dev/zram0 swap entry.".into()); }
        let size=f[2].parse::<u64>().map_err(|_|"Invalid swap size.")?;
        let used=f[3].parse::<u64>().map_err(|_|"Invalid swap usage.")?;
        let priority=f[4].parse::<i32>().map_err(|_|"Invalid swap priority.")?;
        if size==0 || used>size {return Err("Inconsistent /dev/zram0 usage.".into());}
        found=Some(Swap{size,used,priority});
    }
    Ok(found)
}
pub fn parse_mem(s: &str) -> Result<Mem,String> {
    fn get(s:&str,key:&str)->Result<Option<u64>,String>{
        let mut val=None;
        for line in s.lines() {
            let Some((name,tail))=line.split_once(':') else {continue};
            if name!=key {continue;}
            let mut f=tail.split_whitespace();
            let n=f.next().and_then(|v|v.parse::<u64>().ok()).ok_or_else(||format!("Invalid {key}."))?;
            if val.is_some()||f.next()!=Some("kB")||f.next().is_some(){return Err(format!("Invalid/duplicate {key}."));}
            val=Some(n);
        }
        Ok(val)
    }
    let total=get(s,"MemTotal")?.ok_or("MemTotal unavailable.")?;
    let available=get(s,"MemAvailable")?.ok_or("MemAvailable unavailable.")?;
    if total==0 || available>total{return Err("Inconsistent memory readings.".into());}
    Ok(Mem{total,available,cached:get(s,"Cached")?,shmem:get(s,"Shmem")?})
}
pub fn reserve(m: Mem)->u64 { MIN_RESERVE.max(m.total/5+u64::from(m.total%5!=0)) }
pub fn swap_plan(m:Mem,s:Option<Swap>)->Result<SwapPlan,String>{
    let s=s.ok_or("/dev/zram0 is not active.")?;
    if s.used==0 {return Ok(SwapPlan::Noop);}
    // Explicit util-linux priority can preserve only the documented 0..=32767 range.
    if !(0..=32767).contains(&s.priority){return Err("Original swap priority cannot be preserved exactly.".into());}
    let r=reserve(m);
    let need=s.used.checked_add(r).ok_or("Memory safety calculation overflow.")?;
    if m.available<=need {return Err(format!("Not enough available memory: {} KiB, need more than {} KiB.",m.available,need));}
    Ok(SwapPlan::Ready{before:s,reserve:r})
}
pub fn cache_plan(m:Mem)->Result<(),String>{
    if m.available<=reserve(m){return Err("Available memory below the safety reserve.".into());}
    let c=m.cached.ok_or("Cached memory unavailable.")?;
    let sh=m.shmem.ok_or("Shared memory unavailable.")?;
    if c.saturating_sub(sh)<MIN_PAGE_CACHE{return Err("No substantial file-page cache to trim.".into());}
    Ok(())
}

/// Restore only after a verified inactive observation. Never act on an
/// unreadable table, and never accept a different size/priority as restored.
/// Device identity is supplied and revalidated by the privileged adapter.
pub fn restore_with(mut read:impl FnMut()->Result<Option<Swap>,String>,mut activate:impl FnMut(i32)->Result<(),String>,before:Swap)->Result<Swap,String>{
    for _ in 0..2 {
        match read(){
            Ok(Some(s)) if s.priority==before.priority && s.size==before.size=>return Ok(s),
            Ok(Some(_))=>return Err("WARNING: /dev/zram0 active with unexpected size or priority; manual administrator review required.".into()),
            Ok(None)=>{let _=activate(before.priority);}
            Err(_)=>{} // Unknown state: retry observation only.
        }
    }
    match read(){
        Ok(Some(s)) if s.priority==before.priority && s.size==before.size=>Ok(s),
        _=>Err("CRITICAL: could not verify /dev/zram0 restored at its original size and priority. Administrator recovery required.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HEAD:&str="Filename Type Size Used Priority\n";
    fn m(total:u64,available:u64)->Mem{Mem{total,available,cached:Some(1024*1024),shmem:Some(0)}}
    #[test] fn exact_device_and_header(){
        assert_eq!(parse_swap(&format!("{HEAD}/dev/zram01 partition 8 1 100\n")).unwrap(),None);
        assert_eq!(parse_swap(&format!("{HEAD}/dev/zram0 partition 8388608 1024 100\n")).unwrap(),Some(Swap{size:8388608,used:1024,priority:100}));
        assert!(parse_swap("/dev/zram0 partition 8 1 100").is_err());
        assert!(parse_swap(&format!("{HEAD}/dev/zram0 file 8 1 100\n")).is_err());
        assert!(parse_swap(&format!("{HEAD}/dev/zram0 partition 8 9 100\n")).is_err());
        assert!(parse_swap(&format!("{HEAD}/dev/zram0 partition 8 1 100\n/dev/zram0 partition 8 1 100\n")).is_err());
    }
    #[test] fn guard_reserve_and_priority(){
        let s=Swap{size:8*1024*1024,used:1024*1024,priority:100};
        let total=16*1024*1024;let r=reserve(m(total,0));
        assert_eq!(r,3355444);assert!(swap_plan(m(total,s.used+r),Some(s)).is_err());
        assert!(matches!(swap_plan(m(total,s.used+r+1),Some(s)),Ok(SwapPlan::Ready{..})));
        assert!(swap_plan(m(total,total),Some(Swap{priority:-2,..s})).is_err());
        assert_eq!(swap_plan(m(total,0),Some(Swap{used:0,..s})),Ok(SwapPlan::Noop));
        assert!(swap_plan(m(total,total),None).is_err());
    }
    #[test] fn restore_paths_are_bounded_and_exact(){
        let prior=Swap{size:8*1024*1024,used:0,priority:100};
        let mut readings=vec![Ok(None),Ok(None),Ok(Some(prior))].into_iter();let mut calls=vec![];
        let result=restore_with(||readings.next().unwrap(),|p|{calls.push(p);Err("synthetic failure".into())},prior);
        assert_eq!(result,Ok(prior));assert_eq!(calls,vec![100,100]);
        let mut calls=0;assert!(restore_with(||Ok(Some(Swap{priority:2,..prior})),|_|{calls+=1;Ok(())},prior).is_err());assert_eq!(calls,0);
        let mut calls=0;assert!(restore_with(||Ok(None),|_|{calls+=1;Ok(())},prior).is_err());assert_eq!(calls,2);
        assert_eq!(restore_with(||Ok(Some(prior)),|_|panic!("already restored"),prior),Ok(prior));
    }
    #[test] fn unknown_state_never_activates_and_size_mismatch_fails(){
        let prior=Swap{size:8*1024*1024,used:1,priority:100};
        let mut calls=0;
        let result=restore_with(||Err("synthetic unreadable table".into()),|_|{calls+=1;Ok(())},prior);
        assert!(result.unwrap_err().contains("CRITICAL"));assert_eq!(calls,0);
        let result=restore_with(||Ok(Some(Swap{size:prior.size/2,..prior})),|_|{calls+=1;Ok(())},prior);
        assert!(result.is_err());assert_eq!(calls,0);
        let mut observations=vec![Err("unknown".into()),Ok(None),Ok(Some(prior))].into_iter();
        assert_eq!(restore_with(||observations.next().unwrap(),|p|{assert_eq!(p,100);calls+=1;Ok(())},prior),Ok(prior));
        assert_eq!(calls,1);
    }
    #[test] fn meminfo_strict_and_cache(){
        let s="MemTotal: 8000000 kB\nMemAvailable: 5000000 kB\nCached: 500000 kB\nShmem: 100000 kB\n";
        let v=parse_mem(s).unwrap();assert!(cache_plan(v).is_ok());
        assert!(parse_mem("MemTotal: 1 MB\nMemAvailable: 1 kB").is_err());
        assert!(parse_mem(&format!("{s}MemAvailable: 3 kB")).is_err());
        assert!(parse_mem("MemTotal: 1 kB\nMemAvailable: 2 kB").is_err());
        assert!(cache_plan(Mem{shmem:None,..v}).is_err());
    }
}
