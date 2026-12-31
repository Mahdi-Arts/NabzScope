//! Restricted root-only executable. Never run the GUI as root.
//! Build/install/polkit activation are separate reviewed deployment steps.
mod parser;
use parser::{DEVICE, Mem, Swap, SwapPlan};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};

const SWAPOFF: &str="/usr/bin/swapoff";
const SWAPON: &str="/usr/bin/swapon";
const SYNC: &str="/usr/bin/sync";
const LOCKDIR: &str="/run/nabzscope-memory-maintenance";
const CACHE: &str="/proc/sys/vm/drop_caches";
// No privileged operation enabled until the separate disposable recovery lab
// and independent transaction supervisor pass. Never switch this for a release
// merely because pure parser tests passed.
const PRIVILEGED_RELEASE_READY: bool = false;

fn mem()->Result<Mem,String>{parser::parse_mem(&fs::read_to_string("/proc/meminfo").map_err(|e|format!("Read meminfo: {e}"))?)}
fn swaps()->Result<Option<Swap>,String>{parser::parse_swap(&fs::read_to_string("/proc/swaps").map_err(|e|format!("Read swaps: {e}"))?)}
fn root()->bool{unsafe{libc::geteuid()==0}}
fn verify_device()->Result<u64,String>{
    let m=fs::symlink_metadata(DEVICE).map_err(|e|format!("Cannot verify {DEVICE}: {e}"))?;
    if !m.file_type().is_block_device() || m.uid()!=0 {return Err("Refusing unexpected /dev/zram0 device.".into());}
    Ok(m.rdev())
}
fn lock()->Result<File,String>{
    match DirBuilder::new().mode(0o700).create(LOCKDIR) {
        Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(format!("Maintenance lock directory: {e}")),
    }
    let m=fs::symlink_metadata(LOCKDIR).map_err(|e|e.to_string())?;
    if !m.is_dir()||m.uid()!=0||m.mode()&0o077!=0{return Err("Unsafe maintenance lock directory.".into());}
    let f=OpenOptions::new().read(true).write(true).create(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(Path::new(LOCKDIR).join("operation.lock")).map_err(|e|e.to_string())?;
    let m=f.metadata().map_err(|e|e.to_string())?;
    if !m.is_file()||m.uid()!=0||m.nlink()!=1||m.mode()&0o077!=0{return Err("Unsafe maintenance lock.".into());}
    if unsafe{libc::flock(f.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0{return Err("Another maintenance operation is active.".into());}
    Ok(f)
}
// Best-effort independent guard; the GUI must separately refuse its own
// active benchmark/recording and not start new work during maintenance.
fn workload_guard()->Result<(),String>{
    let paths=fs::read_dir("/proc").map_err(|e|format!("Cannot inspect active build tasks: {e}"))?;
    for p in paths.flatten(){
        let name=p.file_name();let Some(pid)=name.to_str().and_then(|s|s.parse::<u32>().ok()) else{continue;};
        let base=Path::new("/proc").join(pid.to_string());
        let Ok(comm)=fs::read_to_string(base.join("comm")) else{continue;};
        let c=comm.trim();
        if matches!(c,"cargo"|"rustc"|"cc1"|"cc1plus"|"clang"|"ninja"|"make"|"meson"|"llama-server") {
            return Err("A build or heavy local task is active; maintenance deferred.".into());
        }
        if matches!(c,"nabzscope"|"tlig-benchmark") {
            // Only check known application flags; never print other arguments.
            if let Ok(args)=fs::read(base.join("cmdline")) {
                if args.split(|b|*b==0).any(|a|a==b"--bench"||a==b"--record") {return Err("A benchmark or recording is active; maintenance deferred.".into());}
            }
        }
    }
    Ok(())
}
fn run(path:&str,args:&[&str])->Result<(),String>{
    let status=Command::new(path).args(args).env_clear().env("LC_ALL","C").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e|format!("Could not start maintenance command: {e}"))?;
    if status.success(){Ok(())}else{Err(format!("Maintenance command failed ({status})."))}
}
fn reenable(before:Swap, rdev:u64)->Result<Swap,String>{
    let check=|| -> Result<(),String> { if verify_device()?==rdev {Ok(())}else{Err("Original swap device identity changed.".into())} };
    parser::restore_with(
        ||{check()?;swaps()},
        |p|{check()?;run(SWAPON,&["--priority",&p.to_string(),DEVICE])},
        before,
    )
}

fn dry_swap()->Result<(),String>{
    match parser::swap_plan(mem()?,swaps()?)? {
        SwapPlan::Noop=>println!("/dev/zram0 has no used swap; no action needed."),
        SwapPlan::Ready{before,reserve}=>println!("Preflight passed: {} KiB swap used, priority {}, reserve {} KiB. No action taken.",before.used,before.priority,reserve),
    }
    Ok(())
}
fn optimize_swap()->Result<(),String>{
    let _lock=lock()?;
    let first=parser::swap_plan(mem()?,swaps()?)?;
    if first==SwapPlan::Noop {println!("/dev/zram0 already empty; no action taken.");return Ok(());}
    let rdev=verify_device()?;workload_guard()?;
    // Recheck immediately before changing swap; never trust UI observations.
    let SwapPlan::Ready{before,..}=parser::swap_plan(mem()?,swaps()?)? else{println!("Swap now empty; no action taken.");return Ok(());};
    if verify_device()?!=rdev{return Err("Swap device identity changed before operation.".into());}
    let off=run(SWAPOFF,&[DEVICE]);
    // No early return between swapoff and restoration attempt.
    let restored=reenable(before,rdev)?;
    if let Err(e)=off {return Err(format!("{e} Original swap is active at priority {}.",restored.priority));}
    if restored.used!=0 {println!("Swap restored at priority {}; {} KiB currently used (new activity may use swap again).",restored.priority,restored.used);}
    else{println!("Swap restored at priority {}; currently empty.",restored.priority);}
    Ok(())
}
fn trim_cache()->Result<(),String>{
    let _lock=lock()?;workload_guard()?;parser::cache_plan(mem()?)?;
    run(SYNC,&[])?;
    // Sync may take time; re-check before the optional cache-only operation.
    workload_guard()?;parser::cache_plan(mem()?)?;
    let mut f=OpenOptions::new().write(true).open(CACHE).map_err(|e|format!("Cannot open page-cache control: {e}"))?;
    f.write_all(b"1\n").map_err(|e|format!("Page-cache trim failed: {e}"))?;
    println!("File page-cache trim requested. Linux may reclaim and repopulate cache normally.");
    Ok(())
}
fn execute()->Result<(),String>{
    let args:Vec<_>=std::env::args_os().skip(1).collect();
    match args.as_slice(){
        [a] if a=="--dry-run-swap"=>dry_swap(),
        [a] if a=="--dry-run-cache"=>{parser::cache_plan(mem()?)?;println!("Cache preflight passed; no action taken.");Ok(())},
        [a] if a=="--swap" && root() && PRIVILEGED_RELEASE_READY=>optimize_swap(),
        [a] if a=="--cache" && root() && PRIVILEGED_RELEASE_READY=>trim_cache(),
        [a] if a=="--swap"||a=="--cache"=>Err("Privileged memory maintenance is disabled pending independent recovery validation.".into()),
        _=>Err("Invalid operation. Only --dry-run-swap, --dry-run-cache, --swap or --cache are accepted.".into()),
    }
}
fn main(){if let Err(e)=execute(){eprintln!("NabzScope memory maintenance: {e}");std::process::exit(1);}}
