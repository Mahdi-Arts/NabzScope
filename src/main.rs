mod instance;
use std::path::PathBuf;
use tlig::egui::{self, ViewportBuilder};
use tlig::settings::Settings;
use tlig::ui::{App, popout::Popout};

const ID: &str = "io.github.Mahdi_Arts.NabzScope";
const HELP: &str = "\
NabzScope: system monitor, flight recorder and benchmark

Usage: nabzscope [OPTION] [RECORDING]

  RECORDING              open a .tligtrace recording
  --page NAME            open on a page, for example --page Processes
  --popout               open only the small popout window
  --screensaver          start in the screensaver
  --tray                 run only the notification area icon
  --bench [PARTS]        run benchmarks here and print the results
                         PARTS: cpu1,cpuN,memory,disk,gpu (default: all)
      --folder PATH      disk to test with --bench
      --json             print --bench results as JSON
  --json                 print a privacy-reduced snapshot as JSON
  --record SECONDS       record without a window, then print the file name
  -h, --help             show this
  -V, --version          show the version
";

fn main() {
    if let Err(e) = run() {
        eprintln!("nabzscope: {e}");
        std::process::exit(1);
    }
}

/// Ends quietly when the reader stops early, as in "nabzscope --json | head".
/// Called only right before printing: until then a closed pipe must not end the
/// program, because the benchmark still has its test file to delete.
fn quiet_pipe() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).filter(|v| !v.starts_with("--")).cloned();
    const KNOWN: [&str; 12] = ["--page", "--popout", "--screensaver", "--tray", "--bench", "--folder", "--json", "--record", "-h", "--help", "-V", "--version"];
    if let Some(bad) = args.iter().find(|a| a.starts_with('-') && !KNOWN.contains(&a.as_str())) {
        return Err(format!("unknown option {bad}\n\n{HELP}"));
    }
    if has("-h") || has("--help") {
        quiet_pipe();
        print!("{HELP}");
        return Ok(());
    }
    if has("-V") || has("--version") {
        quiet_pipe();
        println!("nabzscope {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if has("--bench") {
        return bench(value("--bench"), value("--folder"), has("--json"));
    }
    if has("--record") {
        let s: f64 = value("--record").and_then(|v| v.parse().ok()).filter(|s: &f64| *s > 0.0 && *s < 1e6).ok_or("--record needs a number of seconds")?;
        let settings = Settings::load();
        let e = tlig::engine::Engine::start(settings.interval_ms, true, settings.history_s, || {});
        e.shared.start_recording()?;
        std::thread::sleep(std::time::Duration::from_secs_f64(s));
        let saved = e.shared.stop_recording().ok_or("The recording stopped early. Is the disk full?")??;
        quiet_pipe();
        println!("{}", saved.display());
        return Ok(());
    }
    if has("--json") {
        let mut s = tlig::linux::Sampler::new();
        s.sample(true);
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let public = tlig::privacy::PublicSnapshot::default().project(&s.sample(true))?;
        let now = serde_json::to_string_pretty(&public).map_err(|e| e.to_string())?;
        quiet_pipe();
        println!("{now}");
        return Ok(());
    }
    if has("--tray") {
        return tlig::tray::run();
    }
    window(&args, has("--popout"), has("--screensaver"), value("--page"))
}

fn bench(parts: Option<String>, folder: Option<String>, json: bool) -> Result<(), String> {
    use tlig::bench::{self, Group};
    let mut o = bench::Options::default();
    if let Some(p) = parts {
        o.groups = p
            .split(',')
            .map(|x| match x {
                "cpu1" => Ok(Group::CpuSingle),
                "cpuN" => Ok(Group::CpuMulti),
                "memory" => Ok(Group::Memory),
                "disk" => Ok(Group::Disk),
                "gpu" => Ok(Group::Gpu),
                _ => Err(format!("unknown benchmark part {x}")),
            })
            .collect::<Result<_, _>>()?;
    }
    if let Some(f) = folder {
        o.folder = f.into();
    }
    if cfg!(debug_assertions) {
        eprintln!("Warning: development build, results are far too low.");
    }
    let r = bench::run(&o, &Default::default()).ok_or("cancelled")?;
    let r = tlig::privacy::public_benchmark(&r);
    quiet_pipe();
    if json {
        println!("{}", serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?);
        return Ok(());
    }
    for g in Group::ALL {
        let Some(s) = r.group_score(g) else { continue };
        println!("{:<34}{:>8.0}", g.name(), s);
        for m in &r.results {
            let t = bench::test(&m.id).unwrap();
            if t.group == g {
                match m.value {
                    Some(v) => println!("  {:<26}{v:>14.1} {:<9} ±{:.1}%", t.name, t.unit, m.spread),
                    None => println!("  {:<26}{}", t.name, m.note),
                }
            }
        }
    }
    if let Some(t) = r.total() {
        println!("\n{:<34}{t:>8.0}", "Total score");
    }
    Ok(())
}

