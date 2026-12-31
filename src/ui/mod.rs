//! The window.

pub mod icons;
mod idle_watcher;
pub mod pages;
pub mod popout;
pub mod saver;
pub mod theme;
pub mod widgets;

use crate::engine::{Engine, Shared};
use crate::i18n::t;
use crate::jobs::Job;
use crate::model::Snapshot;
use crate::recorder::Recording;
use crate::settings::{Settings, Tint};
use crate::egui::*;
use egui_phosphor::regular as ph;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{Palette, SystemTheme, heading, mix};
use widgets::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Summary,
    Performance,
    Processes,
    AppHistory,
    SystemInfo,
    Startup,
    Users,
    Services,
    Recorder,
    Power,
    Benchmarks,
    Connections,
    Apps,
    Drivers,
    DiskSpace,
    Phone,
    Settings,
}

impl Page {
    pub const ALL: [(Page, &'static str, &'static str); 17] = [
        (Page::Summary, "Summary", ph::GAUGE),
        (Page::Performance, "Performance", ph::PULSE),
        (Page::Processes, "Processes", ph::LIST_BULLETS),
        (Page::AppHistory, "App history", ph::CLOCK_COUNTER_CLOCKWISE),
        (Page::SystemInfo, "System info", ph::INFO),
        (Page::Startup, "Startup apps", ph::POWER),
        (Page::Users, "Users", ph::USERS),
        (Page::Services, "Services", ph::GEAR_SIX),
        (Page::Recorder, "Flight recorder", ph::RECORD),
        (Page::Benchmarks, "Benchmarks", ph::SPEEDOMETER),
        (Page::Power, "Power & frequency", ph::LIGHTNING),
        (Page::Connections, "Connections", ph::PLUGS_CONNECTED),
        (Page::Apps, "Installed apps", ph::SQUARES_FOUR),
        (Page::Drivers, "Drivers", ph::PUZZLE_PIECE),
        (Page::DiskSpace, "Disk space", ph::CHART_PIE_SLICE),
        (Page::Phone, "Phone view", ph::DEVICE_MOBILE),
        (Page::Settings, "Settings", ph::SLIDERS_HORIZONTAL),
    ];
    const TOOLS: usize = 8;
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|p| p.0 == self).unwrap().1
    }
    pub fn common_help_controls() -> &'static [(&'static str, &'static str)] {
        &[
                ("Show or hide the menu (Ctrl+B)", "Show or hide navigation without changing the current page."),
                ("Help for this page (F1)", "This guide is read-only. It does not start tests or change your system."),
                ("Freeze or continue (Space)", "Freeze only the displayed readings; resume for current data."),
                ("Back to live", "Return from replay or a paused display to live readings."),
                ("Open the popout", "The popout is a small window with the main readings."),
                ("Colors", "Adjust only visual preferences; monitoring data is unchanged."),
                ("Close", "Close the details or clear the current search filter without changing system data."),
                ("Clear", "Close the details or clear the current search filter without changing system data."),
            ]
    }

    pub fn help_controls(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Summary => &[
                ("Network", "Inspect sockets and listening addresses. A bind address does not prove access from the internet; interface traffic is not an internet speed test."),
                ("Temperature", "Review power, frequency and temperature readings. Power depends on the measured component and conditions; unavailable sensors must not be interpreted as zero."),
                ("Power", "Review power, frequency and temperature readings. Power depends on the measured component and conditions; unavailable sensors must not be interpreted as zero."),
            ],
            Self::Performance => &[
                ("Safely reset swap", "Temporary swap reset can fail if available memory is insufficient. Continue only after the helper checks memory."),
                ("Trim file cache", "Linux reclaims file cache automatically. Trimming it can temporarily slow down applications."),
                ("Optimize memory", "Memory maintenance requires administrator authorization."),
                ("History", "Choose how much recent history the chart displays."),
            ],
            Self::Processes => &[
                ("Apps", "Choose the list or grouping shown; no process is changed."),
                ("Tree", "Choose the list or grouping shown; no process is changed."),
                ("List", "Choose the list or grouping shown; no process is changed."),
                ("Kernel threads", "Include or hide kernel threads in the process list."),
                ("Priority", "Change scheduling priority; raising priority may require administrator rights."),
                ("End", "Request a normal termination; unsaved changes can be lost."),
                ("Force stop", "Stop the process immediately without allowing it to save."),
                ("Suspend", "Suspend or resume execution; suspending desktop components can freeze the screen."),
                ("Resume", "Suspend or resume execution; suspending desktop components can freeze the screen."),
                ("Processors…", "Choose which logical processors the selected process may use."),
                ("Open files", "Inspect files opened by the selected process without editing them."),
                ("Open file location", "Open the containing folder in the file manager."),
                ("Copy command", "Copy the displayed information to the clipboard; this app does not send it over the network."),
                ("Close details", "Close the details or clear the current search filter without changing system data."),
                ("Show it in the list", "Inspect or select the related process in the process list if it is still available."),
                ("Position in the file", "Inspect files opened by the selected process without editing them."),
                ("All", "Choose which logical processors the selected process may use."),
                ("Apply", "Apply the selected values or dismiss the dialog without applying them."),
                ("Cancel", "Apply the selected values or dismiss the dialog without applying them."),
            ],
            Self::AppHistory => &[
                ("Clear history", "Reset the monitor's accumulated application usage totals after confirmation."),
            ],
            Self::SystemInfo => &[
                ("Copy everything", "Copy the displayed information to the clipboard; this app does not send it over the network."),
            ],
            Self::Startup => &[
                ("Turn off", "Review programs configured to start at login. Changing an entry can affect future logins; it does not necessarily stop a running application."),
                ("Turn on", "Review programs configured to start at login. Changing an entry can affect future logins; it does not necessarily stop a running application."),
            ],
            Self::Users => &[
                ("Lock", "View user sessions and their resource usage. Locking a session differs from signing out; signing out can close applications and lose unsaved work."),
                ("Sign out", "View user sessions and their resource usage. Locking a session differs from signing out; signing out can close applications and lose unsaved work."),
            ],
            Self::Services => &[
                ("Running", "Choose the list or grouping shown; no process is changed."),
                ("Failed", "Choose the list or grouping shown; no process is changed."),
                ("All", "Choose the list or grouping shown; no process is changed."),
                ("Start", "Start or stop the service now; connected applications may be affected."),
                ("Stop", "Start or stop the service now; connected applications may be affected."),
                ("Restart", "Restarting briefly makes the service unavailable."),
                ("Enable", "Change whether the service starts automatically in the future; this is separate from stopping it now."),
                ("Disable", "Change whether the service starts automatically in the future; this is separate from stopping it now."),
            ],
            Self::Recorder => &[
                ("Record", "Start collecting samples or stop and save the current recording."),
                ("Stop and save", "Start collecting samples or stop and save the current recording."),
                ("Open recording…", "Open or replay a saved recording; it shows historical measurements."),
                ("Replay", "Open or replay a saved recording; it shows historical measurements."),
                ("Play or pause (Space)", "Freeze only the displayed readings; resume for current data."),
                ("Back to live", "Return from replay or a paused display to live readings."),
                ("Show in the file manager", "Open the containing folder in the file manager."),
                ("Delete", "Delete only the selected saved result or recording after confirmation; this is not a system cleanup."),
                ("History", "Choose how much recent history the chart displays."),
            ],
            Self::Benchmarks => &[
                ("Run benchmarks", "Select benchmark groups, run tests and compare saved results under similar conditions. Benchmarks can load hardware; monitor temperature and stop if needed."),
                ("Cancel", "Cancel the ongoing operation; completed data may remain available."),
                ("Disk to test", "Writes a 1 GB file there and deletes it afterwards."),
                ("Choose a folder on the disk to test", "Writes a 1 GB file there and deletes it afterwards."),
                ("Result", "Choose a saved result or a comparison baseline without running another test."),
                ("Compare with", "Choose a saved result or a comparison baseline without running another test."),
                ("Export", "Export the selected information to a file you choose."),
                ("Copy as text", "Copy the displayed information to the clipboard; this app does not send it over the network."),
                ("Delete this result", "Delete only the selected saved result or recording after confirmation; this is not a system cleanup."),
            ],
            Self::Power => &[
                ("History", "Choose how much recent history the chart displays."),
                ("Temperature", "Review power, frequency and temperature readings. Power depends on the measured component and conditions; unavailable sensors must not be interpreted as zero."),
            ],
            Self::Connections => &[
                ("Open ports", "Inspect sockets and listening addresses. A bind address does not prove access from the internet; interface traffic is not an internet speed test."),
                ("Connected", "Choose the list or grouping shown; no process is changed."),
                ("All", "Choose the list or grouping shown; no process is changed."),
                ("Go to process", "Inspect or select the related process in the process list if it is still available."),
                ("Copy address", "Copy the displayed information to the clipboard; this app does not send it over the network."),
            ],
            Self::Apps => &[
                ("Refresh", "Refresh the list using the latest available system information."),
                ("Uninstall…", "Browse installed software and its details. Before uninstalling, inspect the exact command and dependencies; proceed only if you intend to remove the software."),
            ],
            Self::Drivers => &[
                ("Devices", "Inspect detected devices, kernel modules and driver information. This view describes what was found; it does not automatically install or repair drivers."),
                ("Kernel modules", "Inspect detected devices, kernel modules and driver information. This view describes what was found; it does not automatically install or repair drivers."),
                ("Filter", "Choose the list or grouping shown; no process is changed."),
            ],
            Self::DiskSpace => &[
                ("Choose a folder", "Choose a folder and scan its disk usage. Scans are limited by permissions; removing a saved scan from the list does not delete the scanned files."),
                ("Cancel", "Cancel the ongoing operation; completed data may remain available."),
                ("Scan", "Scan a folder to see what takes up space. Nothing is changed or deleted."),
                ("Whole computer", "Choose a folder and scan its disk usage. Scans are limited by permissions; removing a saved scan from the list does not delete the scanned files."),
                ("Remove from this list", "Choose a folder and scan its disk usage. Scans are limited by permissions; removing a saved scan from the list does not delete the scanned files."),
                ("Open file location", "Open the containing folder in the file manager."),
                ("Copy path", "Copy the displayed information to the clipboard; this app does not send it over the network."),
            ],
            Self::Phone => &[
                ("Allow phones to connect", "Optionally view readings from a paired phone on the local network. Verify the certificate fingerprint before entering the pairing code; turn off phone access when not needed."),
                ("Pair a phone", "Pair a phone using the temporary code after verifying the certificate; removing a paired phone revokes its access."),
                ("Remove", "Pair a phone using the temporary code after verifying the certificate; removing a paired phone revokes its access."),
            ],
            Self::Settings => &[
                ("Language", "Choose the interface language; recorded measurements are unchanged."),
                ("Colors", "Match system follows COSMIC light or dark mode, or the Omarchy theme when available. Otherwise it uses the default dark palette."),
                ("Saturation", "Adjust how vivid the interface colors appear."),
                ("Text size", "Change the size of text for comfortable reading."),
                ("High contrast", "Increase contrast between text and background for readability."),
                ("Glow", "Toggle decorative glow effects on supported meters."),
                ("Striped rows", "Use alternating row backgrounds to follow long tables more easily."),
                ("Update speed", "Faster updates use a little more processor time."),
                ("Animation", "How often moving graphs are drawn. Drawing nearly stops while the window can't be seen."),
                ("Temperature unit", "Choose Celsius or Fahrenheit; the underlying sensor data stays the same."),
                ("Network rates", "Choose bytes or bits per second for network rates; one byte equals eight bits."),
                ("Bytes", "Choose bytes or bits per second for network rates; one byte equals eight bits."),
                ("Bits", "Choose bytes or bits per second for network rates; one byte equals eight bits."),
                ("Include NabzScope in the process list", "Search and sort running processes, inspect details and resource use. Ending or suspending a process can interrupt work; read the confirmation before proceeding."),
                ("Keep an icon in the notification area after closing", "A live CPU and memory meter. Its menu opens this window again."),
                ("Popout skin", "The popout is a small window with the main readings."),
                ("Open the popout", "The popout is a small window with the main readings."),
                ("Open the skins folder", "Open the containing folder in the file manager."),
                ("Reload skins", "Refresh the list using the latest available system information."),
                ("Screensaver", "Driven by how busy the computer is. F12 starts it, Escape ends it."),
                ("Screensaver design", "Driven by how busy the computer is. F12 starts it, Escape ends it."),
                ("Idle delay", "Automatic screensaver is decorative and never replaces the session lock."),
                ("Reduced motion", "Adjust only visual preferences; monitoring data is unchanged."),
                ("Automatic screensaver", "Automatic screensaver is decorative and never replaces the session lock."),
                ("Performance profile", "Faster updates use a little more processor time."),
                ("Resource impact", "Not measured"),
                ("Official website: mahdiarts.ir", "MahdiArts logo"),
                ("Start", "Driven by how busy the computer is. F12 starts it, Escape ends it."),
                ("Check when the app starts", "Check the fork for a newer release; installing it is a separate manual decision."),
                ("Check now", "Check the fork for a newer release; installing it is a separate manual decision."),
                ("Download", "Open the project's release page; it does not install an update automatically."),
                ("Reset all settings…", "Every setting goes back to how it was when first installed. Recordings, benchmark results and paired phones stay."),
                ("NabzScope on GitHub", "Open the project's release page; it does not install an update automatically."),
            ],
        }
    }

    pub fn control_help(self, key: &str) -> &str {
        let description = self.help_controls().iter().chain(Self::common_help_controls()).find(|(k, _)| *k == key).map_or(key, |(_, d)| *d);
        t(description)
    }

    /// Localized, offline explanation for every page. The match is exhaustive.
    pub fn help_key(self) -> &'static str {
        match self {
            Self::Summary => "View current CPU, memory, graphics, disk, network and power readings. A dash means unavailable; it does not mean zero.",
            Self::Performance => "Follow resource usage over time. Choose the history range and pause or resume the live display; pausing the display does not pause other applications.",
            Self::Processes => "Search and sort running processes, inspect details and resource use. Ending or suspending a process can interrupt work; read the confirmation before proceeding.",
            Self::AppHistory => "Review accumulated application usage while the monitor was running. These totals describe the recorded period, not the entire lifetime of the application.",
            Self::SystemInfo => "Inspect detected hardware, operating system and configuration details. Missing information is not proof that a device or capability is absent.",
            Self::Startup => "Review programs configured to start at login. Changing an entry can affect future logins; it does not necessarily stop a running application.",
            Self::Users => "View user sessions and their resource usage. Locking a session differs from signing out; signing out can close applications and lose unsaved work.",
            Self::Services => "Inspect managed services and their status. Starting, stopping or disabling a service may affect other applications; change only services you understand.",
            Self::Recorder => "Record monitoring samples and replay saved recordings. Replay shows past readings, not live conditions; review recording contents before sharing.",
            Self::Benchmarks => "Select benchmark groups, run tests and compare saved results under similar conditions. Benchmarks can load hardware; monitor temperature and stop if needed.",
            Self::Power => "Review power, frequency and temperature readings. Power depends on the measured component and conditions; unavailable sensors must not be interpreted as zero.",
            Self::Connections => "Inspect sockets and listening addresses. A bind address does not prove access from the internet; interface traffic is not an internet speed test.",
            Self::Apps => "Browse installed software and its details. Before uninstalling, inspect the exact command and dependencies; proceed only if you intend to remove the software.",
            Self::Drivers => "Inspect detected devices, kernel modules and driver information. This view describes what was found; it does not automatically install or repair drivers.",
            Self::DiskSpace => "Choose a folder and scan its disk usage. Scans are limited by permissions; removing a saved scan from the list does not delete the scanned files.",
            Self::Phone => "Optionally view readings from a paired phone on the local network. Verify the certificate fingerprint before entering the pairing code; turn off phone access when not needed.",
            Self::Settings => "Choose language, appearance, sampling and window preferences. Review updates and reset options before confirming; changing language does not alter recorded measurements.",
        }
    }
}

