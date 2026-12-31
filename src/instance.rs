//! Same-session, same-user activation for the normal GUI only. No remote
//! endpoint or arbitrary command execution. flock owns socket lifetime.
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, SyncSender}};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation { Focus, Page(u8) }
const PAGE_COUNT: u8 = 17;
const ACK: u8 = 0x06;
const TIMEOUT: Duration = Duration::from_millis(250);

impl Activation {
    fn encode(self) -> [u8; 4] {
        match self { Self::Focus => [b'N',1,0,0], Self::Page(p) => [b'N',1,1,p] }
    }
    fn decode(b: [u8; 4]) -> Option<Self> {
        match b { [b'N',1,0,0] => Some(Self::Focus), [b'N',1,1,p] if p<PAGE_COUNT => Some(Self::Page(p)), _ => None }
    }
}

fn uid() -> u32 { unsafe { libc::geteuid() } }
fn denied(reason: &str) -> io::Error { io::Error::new(io::ErrorKind::PermissionDenied, reason) }

fn private_dir(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || m.uid()!=uid() || m.mode() & 0o077 != 0 {
        return Err(denied("activation directory must be private and owned by the current user"));
    }
    Ok(())
}
fn runtime_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("/run/user/{}",uid())));
    if !base.is_absolute() { return Err(denied("runtime directory is not absolute")); }
    private_dir(&base)?;
    let p=base.join("nabzscope-normal");
    match DirBuilder::new().mode(0o700).create(&p) {
        Ok(())=>{}, Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{}, Err(e)=>return Err(e),
    }
    private_dir(&p)?; Ok(p)
}

fn lock_file(dir: &Path) -> io::Result<File> {
    let f=OpenOptions::new().read(true).write(true).create(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(dir.join("instance.lock"))?;
    let m=f.metadata()?;
    if !m.is_file() || m.uid()!=uid() || m.nlink()!=1 || m.mode() & 0o077 != 0 {
        return Err(denied("unsafe activation lock file"));
    }
    Ok(f)
}
fn peer_ok(s: &UnixStream) -> bool {
    let mut cred: libc::ucred=unsafe {std::mem::zeroed()};
    let mut len=std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc=unsafe {libc::getsockopt(s.as_raw_fd(),libc::SOL_SOCKET,libc::SO_PEERCRED,(&mut cred as *mut libc::ucred).cast(),&mut len)};
    rc==0 && len as usize==std::mem::size_of::<libc::ucred>() && cred.uid==uid()
}

fn safe_socket(path: &Path) -> io::Result<Option<(u64,u64)>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() && m.uid()==uid()=>Ok(Some((m.dev(),m.ino()))),
        Ok(_)=>Err(denied("unexpected object at activation socket")),
        Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(None),
        Err(e)=>Err(e),
    }
}

fn handle(mut stream: UnixStream, tx: &SyncSender<Activation>, context: &Mutex<Option<tlig::egui::Context>>) {
    if !peer_ok(&stream) { return; }
    let _=stream.set_read_timeout(Some(TIMEOUT));
    let _=stream.set_write_timeout(Some(TIMEOUT));
    let mut b=[0;4];
    if stream.read_exact(&mut b).is_err() { return; }
    // The client must close its writing side; reject oversized messages.
    let mut extra=[0;1];
    if !matches!(stream.read(&mut extra),Ok(0)) { return; }
    let Some(cmd)=Activation::decode(b) else { return; };
    if tx.try_send(cmd).is_ok() {
        if let Ok(ctx)=context.lock() { if let Some(ctx)=ctx.as_ref() { ctx.request_repaint(); } }
        let _=stream.write_all(&[ACK]);
    }
}

// Nonblocking connect prevents a full local socket backlog from hanging launch.
fn connect(path: &Path) -> io::Result<UnixStream> {
    let bytes=path.as_os_str().as_bytes();
    let mut addr: libc::sockaddr_un=unsafe {std::mem::zeroed()};
    if bytes.len()>=addr.sun_path.len() || bytes.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"activation socket path is too long or invalid"));
    }
    addr.sun_family=libc::AF_UNIX as libc::sa_family_t;
    for (dst,src) in addr.sun_path.iter_mut().zip(bytes) { *dst=*src as libc::c_char; }
    let fd=unsafe {libc::socket(libc::AF_UNIX,libc::SOCK_STREAM|libc::SOCK_NONBLOCK|libc::SOCK_CLOEXEC,0)};
    if fd<0 { return Err(io::Error::last_os_error()); }
    let owned=unsafe {OwnedFd::from_raw_fd(fd)};
    let len=(std::mem::offset_of!(libc::sockaddr_un,sun_path)+bytes.len()+1) as libc::socklen_t;
    let rc=unsafe {libc::connect(owned.as_raw_fd(),(&addr as *const libc::sockaddr_un).cast(),len)};
    if rc!=0 { return Err(io::Error::last_os_error()); }
    let stream=UnixStream::from(owned);stream.set_nonblocking(false)?;Ok(stream)
}

