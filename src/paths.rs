//! Where files live.

use std::path::PathBuf;

const APP: &str = "tlig-benchmark";

pub fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| ".".into())
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(fallback))
}

pub fn config_home() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home)
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else {
        xdg("XDG_CONFIG_HOME", ".config")
    }
}

pub fn config() -> PathBuf {
    config_home().join(APP)
}

pub fn data() -> PathBuf {
    if cfg!(any(windows, target_os = "macos")) { config() } else { xdg("XDG_DATA_HOME", ".local/share").join(APP) }
}

pub fn state_home() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}

pub fn cache() -> PathBuf {
    if cfg!(any(windows, target_os = "macos")) { config().join("cache") } else { xdg("XDG_CACHE_HOME", ".cache").join(APP) }
}

pub fn recordings() -> PathBuf {
    data().join("recordings")
}

pub fn skins() -> PathBuf {
    data().join("skins")
}

/// Writes a file so a crash can't leave half of it behind.
pub fn write_atomic(p: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut options=std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // The unique file is opened atomically: never follow a pre-existing temp path.
    let mut opened=None;
    for _ in 0..128 {
        let n=NEXT.fetch_add(1,Ordering::Relaxed);
        let tmp=p.with_extension(format!("tmp{}-{n}",std::process::id()));
        match options.open(&tmp){
            Ok(f)=>{opened=Some((tmp,f));break;},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e),
        }
    }
    let (tmp,mut file)=opened.ok_or_else(||std::io::Error::other("Could not allocate a private temporary file."))?;
    let result=(|| {
        file.write_all(bytes)?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.sync_all()?;
        std::fs::rename(&tmp,p)
    })();
    if result.is_err(){let _=std::fs::remove_file(&tmp);}
    result
}

#[cfg(all(test,unix))]
mod privacy_tests{
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test] fn atomic_private_output(){
        let d=std::env::temp_dir().join(format!("nabzscope-private-write-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&d).unwrap();let f=d.join("data.json");
        write_atomic(&f,b"first").unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode()&0o777,0o600);
        write_atomic(&f,b"second").unwrap();assert_eq!(std::fs::read(&f).unwrap(),b"second");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(),1);
        std::fs::remove_file(&f).unwrap();std::fs::remove_dir(&d).unwrap();
    }
}
