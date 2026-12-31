//! Optional, on-demand Wayland idle monitor; never locks/unlocks or grabs input.
//! A separate connection is used: do not consume the host GUI's WAYLAND_SOCKET.
use std::{
    io,
    net::Shutdown,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    os::unix::{ffi::OsStrExt, net::UnixStream},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use wayland_client::{
    backend::WaylandError, protocol::{wl_callback, wl_registry, wl_seat},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1, ext_idle_notifier_v1,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdleEvent {
    // Subscription requested; only Idled authorizes an idle-triggered visual.
    Ready,
    Idled,
    Resumed,
    Unsupported(String),
    Error(String),
}

pub struct IdleWatcher {
    stop: UnixStream,
    rx: Receiver<IdleEvent>,
    worker: Option<JoinHandle<()>>,
}

impl IdleWatcher {
    /// Start only if automatic saver is enabled. Wake must return quickly and
    /// must not wait for this watcher or acquire a lock held by its Drop caller.
    pub fn start(timeout_ms: u32, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        if timeout_ms == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Idle timeout must be positive"));
        }
        // Resolve session metadata before spawning. Never consume inherited fd.
        let path = compositor_path();
        let (stop, control) = UnixStream::pair()?;
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new().name("nabz-idle-wayland".into()).spawn(move || {
            let mut state = State {
                tx, wake: Box::new(wake), seats: vec![], notifiers: vec![],
                synced: false, subscribed: false, idle: false, changed: false,
            };
            if let Err(event) = run(path, timeout_ms, &control, &mut state) {
                state.emit(event);
            }
        })?;
        Ok(Self { stop, rx, worker: Some(worker) })
    }

    pub fn try_recv(&self) -> Result<IdleEvent, TryRecvError> {
        self.rx.try_recv()
    }
}

impl Drop for IdleWatcher {
    fn drop(&mut self) {
        // Shutdown makes the peer readable/HUP; both setup and main poll wait
        // include this fd. No blocking Wayland roundtrip is ever used.
        let _ = self.stop.shutdown(Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn compositor_path() -> Option<PathBuf> {
    let display = PathBuf::from(std::env::var_os("WAYLAND_DISPLAY")?);
    if display.as_os_str().is_empty() {
        return None;
    }
    if display.is_absolute() {
        return Some(display);
    }
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if !runtime.is_absolute() {
        return None;
    }
    Some(runtime.join(display))
}

// Nonblocking pathname connect: a full compositor backlog fails closed rather
// than preventing shutdown. No inherited WAYLAND_SOCKET and no abstract socket.
fn connect(path: &std::path::Path) -> io::Result<UnixStream> {
    let bytes = path.as_os_str().as_bytes();
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.is_empty() || bytes.contains(&0) || bytes.len() >= addr.sun_path.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid Wayland socket path"));
    }
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (dst, src) in addr.sun_path.iter_mut().zip(bytes) {
        *dst = *src as libc::c_char;
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0) };
    if fd < 0 { return Err(io::Error::last_os_error()); }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let len = std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1;
    let rc = unsafe { libc::connect(fd.as_raw_fd(), (&addr as *const libc::sockaddr_un).cast(), len as libc::socklen_t) };
    if rc != 0 { return Err(io::Error::last_os_error()); }
    Ok(UnixStream::from(fd))
}

struct State {
    tx: Sender<IdleEvent>,
    wake: Box<dyn Fn() + Send>,
    seats: Vec<(u32, u32)>,
    notifiers: Vec<(u32, u32)>,
    synced: bool,
    subscribed: bool,
    idle: bool,
    changed: bool,
}
impl State {
    fn emit(&self, event: IdleEvent) {
        if self.tx.send(event).is_ok() { (self.wake)(); }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(s: &mut Self, _: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_registry::Event::Global { name, interface, version } => {
                let list = match interface.as_str() {
                    "wl_seat" => &mut s.seats,
                    "ext_idle_notifier_v1" => &mut s.notifiers,
                    _ => return,
                };
                list.push((name, version));
                if s.subscribed { s.changed = true; }
            }
            wl_registry::Event::GlobalRemove { name } => {
                let old = s.seats.len() + s.notifiers.len();
                s.seats.retain(|(n, _)| *n != name);
                s.notifiers.retain(|(n, _)| *n != name);
                if s.subscribed && old != s.seats.len() + s.notifiers.len() {
                    s.changed = true;
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(s: &mut Self, _: &wl_callback::WlCallback, event: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_callback::Event::Done { .. } = event { s.synced = true; }
    }
}
wayland_client::delegate_noop!(State: ignore wl_seat::WlSeat);
wayland_client::delegate_noop!(State: ignore ext_idle_notifier_v1::ExtIdleNotifierV1);

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for State {
    fn event(s: &mut Self, _: &ext_idle_notification_v1::ExtIdleNotificationV1, event: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if s.changed { return; }
        match event {
            ext_idle_notification_v1::Event::Idled if !s.idle => {
                s.idle = true;
                s.emit(IdleEvent::Idled);
            }
            ext_idle_notification_v1::Event::Resumed if s.idle => {
                s.idle = false;
                s.emit(IdleEvent::Resumed);
            }
            _ => {}
        }
    }
}

fn error(msg: impl std::fmt::Display) -> IdleEvent { IdleEvent::Error(msg.to_string()) }
fn run(path: Option<PathBuf>, timeout: u32, ctl: &UnixStream, state: &mut State) -> Result<(), IdleEvent> {
    let path = path.ok_or_else(|| IdleEvent::Unsupported("No independent Wayland display".into()))?;
    let stream = connect(&path).map_err(error)?;
    let conn = Connection::from_socket(stream).map_err(error)?;
    let backend = conn.backend();
    let mut q = conn.new_event_queue::<State>();
    let qh = q.handle();
    let registry = conn.display().get_registry(&qh, ());
    let _sync = conn.display().sync(&qh, ());
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut _seat: Option<wl_seat::WlSeat> = None;
    let mut _notifier: Option<ext_idle_notifier_v1::ExtIdleNotifierV1> = None;
    let mut _notice: Option<ext_idle_notification_v1::ExtIdleNotificationV1> = None;

    loop {
        q.dispatch_pending(state).map_err(error)?;
        if state.changed {
            return Err(IdleEvent::Error("Wayland idle seat/notifier topology changed; restart optional watcher".into()));
        }
        if state.synced && !state.subscribed {
            // Multi-seat is deliberately unsupported: one idle seat cannot
            // establish whole-session inactivity. Do not guess the active seat.
            if state.seats.len() != 1 || state.notifiers.len() != 1 {
                return Err(IdleEvent::Unsupported("Exactly one Wayland seat and ext-idle-notify global required".into()));
            }
            let seat = registry.bind::<wl_seat::WlSeat, _, _>(state.seats[0].0, 1, &qh, ());
            // Bind v1 intentionally: get_idle_notification respects inhibitors,
            // unlike the v2 get_input_idle_notification request.
            let notifier = registry.bind::<ext_idle_notifier_v1::ExtIdleNotifierV1, _, _>(state.notifiers[0].0, 1, &qh, ());
            let notice = notifier.get_idle_notification(timeout, &seat, &qh, ());
            _seat = Some(seat);
            _notifier = Some(notifier);
            _notice = Some(notice);
            state.subscribed = true;
            state.emit(IdleEvent::Ready);
        }
        let want_write = match q.flush() {
            Ok(()) => false,
            Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => true,
            Err(e) => return Err(error(e)),
        };
        let Some(guard) = q.prepare_read() else { continue; };
        let wait = if state.subscribed { -1 } else {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() { return Err(error("Wayland idle discovery timed out")); }
            left.as_millis().max(1) as i32
        };
        let mut pollfds = [
            libc::pollfd { fd: ctl.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: backend.poll_fd().as_raw_fd(), events: libc::POLLIN | if want_write { libc::POLLOUT } else { 0 }, revents: 0 },
        ];
        let rc = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, wait) };
        if rc < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted { continue; }
            return Err(error(e));
        }
        if rc == 0 { return Err(error("Wayland idle discovery timed out")); }
        if pollfds[0].revents != 0 { return Ok(()); }
        let re = pollfds[1].revents;
        if re & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(error("Wayland compositor connection closed"));
        }
        if re & libc::POLLIN != 0 {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(error(e)),
            }
        }
        // Else guard drops: POLLOUT leads to the next flush; never spin-poll.
    }
}