/// The readings one frame is drawn from, live or replayed.
#[derive(Clone)]
pub struct Moment {
    pub now: Arc<Snapshot>,
    pub hist: Arc<Vec<Arc<Snapshot>>>,
    pub end: f64,
    pub window: f64,
    pub gap: f64,
}

impl Moment {
    pub fn view(&self) -> View<'_> {
        View { now: &self.now, hist: &self.hist, end: self.end, window: self.window, gap: self.gap }
    }
}

pub struct Replay {
    pub name: String,
    pub frames: Arc<Vec<Arc<Snapshot>>>,
    pub cut_short: bool,
    pub limit_reached: bool,
    pub at: f64,
    pub playing: bool,
    pub speed: f32,
    pub index: usize,
}

type Act = Box<dyn FnOnce(&mut App)>;
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub button: String,
    pub act: Act,
    requires_live: bool,
}

pub struct App {
    pub ctx: Context,
    pub settings: Settings,
    saved: Settings,
    pub palette: Palette,
    applied: Option<(Palette, u16)>,
    system: SystemTheme,
    _engine: Option<Engine>,
    pub shared: Arc<Shared>,
    pub page: Page,
    latest: Arc<Snapshot>,
    hist: Arc<Vec<Arc<Snapshot>>>,
    pub replay: Option<Replay>,
    pub paused: Option<f64>,
    toasts: Vec<(String, bool, Instant)>,
    pub confirm: Option<Confirm>,
    pub help_open: bool,
    /// Ctrl+Q closes everything, the notification area icon included.
    quitting: bool,
    pub icons: icons::AppIcons,
    pub facts: Job<Result<crate::linux::sysinfo::Facts, String>>,
    /// Actions that take a moment: (what to say when done, result).
    actions: Vec<(String, Job<Result<(), String>>)>,
    open_file: Job<Option<PathBuf>>,
    loading: Job<Result<Recording, String>>,
    pub update: Job<Result<Option<String>, String>>,
    pub memory_job: Job<Result<crate::memory_maintenance::MaintenanceReport,String>>,
    pub saver: Option<saver::Saver>,
    saver_started: Option<Instant>,
    saver_was_fullscreen: bool,
    saver_automatic: bool,
    idle_watcher: Option<idle_watcher::IdleWatcher>,
    idle_configured: u16,
    pub(crate) idle_status: &'static str,
    pub history: crate::history::AppHistory,
    history_saved: Instant,
    pub remote: Option<crate::remote::Remote>,
    pub remote_error: Option<String>,
    pub st: pages::State,
}

