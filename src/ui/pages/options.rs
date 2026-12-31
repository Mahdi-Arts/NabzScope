//! Settings and Phone view.

use super::*;
use crate::fmt;
use crate::settings::Settings;
use egui_phosphor::regular as ph;

const STUDIO: &str = "https://mahdiarts.ir/";
const CHANNEL: &str = "https://www.youtube.com/@TheLinuxITGuy";

/// Decoded once, then kept by egui; no remote fetch or automatic visit.
fn attribution_logo(ctx: &Context, key: &'static str, bytes: &[u8]) -> TextureHandle {
    let id = Id::unique(key);
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) { return t; }
    let i = image::load_from_memory(bytes).expect("built-in logo").to_rgba8();
    let i = ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
    let t = ctx.load_texture(key, i, TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)));
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
fn channel_logo(ctx: &Context) -> TextureHandle {
    attribution_logo(ctx, "channel-logo", include_bytes!("../../../assets/channel.png"))
}
fn studio_logo(ctx: &Context) -> TextureHandle {
    attribution_logo(ctx, "mahdiarts-logo", include_bytes!("../../../assets/mahdiarts-logo.png"))
}

pub fn settings(a: &mut App, ui: &mut Ui) {
    let p = a.palette;
    let s0 = a.settings.clone();
    let idle_status = a.idle_status;
    let history_estimate = a.shared.estimated_history_bytes();
    let mut reset = false;
    let mut check = false;
    let mut saver = false;
    let mut open = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(760f32.min(ui.available_width()));
        ui.spacing_mut().item_spacing.y = 9.0;
        let s = &mut a.settings;
        let row = |ui: &mut Ui, name: &str, help: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(430f32.min(ui.available_width() * 0.55));
                    ui.spacing_mut().item_spacing.y = 1.0;
                    text(ui, t(name), 15.0, p.text).on_hover_text(Page::Settings.control_help(name));
                    if !help.is_empty() {
                        ui.add(Label::new(RichText::new(t(help)).size(13.0).color(p.dim)).wrap());
                    }
                });
                add(ui);
            });
        };
        let toggle = |ui: &mut Ui, v: &mut bool, name: &str| {
            let r = ui.checkbox(v, "").on_hover_text(Page::Settings.control_help(name));
            named(ui, &r, t(name));
        };
        title(ui, t("Appearance"), 18.0);
        row(ui, "Language", "", &mut |ui| {
            let sys = t("Match system").to_owned();
            let now = crate::i18n::LANGUAGES.iter().find(|l| l.0 == s.language).map_or(sys.clone(), |l| l.1.into());
            combo(ui, t("Language"), 190.0, now, |ui| {
                ui.selectable_value(&mut s.language, String::new(), sys);
                for (c, n) in crate::i18n::LANGUAGES {
                    ui.selectable_value(&mut s.language, c.into(), n);
                }
            });
        });
        row(ui, "Colors", "Match system follows COSMIC light or dark mode, or the Omarchy theme when available. Otherwise it uses the default dark palette.", &mut |ui| {
            combo(ui, t("Colors"), 190.0, t(s.tint.name()), |ui| {
                for x in crate::settings::Tint::ALL {
                    ui.selectable_value(&mut s.tint, x, t(x.name()));
                }
            });
        });
        row(ui, "Saturation", "", &mut |ui| {
            let r = ui.add(Slider::new(&mut s.saturation, 0..=10));
            named(ui, &r, t("Saturation"));
        });
        row(ui, "Text size", "", &mut |ui| {
            combo(ui, t("Text size"), 100.0, format!("{}%", s.text_size), |ui| {
                for x in [100, 110, 125, 150, 175, 200] {
                    ui.selectable_value(&mut s.text_size, x, format!("{x}%"));
                }
            });
        });
        row(ui, "High contrast", "", &mut |ui| toggle(ui, &mut s.high_contrast, "High contrast"));
        row(ui, "Glow", "", &mut |ui| toggle(ui, &mut s.glow, "Glow"));
        row(ui, "Striped rows", "", &mut |ui| toggle(ui, &mut s.row_highlights, "Striped rows"));
        ui.separator();
        title(ui, t("Measuring"), 18.0);
        row(ui, "Update speed", "Faster updates use a little more processor time.", &mut |ui| {
            let names = [(500, "Fast (0.5 s)"), (1000, "Normal (1 s)"), (2000, "Slow (2 s)"), (5000, "Very slow (5 s)")];
            combo(ui, t("Update speed"), 150.0, names.iter().find(|n| n.0 == s.interval_ms).map_or(t("Custom"), |n| t(n.1)), |ui| {
                for (v, n) in names {
                    ui.selectable_value(&mut s.interval_ms, v, t(n));
                }
            });
        });
        row(ui, "Animation", "How often moving graphs are drawn. Drawing nearly stops while the window can't be seen.", &mut |ui| {
            combo(ui, t("Animation"), 150.0, format!("{} fps", s.frame_rate), |ui| {
                for v in [1, 5, 10, 15, 30, 60, 120] {
                    ui.selectable_value(&mut s.frame_rate, v, format!("{v} fps"));
                }
            });
        });
        row(ui, "Temperature unit", "", &mut |ui| {
            ui.radio_value(&mut s.fahrenheit, false, "°C");
            ui.radio_value(&mut s.fahrenheit, true, "°F");
        });
        row(ui, "Network rates", "", &mut |ui| {
            ui.radio_value(&mut s.bits, false, t("Bytes"));
            ui.radio_value(&mut s.bits, true, t("Bits"));
        });
        row(ui, "Include NabzScope in the process list", "", &mut |ui| toggle(ui, &mut s.include_self, "Include NabzScope in the process list"));
        ui.separator();
        title(ui, t("Window"), 18.0);
        row(ui, "Keep an icon in the notification area after closing", "A live CPU and memory meter. Its menu opens this window again.", &mut |ui| toggle(ui, &mut s.close_to_tray, "Keep an icon in the notification area after closing"));
        row(ui, "Popout skin", "The popout is a small window with the main readings.", &mut |ui| {
            let (skins, errors) = crate::ui::popout::skins();
            let now = skins.iter().find(|k| k.id == s.skin).map_or_else(|| t("Default").to_owned(), |k| t(&k.name).to_owned());
            combo(ui, t("Popout skin"), 140.0, now, |ui| {
                for k in &skins {
                    ui.selectable_value(&mut s.skin, k.id.clone(), t(&k.name)).on_hover_text(t(&k.description));
                }
            });
            if ui.button(ph::PICTURE_IN_PICTURE).on_hover_text(Page::Settings.control_help("Open the popout")).clicked() {
                open = Some("popout");
            }
            if ui.button(ph::FOLDER_OPEN).on_hover_text(Page::Settings.control_help("Open the skins folder")).clicked() {
                open = Some("skins");
            }
            if ui.button(ph::ARROWS_CLOCKWISE).on_hover_text(Page::Settings.control_help("Reload skins")).clicked() {
                crate::ui::popout::reload();
            }
            if !errors.is_empty() {
                text(ui, ph::WARNING, 18.0, p.warn).on_hover_text(errors.join("\n"));
            }
        });
        row(ui, "Screensaver", "Driven by how busy the computer is. F12 starts it, Escape ends it.", &mut |ui| saver |= ui.button(t("Start")).on_hover_text(Page::Settings.control_help("Start")).clicked());
        row(ui, "Screensaver design", "", &mut |ui| {
            combo(ui, t("Screensaver design"), 190.0, t(s.saver_design.name()), |ui| {
                for design in crate::ui::saver::SaverDesign::ALL { ui.selectable_value(&mut s.saver_design, design, t(design.name())); }
            });
        });
        row(ui, "Reduced motion", "", &mut |ui| toggle(ui, &mut s.saver_reduced_motion, "Reduced motion"));
        row(ui, "Idle delay", "Automatic screensaver is decorative and never replaces the session lock.", &mut |ui| {
            let now = if s.saver_idle_minutes == 0 { t("Disabled").to_owned() } else { format!("{} min", s.saver_idle_minutes) };
            combo(ui, t("Idle delay"), 140.0, now, |ui| {
                ui.selectable_value(&mut s.saver_idle_minutes, 0, t("Disabled"));
                for minutes in [1,2,5,10,15,30] { ui.selectable_value(&mut s.saver_idle_minutes, minutes, format!("{minutes} min")); }
            });
            text(ui, t(idle_status), 12.0, p.dim);
        });
        ui.separator();
        title(ui, t("Updates"), 18.0);
        row(ui, "Check when the app starts", "Asks GitHub for the newest version number. Nothing about this computer is sent.", &mut |ui| toggle(ui, &mut s.check_updates, "Check when the app starts"));
        ui.horizontal_wrapped(|ui| {
            check = ui.add_enabled(!a.update.running(), Button::new(t("Check now"))).clicked();
            text(ui, format!("{} {}", t("Version"), env!("CARGO_PKG_VERSION")), 14.0, p.dim);
            match &a.update.value {
                _ if a.update.running() => drop(ui.spinner()),
                Some(Ok(Some(v))) => {
                    text(ui, format!("{v} is available"), 14.0, p.good);
                    if ui.link(t("Download")).clicked() {
                        open = Some("releases");
                    }
                }
                Some(Ok(None)) => drop(text(ui, t("This is the newest version."), 14.0, p.good)),
                Some(Err(e)) => drop(text(ui, t(e), 14.0, p.warn)),
                None => {}
            }
        });
        ui.separator();
        title(ui, t("Advanced & Optional Features"), 18.0);
        row(ui, "Performance profile", "", &mut |ui| {
            if ui.button(t("Battery saver")).clicked() { s.interval_ms = 4000; s.frame_rate = 10; s.history_s = 120; s.saver_reduced_motion = true; }
            if ui.button(t("Balanced")).clicked() { s.interval_ms = 2000; s.frame_rate = 15; s.history_s = 120; }
            if ui.button(t("Performance profile")).clicked() { s.interval_ms = 1000; s.frame_rate = 30; }
        });
        row(ui, "History memory estimate", "", &mut |ui| { text(ui, fmt::bytes(history_estimate as u64), 13.0, p.text); });
        row(ui, "Phone view", "", &mut |ui| { ui.label(t(crate::remote::REMOTE_DISABLED_REASON)); });
        row(ui, "Keep an icon in the notification area after closing", "", &mut |ui| { toggle(ui, &mut s.close_to_tray, "Keep an icon in the notification area after closing"); text(ui, t("Not measured"), 12.0, p.dim); });
        row(ui, "Automatic screensaver", "Automatic screensaver is decorative and never replaces the session lock.", &mut |ui| {
            let mut enabled = s.saver_idle_minutes > 0;
            let r = ui.checkbox(&mut enabled, "").on_hover_text(Page::Settings.control_help("Automatic screensaver"));
            named(ui, &r, t("Automatic screensaver"));
            if r.changed() { s.saver_idle_minutes = if enabled { 5 } else {0}; }
            text(ui, t("Not measured"), 12.0, p.dim);
        });
        text(ui, t("Resource impact"), 13.5, p.dim);
        text(ui, t("Not measured"), 12.0, p.dim);
        ui.separator();
        reset = ui.button(t("Reset all settings…")).on_hover_text(Page::Settings.control_help("Reset all settings…")).clicked();
        ui.add_space(4.0);
        text(ui, t("NabzScope is free and open source under the MIT license. It has no accounts, ads, paid features or tracking."), 13.5, p.dim);
        text(ui, t("Keys: Ctrl+1 to 9 pages, Ctrl+F search, Ctrl+R record, Space freeze, Ctrl+B menu, F12 screensaver, Ctrl+Q quit."), 13.5, p.dim);
        ui.add_space(6.0);
        ui.separator();
        title(ui, "NabzScope", 20.0);
        text(ui, t("Maintainer of NabzScope: Mahdi Baghebanpour (Mahdi-Arts)"), 14.0, p.text);
        let project = ui.link(t("NabzScope on GitHub")).on_hover_text(crate::update::project_page());
        named(ui, &project, "NabzScope on GitHub");
        if project.clicked() {
            open = Some("project");
        }
        ui.horizontal(|ui| {
            let image = Image::new(&studio_logo(ui.ctx())).fit_to_exact_size(vec2(64.0, 64.0)).corner_radius(10.0).sense(Sense::click()).alt_text(t("MahdiArts logo"));
            let logo = ui.add(image).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(STUDIO);
            named(ui, &logo, t("MahdiArts logo"));
            ui.vertical(|ui| {
                ui.add_space(6.0);
                title(ui, "MahdiArts Studio", 17.0);
                text(ui, t("Independent design and engineering studio for usable digital products."), 13.0, p.dim);
                let link = ui.link(t("Official website: mahdiarts.ir")).on_hover_text(STUDIO);
                named(ui, &link, "Official website: mahdiarts.ir");
                if logo.clicked() || link.clicked() { open = Some("studio"); }
            });
        });
        text(ui, t("Original project and author"), 13.5, p.dim);
        ui.horizontal(|ui| {
            let logo = Image::new(&channel_logo(ui.ctx())).fit_to_exact_size(vec2(64.0, 64.0)).corner_radius(12.0).sense(Sense::click()).alt_text(t("The Linux IT Guy logo"));
            let logo = ui.add(logo).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(CHANNEL);
            named(ui, &logo, t("The Linux IT Guy logo"));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(10.0);
                title(ui, "The Linux IT Guy", 18.0);
                let link = ui.link(RichText::new(format!("{}  youtube.com/@TheLinuxITGuy", ph::YOUTUBE_LOGO)).size(14.0).color(p.accent)).on_hover_text(CHANNEL);
                named(ui, &link, t("The Linux IT Guy on YouTube"));
                if logo.clicked() || link.clicked() {
                    open = Some("channel");
                }
            });
        });
    });
    if a.settings.remote != s0.remote { a.sync_remote(); }
    if a.settings.language != s0.language {
        crate::i18n::set(&a.settings.language);
    }
    if saver {
        a.start_saver(&a.ctx.clone());
    }
    if check {
        a.update.start(&a.ctx.clone(), crate::update::check);
    }
    match open {
        Some("popout") => {
            // The popout reads the chosen skin from the settings file.
            let r = a.settings.save().and_then(|_| crate::tray::launch(&["--popout"]));
            if let Err(e) = r {
                a.fail(e);
            }
        }
        Some("skins") => {
            let d = crate::paths::skins();
            let _ = std::fs::create_dir_all(&d);
            open_path(a, d);
        }
        Some("studio") => open_path(a, STUDIO.into()),
        Some("channel") => open_path(a, CHANNEL.into()),
        Some("project") => open_path(a, crate::update::project_page().into()),
        Some(_) => open_path(a, crate::update::page().into()),
        None => {}
    }
    if reset {
        a.ask(t("Reset all settings?"), t("Every setting goes back to how it was when first installed. Recordings, benchmark results and paired phones stay."), t("Reset"), |a| {
            a.settings = Settings { page: a.settings.page.clone(), ..Default::default() };
            a.sync_remote();
        });
    }
}