fn forward(path: &Path, cmd: Activation) -> io::Result<()> {
    let until=Instant::now()+Duration::from_secs(3);
    loop {
        if Instant::now()>=until { return Err(io::Error::new(io::ErrorKind::TimedOut,"existing NabzScope window did not accept activation")); }
        match safe_socket(path)? {
            Some(_) => match connect(path) {
                Ok(mut s) => {
                    if !peer_ok(&s) { return Err(denied("activation peer belongs to another user")); }
                    s.set_read_timeout(Some(TIMEOUT))?; s.set_write_timeout(Some(TIMEOUT))?;
                    if s.write_all(&cmd.encode()).is_ok() && s.shutdown(std::net::Shutdown::Write).is_ok() {
                        let mut ack=[0;1];
                        if s.read_exact(&mut ack).is_ok() && ack==[ACK] { return Ok(()); }
                    }
                }
                Err(e) if matches!(e.kind(),io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) || e.raw_os_error()==Some(libc::EINPROGRESS)=>{},
                Err(e)=>return Err(e),
            },
            None=>{},
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub enum Claim { Primary(Primary), Forwarded }
pub struct Primary {
    // Keep the kernel lock until the listener and its socket are gone.
    _lock: File,
    path: PathBuf,
    identity: (u64,u64),
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    context: Arc<Mutex<Option<tlig::egui::Context>>>,
    rx: Receiver<Activation>,
}
impl Primary {
    pub fn claim(cmd: Activation) -> io::Result<Claim> { Self::claim_in(&runtime_dir()?,cmd) }
    fn claim_in(dir: &Path, cmd: Activation) -> io::Result<Claim> {
        private_dir(dir)?;
        let lock=lock_file(dir)?;
        let path=dir.join("activate.sock");
        let rc=unsafe { libc::flock(lock.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB) };
        if rc!=0 {
            let e=io::Error::last_os_error();
            if e.kind()==io::ErrorKind::WouldBlock {
                // Never steal or remove a live owner's socket, even on timeout.
                forward(&path,cmd)?;return Ok(Claim::Forwarded);
            }
            return Err(e);
        }
        // Only the holder of this lock can remove a stale same-user socket.
        if safe_socket(&path)?.is_some() { fs::remove_file(&path)?; }
        let listener=UnixListener::bind(&path)?;
        fs::set_permissions(&path,fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let identity=safe_socket(&path)?.ok_or_else(||denied("activation socket vanished"))?;
        let (tx,rx)=mpsc::sync_channel(8);
        let stop=Arc::new(AtomicBool::new(false));
        let context=Arc::new(Mutex::new(None));
        let running=stop.clone(); let ctx=context.clone();
        let worker=thread::Builder::new().name("nabzscope-activation".into()).spawn(move || {
            while !running.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream,_))=>handle(stream,&tx,&ctx),
                    Err(e) if e.kind()==io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(40)),
                    Err(e) if e.kind()==io::ErrorKind::Interrupted=>{},
                    Err(_)=>break,
                }
            }
        })?;
        Ok(Claim::Primary(Self{_lock:lock,path,identity,stop,worker:Some(worker),context,rx}))
    }
    pub fn ready(&self, ctx: &tlig::egui::Context) {
        if let Ok(mut c)=self.context.lock() { *c=Some(ctx.clone()); }
        ctx.request_repaint();
    }
    pub fn poll(&self) -> Option<Activation> { self.rx.try_recv().ok() }
}
impl Drop for Primary {
    fn drop(&mut self) {
        self.stop.store(true,Ordering::Release);
        if let Some(w)=self.worker.take() { let _=w.join(); }
        // Only unlink the socket we actually bound. A replacement is untouched.
        if safe_socket(&self.path).ok().flatten()==Some(self.identity) { let _=fs::remove_file(&self.path); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp_dir() -> PathBuf {
        let path=std::env::temp_dir().join(format!("nabzscope-instance-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        DirBuilder::new().mode(0o700).create(&path).unwrap();path
    }
    #[test]
    fn protocol_allowlist() {
        assert_eq!(Activation::decode(Activation::Focus.encode()),Some(Activation::Focus));
        for i in 0..PAGE_COUNT { assert_eq!(Activation::decode(Activation::Page(i).encode()),Some(Activation::Page(i))); }
        for bytes in [[b'N',1,1,17],[b'N',1,0,1],[b'N',2,0,0],[b'N',1,3,0]] { assert_eq!(Activation::decode(bytes),None); }
        assert_eq!(PAGE_COUNT as usize,tlig::ui::Page::ALL.len());
    }
    #[test]
    fn stale_socket_and_forwarding() {
        let d=temp_dir();
        let stale=UnixListener::bind(d.join("activate.sock")).unwrap();drop(stale);
        let Claim::Primary(p)=Primary::claim_in(&d,Activation::Focus).unwrap() else {panic!("expected primary")};
        assert!(matches!(Primary::claim_in(&d,Activation::Page(2)).unwrap(),Claim::Forwarded));
        assert_eq!(p.poll(),Some(Activation::Page(2)));
        drop(p);assert!(!d.join("activate.sock").exists());
        assert!(matches!(Primary::claim_in(&d,Activation::Focus).unwrap(),Claim::Primary(_)));
        fs::remove_file(d.join("instance.lock")).unwrap();fs::remove_dir(d).unwrap();
    }
    #[test]
    fn unexpected_socket_path_is_not_removed() {
        let d=temp_dir();fs::write(d.join("activate.sock"),b"keep").unwrap();
        assert!(Primary::claim_in(&d,Activation::Focus).is_err());
        assert_eq!(fs::read(d.join("activate.sock")).unwrap(),b"keep");
        fs::remove_file(d.join("activate.sock")).unwrap();fs::remove_file(d.join("instance.lock")).unwrap();fs::remove_dir(d).unwrap();
    }
}