impl App {
    pub fn new(ctx: &Context, settings: Settings) -> Self {
        let c = ctx.clone();
        let engine = Engine::start(settings.interval_ms, settings.include_self, settings.history_s, move || c.request_repaint());
        let shared = engine.shared.clone();
        Self::with(ctx, settings, shared, Some(engine))
    }

    /// Without its own sampler: tests feed readings through `shared`.
    pub fn with(ctx: &Context, settings: Settings, shared: Arc<Shared>, engine: Option<Engine>) -> Self {
        ctx.set_fonts(theme::fonts());
        crate::i18n::set(&settings.language);
        let live = engine.is_some();
        let mut system = SystemTheme::default();
        if live {
            system.poll();
        }
        let mut a = Self {
            ctx: ctx.clone(),
            palette: Palette::new(&settings, system.palette.as_ref()),
            page: Page::ALL.iter().find(|p| p.1 == settings.page).map_or(Page::Summary, |p| p.0),
            saved: settings.clone(),
            settings,
            applied: None,
            system,
            _engine: engine,
            shared,
            latest: Arc::default(),
            hist: Arc::default(),
            replay: None,
            paused: None,
            toasts: vec![],
            confirm: None,
            help_open: false,
            quitting: false,
            icons: Default::default(),
            facts: Job::default(),
            actions: vec![],
            open_file: Job::default(),
            loading: Job::default(),
            update: Job::default(),
            memory_job: Job::default(),
            saver: None,
            saver_started: None,
            saver_was_fullscreen: false,
            saver_automatic: false,
            idle_watcher: None,
            idle_configured: 0,
            idle_status: "Disabled",
            history: if live { crate::history::AppHistory::load() } else { Default::default() },
            history_saved: Instant::now(),
            remote: None,
            remote_error: None,
            st: pages::State::new(live),
        };
        if live {
            a.sync_remote();
            if a.settings.check_updates {
                a.update.start(ctx, crate::update::check);
            }
        }
        a
    }