fn icon() -> egui::IconData {
    let i = image::load_from_memory(include_bytes!("../data/icon.png")).expect("built-in icon").to_rgba8();
    egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
}

fn window(args: &[String], popout: bool, saver: bool, page: Option<String>) -> Result<(), String> {
    let mut s = Settings::load();
    let v = ViewportBuilder::default().with_app_id(ID).with_icon(icon());
    let v = if popout {
        let size = egui::vec2(tlig::ui::popout::WIDTH, 330.0);
        let v = v.with_title("NabzScope Popout").with_decorations(false).with_transparent(true).with_resizable(false).with_inner_size(size).with_min_inner_size(size).with_max_inner_size(size);
        if s.popout_on_top { v.with_always_on_top() } else { v }
    } else {
        v.with_title("NabzScope").with_inner_size([1280.0, 840.0]).with_min_inner_size([720.0, 480.0])
    };
    let o = eframe::NativeOptions { viewport: v, persist_window: !popout, system_font_fallback: true, ..Default::default() };
    let chosen_page = if let Some(p) = page {
        let p = p.to_lowercase();
        let idx = tlig::ui::Page::ALL.iter().position(|x| x.1.to_lowercase().starts_with(&p)).ok_or(format!("no page called {p}"))?;
        s.page = tlig::ui::Page::ALL[idx].1.into();
        Some(idx as u8)
    } else { None };
    let file = args.iter().find(|a| a.ends_with(".tligtrace")).map(PathBuf::from);
    // Popout, explicit screensaver, replay and CLI retain their separate semantics.
    let primary = if !popout && !saver && file.is_none() {
        let cmd = chosen_page.map(instance::Activation::Page).unwrap_or(instance::Activation::Focus);
        match instance::Primary::claim(cmd).map_err(|e| format!("normal window activation: {e}"))? {
            instance::Claim::Forwarded => return Ok(()),
            instance::Claim::Primary(p) => Some(p),
        }
    } else { None };
    eframe::run_native(
        if popout { "tlig-popout" } else { "tlig-benchmark" },
        o,
        Box::new(move |cc| {
            if popout {
                return Ok(Box::new(Popout::new(&cc.egui_ctx, s, true)));
            }
            let mut a = App::new(&cc.egui_ctx, s);
            if let Some(f) = file {
                a.load_recording(f);
            }
            if saver {
                a.start_saver(&cc.egui_ctx);
            }
            if let Some(primary) = primary {
                primary.ready(&cc.egui_ctx);
                return Ok(Box::new(ActivatedApp { app: a, primary }));
            }
            Ok(Box::new(a))
        }),
    )
    .map_err(|e| format!("Couldn't open a window: {e}"))
}

// Activation is executed by the UI thread. Wayland may decline a focus request;
// no lock-screen bypass, synthetic keyboard input or compositor privilege.
struct ActivatedApp {
    app: App,
    primary: instance::Primary,
}
impl eframe::App for ActivatedApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        for _ in 0..8 {
            let Some(cmd) = self.primary.poll() else { break; };
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
            if let instance::Activation::Page(i) = cmd {
                if let Some((p, _, _)) = tlig::ui::Page::ALL.get(i as usize) {
                    self.app.open(*p);
                }
            }
        }
        eframe::App::ui(&mut self.app, ui, frame);
    }
    fn on_exit(&mut self) { eframe::App::on_exit(&mut self.app); }
}