pub fn phone(a: &mut App, ui: &mut Ui) {
    let p = a.palette;
    let mut on = a.settings.remote;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(720f32.min(ui.available_width()));
        ui.spacing_mut().item_spacing.y = 9.0;
        ui.label(t("Watch this computer from any phone or tablet, in its browser. There is no app to install. The phone can only look: it can't change anything here."));
        if !crate::remote::REMOTE_RELEASE_ENABLED {
            notice(ui, &p, p.warn, t(crate::remote::REMOTE_DISABLED_REASON));
            return;
        }
        if ui.checkbox(&mut on, t("Allow phones to connect")).changed() {
            a.settings.remote = on;
            a.sync_remote();
        }
        if let Some(e) = &a.remote_error {
            notice(ui, &p, p.bad, e);
        }
        let Some(r) = &a.remote else { return };
        let mut forget = None;
        match r.pairing() {
            None => {
                if ui.button(format!("{}  {}", ph::DEVICE_MOBILE, t("Pair a phone"))).clicked() {
                    r.open_pairing();
                }
            }
            Some((code, left)) => {
                let ip = {
                    // Asking the system for its addresses starts a program, so not on every frame.
                    let id = Id::unique("addresses");
                    let now = ui.input(|i| i.time);
                    match ui.data(|d| d.get_temp::<(f64, Vec<std::net::IpAddr>)>(id)).filter(|x| now - x.0 < 10.0) {
                        Some(x) => x.1,
                        None => {
                            let v = crate::remote::addresses();
                            ui.data_mut(|d| d.insert_temp(id, (now, v.clone())));
                            v
                        }
                    }
                };
                card(&p).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let url = ip.first().map(|i| format!("https://{i}:{}/", r.port));
                        if let Some(u) = &url {
                            qr(ui, u);
                        }
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            match &url {
                                Some(u) => {
                                    text(ui, t("1. On the same network, scan the code or open:"), 14.5, p.text);
                                    ui.add(Label::new(RichText::new(u).monospace().size(16.0).color(p.accent)).selectable(true));
                                    for x in &ip[1..] {
                                        text(ui, crate::i18n::t_args("Or {url}", &[("url", &format!("https://{x}:{}/", r.port))]), 13.0, p.dim);
                                    }
                                }
                                None => drop(text(ui, t("This computer isn't connected to a network."), 14.5, p.warn)),
                            }
                            text(ui, t("2. The browser may warn about the local certificate. Verify its SHA-256 fingerprint below before continuing. If it differs, do not enter the code."), 14.5, p.text);
                            text(ui, t("3. Type this code on the phone:"), 14.5, p.text);
                            ui.label(RichText::new(&code).family(FontFamily::Monospace).size(38.0).color(p.text));
                            num(ui, format!("{}:{:02} left", left.as_secs() / 60, left.as_secs() % 60), 14.0, p.dim);
                        });
                    });
                });
                text(ui, t("If the page does not open, check the local network and firewall. Allow access only from the trusted local network if you choose; do not expose the monitor to the internet."), 13.5, p.dim);
                CollapsingHeader::new(t("Check that the connection is private")).show(ui, |ui| {
                    ui.label(t("The browser's certificate details should show this SHA-256 fingerprint. If they differ, someone is in between: don't type the code."));
                    ui.add(Label::new(RichText::new(&r.fingerprint).monospace().size(12.0)).wrap().selectable(true));
                });
                ui.ctx().request_repaint_after_secs(0.5);
            }
        }
        ui.add_space(6.0);
        title(ui, t("Paired devices"), 18.0);
        let v = r.devices();
        if v.is_empty() {
            text(ui, t("None yet."), 14.0, p.dim);
        }
        for d in &v {
            ui.horizontal_wrapped(|ui| {
                text(ui, ph::DEVICE_MOBILE, 18.0, p.accent);
                ui.label(&d.name);
                text(ui, format!("{} {}", t("Since"), fmt::datetime(d.added)), 13.5, p.dim);
                if ui.button(t("Remove")).on_hover_text(Page::Phone.control_help("Remove")).clicked() {
                    forget = Some(d.clone());
                }
            });
        }
        if let Some(d) = forget {
            if let Err(e) = r.forget(&d) { a.remote_error = Some(e); }
        }
        ui.add_space(6.0);
        text(ui, t("Phones get the readings on the Summary page and the names of the busiest programs. Traffic is encrypted and goes straight to the phone, over your local network or a VPN such as Tailscale. Other addresses are refused."), 13.5, p.dim);
    });
}

fn qr(ui: &mut Ui, s: &str) {
    let Ok(q) = qrcode::QrCode::new(s) else { return };
    let n = q.width();
    let side = 168.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, crate::i18n::t_args("QR code for {url}", &[("url", s)])));
    // Scanners need dark on light with a quiet edge, whatever the theme.
    ui.painter().rect_filled(r, 6.0, Color32::WHITE);
    let k = side / (n + 6) as f32;
    for (i, c) in q.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            let o = r.min + vec2((i % n + 3) as f32 * k, (i / n + 3) as f32 * k);
            ui.painter().rect_filled(Rect::from_min_size(o, Vec2::splat(k + 0.3)), 0.0, Color32::BLACK);
        }
    }
}