    pub fn say(&mut self, m: impl Into<String>) {
        self.toasts.push((m.into(), false, Instant::now()));
    }
    pub fn fail(&mut self, m: impl Into<String>) {
        let message = m.into();
        // Translate only known exact user-facing errors. OS diagnostic details remain intact.
        self.toasts.push((t(&message).to_owned(), true, Instant::now()));
    }
    pub fn ask(&mut self, title: impl Into<String>, body: impl Into<String>, button: impl Into<String>, act: impl FnOnce(&mut App) + 'static) {
        self.confirm = Some(Confirm { title: title.into(), body: body.into(), button: t(&button.into()).to_owned(), act: Box::new(act), requires_live: false });
    }
    /// True only for an interactive, current host view, never a recording or frozen sample.
    pub fn can_manage_live(&self) -> bool {
        self.st.live && self.replay.is_none() && self.paused.is_none()
    }

    /// Live-only actions must still be live at confirmation time.
    pub fn ask_live(&mut self, title: impl Into<String>, body: impl Into<String>, button: impl Into<String>, act: impl FnOnce(&mut App) + 'static) {
        if !self.can_manage_live() { return; }
        self.ask(title, body, button, move |a| {
            if a.can_manage_live() { act(a); }
        });
        if let Some(c) = &mut self.confirm { c.requires_live = true; }
    }

    /// Do not carry a PID selection, pending affinity edit, open-file result or
    /// consequential confirmation across historical/live context boundaries.
    fn invalidate_live_context(&mut self) {
        self.st.procs.clear_live_context();
        if self.confirm.as_ref().is_some_and(|c| c.requires_live) {
            self.confirm = None;
        }
    }

    pub fn return_to_live(&mut self) {
        if self.replay.is_some() || self.paused.is_some() {
            self.invalidate_live_context();
            self.replay = None;
            self.paused = None;
        }
    }

    /// Runs something slow and reports how it went.
    pub fn go(&mut self, done: impl Into<String>, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
        let mut j = Job::default();
        j.start(&self.ctx, f);
        self.actions.push((done.into(), j));
    }
    pub fn busy(&self) -> bool {
        self.memory_job.running() || !self.actions.is_empty()
    }

    pub fn latest(&self) -> Arc<Snapshot> {
        self.latest.clone()
    }

    /// What graphs should show right now.
    pub fn moment(&self) -> Moment {
        let window = self.settings.history_s as f64;
        if let Some(r) = &self.replay {
            let gap = 3.0 * (r.frames.windows(2).map(|w| w[1].t - w[0].t).fold(0.5f64, |a, b| if b < 15.0 { a.max(b) } else { a }));
            return Moment { now: r.frames[r.index].clone(), hist: r.frames.clone(), end: r.frames[0].t + r.at, window, gap };
        }
        let every = self.settings.interval_ms as f64 / 1000.0;
        if let Some(end) = self.paused {
            let i = self.hist.partition_point(|s| s.t <= end).saturating_sub(1);
            return Moment { now: self.hist.get(i).cloned().unwrap_or_else(|| self.latest.clone()), hist: self.hist.clone(), end, window, gap: every * 3.0 };
        }
        // One sample behind, so the line slides in smoothly instead of jumping.
        let behind = if self._engine.is_some() { crate::fmt::now() - self.latest.t } else { every };
        Moment { now: self.latest.clone(), hist: self.hist.clone(), end: self.latest.t - every + behind.clamp(0.0, every * 2.0), window, gap: every * 3.0 }
    }

    pub fn facts(&self) -> Option<&crate::linux::sysinfo::Facts> {
        self.facts.value.as_ref().and_then(|f| f.as_ref().ok())
    }

    pub fn open(&mut self, p: Page) {
        self.page = p;
        self.settings.page = p.name().into();
    }

    pub fn toggle_recording(&mut self) {
        if self.memory_job.running() { self.fail(t("Memory maintenance in progress. Do not close the program or start a benchmark.")); return; }
        if self.shared.recording().is_some() {
            match self.shared.stop_recording() {
                Some(Ok(p)) => self.say(crate::i18n::t_args("Saved {name}", &[("name", &p.file_name().unwrap_or_default().to_string_lossy())])),
                Some(Err(e)) => self.fail(e),
                None => {}
            }
            self.st.recorder.refresh();
        } else {
            match self.shared.start_recording() {
                Ok(_) => self.say(t("Recording")),
                Err(e) => self.fail(e),
            }
        }
    }

    pub fn load_recording(&mut self, p: PathBuf) {
        self.loading.start(&self.ctx.clone(), move || Recording::load(&p));
    }
    pub fn pick_recording(&mut self) {
        self.open_file.start(&self.ctx.clone(), || rfd::FileDialog::new().add_filter("Recordings", &[crate::recorder::EXTENSION]).set_directory(crate::paths::recordings()).pick_file());
    }

    pub fn sync_remote(&mut self) {
        self.remote_error = None;
        self.remote = None;
        if self.settings.remote {
            match crate::remote::Remote::start(self.shared.clone(), self.settings.remote_port) {
                Ok(r) => self.remote = Some(r),
                Err(e) => {
                    self.settings.remote = false;
                    self.remote_error = Some(e);
                }
            }
        }
    }

    fn tick(&mut self, ctx: &Context) {
        if let Some(s) = self.shared.latest()
            && s.generation != self.latest.generation
        {
            self.history.add(&s);
            self.latest = s;
            self.hist = Arc::new(self.shared.history());
        }
        if self.history_saved.elapsed() > Duration::from_secs(60) && self._engine.is_some() {
            self.history.save();
            self.history_saved = Instant::now();
        }
        let theme_changed = self._engine.is_some() && self.settings.tint == Tint::System && self.system.poll();
        if self.applied.is_none() || theme_changed || self.settings != self.saved {
            self.palette = Palette::new(&self.settings, self.system.palette.as_ref());
            if self.applied != Some((self.palette, self.settings.text_size)) {
                self.palette.apply(ctx, self.settings.text_size);
                self.applied = Some((self.palette, self.settings.text_size));
            }
        }
        if self.settings != self.saved {
            self.shared.set_sampling(self.settings.interval_ms, self.settings.include_self, self.settings.history_s);
            crate::i18n::set(&self.settings.language);
            // Dragging a slider changes this every frame: write once it's let go.
            if self._engine.is_some() && !ctx.input(|i| i.pointer.any_down()) {
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
                self.saved = self.settings.clone();
            }
        }
        let mut said = vec![];
        self.actions.retain_mut(|(done, j)| {
            if j.poll() {
                said.push(j.value.take().unwrap_or(Ok(())).map(|_| done.clone()));
            }
            j.running()
        });
        if !said.is_empty() {
            self.st.stale();
        }
        for s in said {
            match s {
                Ok(m) => self.say(m),
                Err(e) => self.fail(e),
            }
        }
        if self.open_file.poll()
            && let Some(Some(p)) = self.open_file.value.take()
        {
            self.load_recording(p);
        }
        if self.loading.poll() {
            match self.loading.value.take() {
                Some(Ok(r)) => {
                    let name = r.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    self.invalidate_live_context();
                    self.paused = None;
                    self.replay = Some(Replay { name, cut_short: r.cut_short, limit_reached: r.limit_reached, frames: Arc::new(r.frames), at: 0.0, playing: true, speed: 1.0, index: 0 });
                    if ![Page::Summary, Page::Performance, Page::Power].contains(&self.page) {
                        self.open(Page::Recorder);
                    }
                }
                Some(Err(e)) => self.fail(e),
                None => {}
            }
        }
        if self.update.poll()
            && let Some(Ok(Some(v))) = &self.update.value
        {
            let m = crate::i18n::t_args("Version {version} is available. See Settings.", &[("version", v)]);
            self.say(m);
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.5) as f64;
        if let Some(r) = &mut self.replay {
            let len = r.frames.last().unwrap().t - r.frames[0].t;
            if r.playing {
                r.at += dt * r.speed as f64;
                if r.at >= len {
                    r.playing = false;
                }
            }
            r.at = r.at.clamp(0.0, len);
            let now = r.frames[0].t + r.at;
            r.index = r.frames.partition_point(|f| f.t <= now).saturating_sub(1);
        }
        self.icons.poll(ctx);
        self.facts.poll();
    }

    fn keys(&mut self, ctx: &Context) {
        let k = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if self.confirm.is_none() && k(Modifiers::NONE, Key::F1) {
            self.help_open = !self.help_open;
            return;
        }
        // Help is read-only: global recording, quit, freeze and navigation shortcuts
        // must not run while it is open. The modal handles keyboard focus and Escape.
        if self.help_open {
            if k(Modifiers::NONE, Key::Escape) { self.help_open = false; }
            return;
        }
        if k(Modifiers::NONE, Key::F12) {
            self.start_saver(ctx);
        }
        if k(Modifiers::CTRL, Key::R) {
            self.toggle_recording();
        }
        if k(Modifiers::CTRL, Key::B) {
            self.settings.sidebar = !self.settings.sidebar;
        }
        if k(Modifiers::CTRL, Key::Comma) {
            self.open(Page::Settings);
        }
        if k(Modifiers::CTRL, Key::Q) {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        for (i, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].into_iter().enumerate() {
            if k(Modifiers::CTRL, key) {
                self.open(Page::ALL[i].0);
            }
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && k(Modifiers::NONE, Key::Space) {
            self.toggle_pause();
        }
    }

    pub fn toggle_pause(&mut self) {
        if let Some(r) = &mut self.replay {
            if !r.playing && r.index + 1 >= r.frames.len() {
                r.at = 0.0;
            }
            r.playing = !r.playing;
        } else {
            self.invalidate_live_context();
            self.paused = if self.paused.is_some() { None } else { Some(self.latest.t) };
        }
    }

    fn dismiss_saver(&mut self, ctx: &Context) {
        self.saver = None;
        self.saver_started = None;
        self.saver_automatic = false;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.saver_was_fullscreen));
    }
    fn poll_idle_saver(&mut self, ctx: &Context) {
        use idle_watcher::IdleEvent;
        if self._engine.is_none() { return; }
        let minutes = self.settings.saver_idle_minutes;
        if minutes != self.idle_configured {
            self.idle_watcher = None;
            if self.saver_automatic { self.dismiss_saver(ctx); }
            self.idle_configured = minutes;
            self.idle_status = "Disabled";
            if minutes > 0 {
                let wake = ctx.clone();
                match idle_watcher::IdleWatcher::start(u32::from(minutes) * 60_000, move || wake.request_repaint()) {
                    Ok(w) => { self.idle_watcher = Some(w); self.idle_status = "Automatic screensaver"; }
                    Err(_) => self.idle_status = "Not supported on this desktop",
                }
            }
        }
        let mut idle = None;
        if let Some(w) = &self.idle_watcher {
            loop { match w.try_recv() {
                Ok(IdleEvent::Ready) => self.idle_status = "Automatic screensaver",
                Ok(IdleEvent::Idled) => idle = Some(true),
                Ok(IdleEvent::Resumed) => idle = Some(false),
                Ok(IdleEvent::Unsupported(_)|IdleEvent::Error(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.idle_status = "Not supported on this desktop"; idle = Some(false); break; },
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }}
        }
        if idle == Some(false) && self.saver_automatic { self.dismiss_saver(ctx); }
        if idle == Some(true) && self.saver.is_none() && self.confirm.is_none() && !self.help_open && self.replay.is_none() {
            self.start_saver(ctx); self.saver_automatic = true;
        }
    }

    pub fn start_saver(&mut self, ctx: &Context) {
        if self.saver.is_some() { return; }
        self.saver_automatic = false;
        self.saver_started = Some(Instant::now());
        self.saver_was_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        self.saver = Some(saver::Saver::default());
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        self.memory_job.poll();
        if self.memory_job.running() && ctx.input(|i|i.viewport().close_requested()) { ctx.send_viewport_cmd(ViewportCommand::CancelClose); self.fail(t("Memory maintenance in progress. Do not close the program or start a benchmark.")); }
        self.poll_idle_saver(&ctx);
        if let Some(mut s) = self.saver.take() {
            let armed = self.saver_started.is_some_and(|t| t.elapsed() > Duration::from_millis(500));
            let input = ctx.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::F12) || (armed && i.events.iter().any(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton{pressed:true,..} | Event::Key{pressed:true,..} | Event::Touch{..}))));
            if input {
                self.dismiss_saver(&ctx);
            } else {
                let live = self.shared.latest();
                s.show_design(ui, &self.palette, live.as_deref().unwrap_or(&self.latest), &self.settings, self.settings.saver_design, self.settings.saver_reduced_motion);
                self.saver = Some(s);
                self.pace(&ctx);
                return;
            }
        }
        self.keys(&ctx);
        let p = self.palette;
        Panel::bottom("status").exact_size(40.0).frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(14, 0))).show(ui, |ui| self.status(ui));
        // Only the icons when there is little room, as with large text.
        let nav_width = Page::ALL.iter().map(|(_, name, _)| {
            ui.painter().layout_no_wrap(t(name).to_owned(), FontId::proportional(15.0), p.text).size().x + 68.0
        }).fold(208.0_f32, f32::max).ceil();
        let slim = ui.available_width() < (nav_width + 692.0).max(900.0);
        if self.settings.sidebar {
            (if crate::i18n::is_rtl() { Panel::right(if slim { "nav-slim" } else { "nav" }) } else { Panel::left(if slim { "nav-slim" } else { "nav" }) }).exact_size(if slim { 54.0 } else { nav_width }).resizable(false).frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(10, 12))).show(ui, |ui| self.nav(ui, slim));
        }
        CentralPanel::default().frame(Frame::new().fill(p.bg).inner_margin(Margin { left: 18, right: 18, top: 12, bottom: 12 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                if ui.add(Button::new(RichText::new(ph::SIDEBAR_SIMPLE).size(18.0)).frame(false)).on_hover_text(t("Show or hide the menu (Ctrl+B)")).clicked() {
                    self.settings.sidebar = !self.settings.sidebar;
                }
                let help = ui.add_sized(vec2(32.0, 30.0), Button::new("?").frame(false)).on_hover_text(t("Help for this page (F1)"));
                named(ui, &help, t("Help for this page (F1)"));
                if help.clicked() && self.confirm.is_none() { self.help_open = true; }
                title(ui, t(self.page.name()), 26.0);
                if let Some(r) = &self.replay {
                    ui.add_space(8.0);
                    badge(ui, &format!("{}: {}", t("Replay"), r.name), p.warn);
                    if r.limit_reached { badge(ui, t("Limited preview"), p.warn); }
                } else if self.paused.is_some() {
                    ui.add_space(8.0);
                    badge(ui, t("Paused"), p.warn);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| pages::toolbar(self, ui));
            });
            ui.add_space(6.0);
            pages::show(self, ui);
        });
        self.overlays(&ctx);
        self.pace(&ctx);
    }

    /// Draws at the chosen rate, and hardly at all when nobody can see it.
    fn pace(&self, ctx: &Context) {
        let (hidden, focused) = ctx.input(|i| (i.viewport().minimized == Some(true) || i.viewport().occluded == Some(true), i.viewport().focused != Some(false)));
        let moving = self.saver.is_some() || self.replay.as_ref().is_some_and(|r| r.playing) || (self.paused.is_none() && pages::animated(self.page));
        let fps = self.settings.frame_rate as f32;
        let every = if hidden {
            2.0
        } else if !moving {
            1.0
        } else if self.saver.is_none() && self.replay.is_none() && self.settings.history_s >= 600 {
            // Long graphs move less than a pixel per frame.
            0.25
        } else if focused {
            1.0 / fps
        } else {
            1.0 / fps.min(15.0)
        };
        ctx.request_repaint_after_secs(every);
    }

    fn nav(&mut self, ui: &mut Ui, slim: bool) {
        let p = self.palette;
        if !slim {
            logo(ui, &p, self.latest.cpu.usage);
            ui.add_space(12.0);
        }
        let bar = if slim { scroll_area::ScrollBarVisibility::AlwaysHidden } else { Default::default() };
        ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(bar).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, (page, name, icon)) in Page::ALL.into_iter().enumerate() {
                if i == Page::TOOLS || page == Page::Settings {
                    ui.add_space(6.0);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, p.line));
                    ui.add_space(6.0);
                }
                let on = self.page == page;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, t(name)));
                let fill = if on { mix(p.panel, p.accent, 0.24) } else if resp.hovered() { mix(p.panel, p.text, 0.07) } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(r, 6.0, fill);
                if resp.has_focus() {
                    ui.painter().rect_stroke(r, 6.0, Stroke::new(2.0, p.accent), StrokeKind::Inside);
                }
                if on {
                    ui.painter().rect_filled(Rect::from_min_size(if crate::i18n::is_rtl() { r.right_top() + vec2(-3.0, 7.0) } else { r.left_top() + vec2(0.0, 7.0) }, vec2(3.0, 18.0)), 2.0, p.accent);
                }
                let c = if on { p.text } else { p.dim };
                ui.painter().text(if crate::i18n::is_rtl() { r.right_center() - vec2(if slim { 8.0 } else { 14.0 }, 0.0) } else { r.left_center() + vec2(if slim { 8.0 } else { 14.0 }, 0.0) }, if crate::i18n::is_rtl() { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, icon, FontId::proportional(18.0), if on { p.accent } else { c });
                let resp = resp.on_hover_text(t(page.help_key()));
                let g = if slim { ui.painter().with_clip_rect(Rect::NOTHING) } else { ui.painter().clone() };
                g.text(if crate::i18n::is_rtl() { r.right_center() - vec2(42.0, 0.0) } else { r.left_center() + vec2(42.0, 0.0) }, if crate::i18n::is_rtl() { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, t(name), FontId::proportional(15.0), if on { p.text } else { mix(p.dim, p.text, 0.45) });
                if resp.clicked() {
                    self.open(page);
                }
            }
        });
    }

    fn status(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.horizontal_centered(|ui| {
            let s = &self.latest;
            if s.generation == 0 {
                badge(ui, t("Starting…"), p.dim);
            } else {
                match (&self.replay, self.paused) {
                    (Some(_), _) => badge(ui, t("Replay"), p.warn),
                    (_, Some(_)) => badge(ui, t("Paused"), p.warn),
                    _ => badge(ui, t("Live"), p.good),
                };
                if ui.available_width() > 420.0 {
                    text(ui, format!("{} {}", s.cpu.processes, t("processes")), 13.5, p.dim);
                }
                if ui.available_width() > 560.0 {
                    text(ui, format!("{} {}", t("Up time"), crate::fmt::uptime(s.cpu.uptime)), 13.5, p.dim);
                }
            }
            if self.busy() {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let rec = self.shared.recording();
                let time = match (&self.replay, rec) {
                    (Some(r), _) => r.at,
                    (_, Some((s, _))) => s,
                    _ => 0.0,
                };
                num(ui, crate::fmt::timecode(time), 14.0, if rec.is_some() { p.bad } else if self.replay.is_some() { p.warn } else { p.dim });
                let live = self.replay.is_none() && self.paused.is_none();
                let playing = self.replay.as_ref().map_or(live, |r| r.playing);
                if ui.button(if playing { ph::PAUSE } else { ph::PLAY }).on_hover_text(t("Freeze or continue (Space)")).clicked() {
                    self.toggle_pause();
                }
                let b = Button::new(RichText::new(if rec.is_some() { ph::STOP } else { ph::RECORD }).color(p.bad));
                if ui.add(b).on_hover_text(t(if rec.is_some() { "Stop recording (Ctrl+R)" } else { "Record (Ctrl+R)" })).clicked() {
                    self.toggle_recording();
                }
                if !live && ui.button(t("Back to live")).clicked() {
                    self.return_to_live();
                }
                ui.add_space(6.0);
                if ui.button(ph::PICTURE_IN_PICTURE).on_hover_text(t("Open the popout")).clicked()
                    && let Err(e) = crate::tray::launch(&["--popout"])
                {
                    self.fail(e);
                }
                ui.menu_button(ph::PALETTE, |ui| self.colors(ui)).response.on_hover_text(t("Colors"));
            });
        });
    }

    pub fn colors(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        for tint in Tint::ALL {
            ui.radio_value(&mut self.settings.tint, tint, t(tint.name()));
        }
        ui.separator();
        ui.label(t("Saturation"));
        let r = ui.add(Slider::new(&mut self.settings.saturation, 0..=10));
        named(ui, &r, t("Saturation"));
    }

    fn overlays(&mut self, ctx: &Context) {
        let p = self.palette;
        // An existing consequential confirmation always takes precedence over help.
        if self.confirm.is_some() { self.help_open = false; }
        if self.help_open {
            let mut close = false;
            let modal = Modal::new(Id::unique("page-help")).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 48.0).clamp(180.0, 560.0));
                let alignment = if crate::i18n::is_rtl() { Align::Max } else { Align::Min };
                ui.with_layout(Layout::top_down(alignment), |ui| {
                    title(ui, t("Help"), 22.0);
                    title(ui, t(self.page.name()), 17.0);
                    ui.separator();
                    ScrollArea::vertical().max_height((ctx.content_rect().height() - 150.0).max(100.0)).show(ui, |ui| {
                        ui.add(Label::new(t(self.page.help_key())).wrap().selectable(true));
                        ui.add_space(8.0);
                        title(ui, t("Controls on this page"), 17.0);
                        let mut seen = std::collections::HashSet::new();
                        for &(label, description) in self.page.help_controls().iter().chain(Page::common_help_controls()) {
                            if seen.insert(label) {
                                strong(ui, t(label), 14.0, p.text);
                                ui.add(Label::new(RichText::new(t(description)).size(13.5).color(p.dim)).wrap().selectable(true));
                                ui.add_space(4.0);
                            }
                        }
                        ui.separator();
                        text(ui, t("This guide is read-only. It does not start tests or change your system."), 13.0, p.dim);
                    });
                    ui.add_space(8.0);
                    let button = ui.button(t("Close"));
                    if ui.memory(|m| m.focused().is_none()) { button.request_focus(); }
                    close = button.clicked();
                });
            });
            if close || modal.should_close() { self.help_open = false; }
        }
        if let Some(c) = self.confirm.take() {
            let mut keep = true;
            let mut yes = false;
            let m = Modal::new(Id::unique("confirm")).show(ctx, |ui| {
                ui.set_width(420.0);
                title(ui, &c.title, 20.0);
                ui.add_space(4.0);
                ui.add(Label::new(&c.body).wrap());
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new(RichText::new(&c.button).color(p.bg)).fill(p.bad)).clicked() {
                        yes = true;
                    }
                    let cancel = ui.button(t("Cancel"));
                    // Enter must never confirm by accident.
                    if ui.memory(|m| m.focused().is_none()) {
                        cancel.request_focus();
                    }
                    keep = !cancel.clicked();
                });
            });
            if yes {
                (c.act)(self);
            } else if keep && !m.should_close() {
                self.confirm = Some(c);
            }
        }
        self.toasts.retain(|t| t.2.elapsed().as_secs() < if t.1 { 12 } else { 5 });
        if !self.toasts.is_empty() {
            let mut close = None;
            Area::new(Id::unique("toasts")).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -52.0)).order(Order::Foreground).show(ctx, |ui| {
                for (i, (m, bad, _)) in self.toasts.iter().enumerate() {
                    let c = if *bad { p.bad } else { p.good };
                    card(&p).fill(mix(p.card, c, 0.12)).stroke(Stroke::new(1.0, c)).show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.horizontal(|ui| {
                            text(ui, if *bad { ph::WARNING } else { ph::CHECK_CIRCLE }, 18.0, c);
                            ui.vertical(|ui| {
                                ui.set_width(270.0);
                                ui.add(Label::new(m).wrap().selectable(true));
                            });
                            if ui.add(Button::new(ph::X).frame(false)).clicked() {
                                close = Some(i);
                            }
                        });
                    });
                }
            });
            if let Some(i) = close {
                self.toasts.remove(i);
            }
        }
    }
}

/// Shared NabzScope mark, rendered from the same approved embedded icon.
pub fn logo(ui: &mut Ui, p: &Palette, _cpu: Option<f32>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, "NabzScope"));
    let id = Id::unique("nabzscope-brand-icon");
    let tex = if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) { t } else {
        let i = image::load_from_memory(include_bytes!("../../data/icon.png")).expect("built-in icon").to_rgba8();
        let i = ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
        let t = ui.ctx().load_texture("nabzscope-brand-icon", i, TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    };
    ui.put(Rect::from_min_size(r.left_top() + vec2(2.0, 2.0), vec2(40.0,40.0)), Image::new(&tex).fit_to_exact_size(vec2(40.0,40.0)).alt_text("NabzScope"));
    let g = ui.painter();
    g.text(r.left_top() + vec2(50.0, 3.0), Align2::LEFT_TOP, "NabzScope", FontId::new(20.0, heading()), p.text);
    g.text(r.left_bottom() + vec2(51.0, -3.0), Align2::LEFT_BOTTOM, "by MahdiArts", FontId::new(11.5, heading()), p.accent);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
    fn on_exit(&mut self) {
        // Closing the window ends a recording properly instead of cutting it short.
        let _ = self.shared.stop_recording();
        self.history.save();
        let _ = self.settings.save();
        if self.settings.close_to_tray && !self.quitting {
            let _ = crate::tray::launch(&["--tray"]);
        }
    }
}
