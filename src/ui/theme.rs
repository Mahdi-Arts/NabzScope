//! Colors, fonts and text sizes.

use crate::settings::{Settings, Tint};
use crate::egui;
use crate::egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, ecolor::Hsva};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub cpu: Color32,
    pub kernel: Color32,
    pub mem: Color32,
    pub gpu: Color32,
    pub npu: Color32,
    pub disk: Color32,
    pub net: Color32,
    pub power: Color32,
    pub temp: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub glow: bool,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const DARK: Palette = Palette {
    dark: true,
    bg: c(0x0b0e13),
    panel: c(0x10141b),
    card: c(0x151a23),
    line: c(0x283142),
    text: c(0xe9eef6),
    dim: c(0x94a1b5),
    accent: c(0x5b9bff),
    cpu: c(0x4ade80),
    kernel: c(0xf87171),
    mem: c(0xc084fc),
    gpu: c(0x60a5fa),
    npu: c(0xf472b6),
    disk: c(0x2dd4bf),
    net: c(0x38bdf8),
    power: c(0xfacc15),
    temp: c(0xfb923c),
    good: c(0x4ade80),
    warn: c(0xfbbf24),
    bad: c(0xf87171),
    glow: true,
};

const LIGHT: Palette = Palette {
    dark: false,
    bg: c(0xf4f6f9),
    panel: c(0xe9edf3),
    card: c(0xffffff),
    line: c(0xc9d1dd),
    text: c(0x161b24),
    dim: c(0x55617a),
    accent: c(0x1f5fd1),
    cpu: c(0x15803d),
    kernel: c(0xc81e1e),
    mem: c(0x8b2fd6),
    gpu: c(0x1d5fd6),
    npu: c(0xbe1f73),
    disk: c(0x0b7a70),
    net: c(0x0472a8),
    power: c(0x926200),
    temp: c(0xb84a0a),
    good: c(0x15803d),
    warn: c(0x926200),
    bad: c(0xc81e1e),
    glow: false,
};

const SIGNATURE: Palette = Palette {
    dark: true,
    bg: c(0x0a1420),
    panel: c(0x12232d),
    card: c(0x172b38),
    line: c(0x38515f),
    text: c(0xeff9f7),
    dim: c(0xb5cbcb),
    accent: c(0x49d9c4),
    cpu: c(0x49d9c4),
    kernel: c(0xff8c96),
    mem: c(0xb7aeff),
    gpu: c(0x89baff),
    npu: c(0xf3a3d2),
    disk: c(0x85dca1),
    net: c(0x78d7f1),
    power: c(0xf5c66a),
    temp: c(0xf4ab7a),
    good: c(0x85dca1),
    warn: c(0xf5c66a),
    bad: c(0xff8c96),
    glow: true,
};

const OBSIDIAN: Palette = Palette {
    dark: true,
    bg: c(0x000000),
    panel: c(0x090b10),
    card: c(0x11151b),
    line: c(0x394451),
    text: c(0xf7f8fb),
    dim: c(0xb9c1ce),
    accent: c(0x8aaeff),
    cpu: c(0x6ce7a1),
    kernel: c(0xff858c),
    mem: c(0xd3aeff),
    gpu: c(0x8ebbff),
    npu: c(0xf2a5dc),
    disk: c(0x67d8c8),
    net: c(0x77d6f7),
    power: c(0xf7ca70),
    temp: c(0xffb17c),
    good: c(0x6ce7a1),
    warn: c(0xf7ca70),
    bad: c(0xff858c),
    glow: false,
};

const IVORY: Palette = Palette {
    dark: false,
    bg: c(0xf4ebdd),
    panel: c(0xebe2d4),
    card: c(0xfffcf6),
    line: c(0x888371),
    text: c(0x242920),
    dim: c(0x50554d),
    accent: c(0x00695e),
    cpu: c(0x176d4b),
    kernel: c(0xa62a36),
    mem: c(0x6f3999),
    gpu: c(0x245b91),
    npu: c(0x922665),
    disk: c(0x147364),
    net: c(0x126588),
    power: c(0x785500),
    temp: c(0x9a411c),
    good: c(0x176d4b),
    warn: c(0x785500),
    bad: c(0xa62a36),
    glow: false,
};

const CLARITY: Palette = Palette {
    dark: true,
    bg: c(0x151b25),
    panel: c(0x202a39),
    card: c(0x273242),
    line: c(0x64768a),
    text: c(0xffffff),
    dim: c(0xd8e2ed),
    accent: c(0x9ed9ff),
    cpu: c(0x8bd5ff),
    kernel: c(0xffb28c),
    mem: c(0xf2c66d),
    gpu: c(0xb9abff),
    npu: c(0xf1b8e5),
    disk: c(0x91ded0),
    net: c(0x91c9fc),
    power: c(0xf9d78a),
    temp: c(0xffb28c),
    good: c(0x8bd5ff),
    warn: c(0xf9d78a),
    bad: c(0xffb28c),
    glow: false,
};

impl Palette {
    pub fn new(s: &Settings, system: Option<&Palette>) -> Self {
        let mut p = match s.tint {
            Tint::System => *system.unwrap_or(&DARK),
            Tint::Light => LIGHT,
            Tint::Dark => DARK,
            Tint::Green => mono(0.36, 0.75),
            Tint::Amber => mono(0.11, 0.85),
            Tint::Blue => mono(0.58, 0.72),
            Tint::Red => mono(0.0, 0.75),
            Tint::Purple => mono(0.77, 0.6),
            Tint::Mono => mono(0.0, 0.0),
            Tint::Signature => SIGNATURE,
            Tint::Obsidian => OBSIDIAN,
            Tint::Ivory => IVORY,
            Tint::Clarity => CLARITY,
        };
        if s.saturation != 7 {
            let k = s.saturation as f32 / 7.0;
            p.each(|c| {
                let mut h = Hsva::from(*c);
                h.s = (h.s * k).clamp(0.0, 1.0);
                *c = h.into();
            });
        }
        if s.high_contrast {
            let (ink, paper) = if p.dark { (Color32::WHITE, Color32::BLACK) } else { (Color32::BLACK, Color32::WHITE) };
            (p.bg, p.panel, p.card, p.text, p.dim, p.line) = (paper, paper, paper, ink, ink, ink);
            p.glow = false;
        }
        p.glow &= s.glow;
        p
    }

    fn each(&mut self, mut f: impl FnMut(&mut Color32)) {
        for c in [
            &mut self.bg, &mut self.panel, &mut self.card, &mut self.line, &mut self.text, &mut self.dim, &mut self.accent, &mut self.cpu, &mut self.kernel, &mut self.mem, &mut self.gpu, &mut self.npu,
            &mut self.disk, &mut self.net, &mut self.power, &mut self.temp, &mut self.good, &mut self.warn, &mut self.bad,
        ] {
            f(c);
        }
    }

    pub fn load(&self, pct: f32) -> Color32 {
        if pct >= 90.0 { self.bad } else if pct >= 70.0 { self.warn } else { self.good }
    }

    pub fn apply(&self, ctx: &egui::Context, text_size: u16) {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = self.bg;
        v.window_fill = self.card;
        v.window_stroke = Stroke::new(1.0, self.line);
        v.extreme_bg_color = mix(self.bg, if self.dark { Color32::BLACK } else { Color32::WHITE }, 0.4);
        v.faint_bg_color = mix(self.bg, self.text, 0.035);
        v.override_text_color = Some(self.text);
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = mix(self.bg, self.accent, 0.38);
        v.selection.stroke = Stroke::new(1.0, self.text);
        v.warn_fg_color = self.warn;
        v.error_fg_color = self.bad;
        let r = CornerRadius::same(6);
        let w = &mut v.widgets;
        for (s, amount, line) in [(&mut w.noninteractive, 0.0, self.line), (&mut w.inactive, 0.09, self.line), (&mut w.hovered, 0.16, self.dim), (&mut w.active, 0.24, self.accent), (&mut w.open, 0.12, self.dim)] {
            s.bg_fill = mix(self.card, self.text, amount);
            s.weak_bg_fill = s.bg_fill;
            s.bg_stroke = Stroke::new(1.0, line);
            s.fg_stroke = Stroke::new(1.0, self.text);
            s.corner_radius = r;
            s.expansion = 0.0;
        }
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = r;
        // Keyboard focus must be easy to see.
        v.widgets.active.bg_stroke = Stroke::new(2.0, self.accent);
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.all_styles_mut(|s| {
            s.visuals = v.clone();
            s.text_styles = [
                (TextStyle::Small, FontId::proportional(12.5)),
                (TextStyle::Body, FontId::proportional(14.5)),
                (TextStyle::Button, FontId::proportional(14.5)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
                (TextStyle::Heading, FontId::new(24.0, heading())),
            ]
            .into();
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 26.0;
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            s.spacing.scroll.bar_width = 8.0;
            s.interaction.selectable_labels = false;
        });
        ctx.set_zoom_factor(text_size as f32 / 100.0);
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// One phosphor color. Readings differ in brightness instead of hue.
fn mono(h: f32, s: f32) -> Palette {
    let k = |s2: f32, v: f32| -> Color32 { Hsva::new(h, s * s2, v, 1.0).into() };
    // Hsva is linear, so dark values here are smaller than they look.
    let mut p = Palette {
        dark: true,
        bg: k(0.9, 0.006),
        panel: k(0.9, 0.009),
        card: k(0.9, 0.013),
        line: k(0.8, 0.06),
        text: k(0.25, 0.86),
        dim: k(0.5, 0.36),
        accent: k(0.9, 0.65),
        ..DARK
    };
    (p.cpu, p.kernel, p.mem, p.gpu, p.npu, p.disk, p.net, p.power, p.temp) =
        (k(0.9, 0.8), k(0.7, 0.32), k(0.85, 0.7), k(0.8, 0.6), k(0.8, 0.55), k(0.9, 0.7), k(0.85, 0.62), k(0.7, 0.9), k(0.6, 0.82));
    (p.good, p.warn, p.bad) = (k(0.9, 0.7), k(0.6, 0.85), k(0.2, 1.0));
    p
}

/// Follows COSMIC light/dark mode or the current Omarchy theme, with a safe dark fallback.
#[derive(Default)]
pub struct SystemTheme {
    pub palette: Option<Palette>,
    text: String,
    checked: Option<std::time::Instant>,
}

impl SystemTheme {
    /// True when the colors changed.
    pub fn poll(&mut self) -> bool {
        if self.checked.is_some_and(|c| c.elapsed().as_secs() < 2) {
            return false;
        }
        self.checked = Some(std::time::Instant::now());
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let cosmic = desktop.split(':').any(|part| part.eq_ignore_ascii_case("COSMIC"));
        let raw = if cosmic {
            std::fs::read_to_string(crate::paths::config_home().join("cosmic/com.system76.CosmicTheme.Mode/v1/is_dark")).unwrap_or_default()
        } else {
            [crate::paths::state_home(), crate::paths::config_home()].iter().find_map(|d| std::fs::read_to_string(d.join("omarchy/current/theme/colors.toml")).ok()).unwrap_or_default()
        };
        let text = format!("{}:{raw}", if cosmic { "cosmic" } else { "omarchy" });
        if text == self.text {
            return false;
        }
        self.palette = if cosmic { cosmic_dark_mode(&raw).map(|dark| if dark { DARK } else { LIGHT }) } else { omarchy(&raw) };
        self.text = text;
        true
    }
}

fn cosmic_dark_mode(text: &str) -> Option<bool> {
    match text.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn omarchy(t: &str) -> Option<Palette> {
    let get = |k: &str| -> Option<Color32> {
        let v = t.lines().find_map(|l| {
            let (a, b) = l.split_once('=')?;
            (a.trim() == k).then(|| b.trim().trim_matches('"'))
        })?;
        Color32::from_hex(v).ok()
    };
    let (bg, text) = (get("background")?, get("foreground")?);
    let dark = luma(bg) < luma(text);
    let base = if dark { DARK } else { LIGHT };
    // Themes reuse colors freely; a reading must still stand out from the background.
    let pick = |keys: &[&str], or: Color32| keys.iter().filter_map(|k| get(k)).find(|c| contrast(*c, bg) >= 3.0).map_or(or, |mut c| {
        // Themes pick these for large blocks of color; here they are also text.
        for _ in 0..12 {
            if contrast(c, bg) >= 5.0 {
                break;
            }
            c = mix(c, text, 0.1);
        }
        c
    });
    Some(Palette {
        dark,
        bg,
        panel: get("dark_background").or(get("color0")).unwrap_or(mix(bg, Color32::BLACK, 0.2)),
        card: get("lighter_background").unwrap_or(mix(bg, text, 0.05)),
        line: mix(bg, text, 0.2),
        text,
        dim: mix(bg, text, 0.68),
        accent: pick(&["accent", "blue", "color4"], base.accent),
        cpu: pick(&["bright_green", "green", "color2"], base.cpu),
        kernel: pick(&["red", "bright_red", "color1"], base.kernel),
        mem: pick(&["bright_magenta", "magenta", "color5"], base.mem),
        gpu: pick(&["bright_blue", "blue", "color4"], base.gpu),
        npu: pick(&["bright_magenta", "color13"], base.npu),
        disk: pick(&["cyan", "color6"], base.disk),
        net: pick(&["bright_cyan", "blue", "color14"], base.net),
        power: pick(&["yellow", "color3"], base.power),
        temp: pick(&["orange", "bright_yellow", "color11"], base.temp),
        good: pick(&["green", "bright_green", "color2"], base.good),
        warn: pick(&["yellow", "color3"], base.warn),
        bad: pick(&["red", "bright_red", "color1"], base.bad),
        glow: dark,
    })
}

fn luma(c: Color32) -> f32 {
    let [r, g, b, _] = egui::Rgba::from(c).to_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luma(a) + 0.05, luma(b) + 0.05);
    a.max(b) / a.min(b)
}

pub fn heading() -> FontFamily {
    FontFamily::Name("heading".into())
}
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn fonts() -> FontDefinitions {
    // All shipped typefaces are explicit; never pull in epaint's Ubuntu/Hack bundle.
    let mut f = FontDefinitions::empty();
    let mut add = |n: &str, b: &'static [u8]| f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    add("barlow", include_bytes!("../../assets/fonts/Barlow-Regular.ttf"));
    add("barlow-bold", include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf"));
    add("chakra", include_bytes!("../../assets/fonts/ChakraPetch-SemiBold.ttf"));
    add("plex", include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf"));
    add("vazirmatn", include_bytes!("../../assets/fonts/Vazirmatn.ttf"));
    // The five egui special symbols are the MIT-licensed subset, not text or emoji
    // fonts. Keep the upstream scaling and a separate named family.
    f.font_data.insert("egui-icons".into(), Arc::new(
        FontData::from_static(include_bytes!("../../assets/fonts/egui-icons.ttf"))
            .tweak(egui::FontTweak { scale: 0.90, ..Default::default() }),
    ));
    f.families.insert(FontFamily::Proportional, vec!["barlow".into(), "vazirmatn".into(), "egui-icons".into()]);
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    // Keep our original brand fonts first. Phosphor precedes egui-icons as before,
    // because some private-use glyphs overlap; explicit logo consumers can select
    // the dedicated family. eframe's system font provider covers other scripts.
    let with = |first: &str| -> Vec<String> {
        let mut names = vec![first, "vazirmatn", "phosphor", "egui-icons"];
        if first != "barlow" {
            names.push("barlow");
        }
        names.into_iter().map(str::to_owned).collect()
    };
    f.families.insert(heading(), with("chakra"));
    f.families.insert(bold(), with("barlow-bold"));
    f.families.insert(FontFamily::Proportional, with("barlow"));
    f.families.insert(FontFamily::Monospace, with("plex"));
    f.families.insert(FontFamily::Name("egui-icons".into()), vec!["egui-icons".into()]);
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_font_families_and_glyphs() {
        let definitions = fonts();
        for unavailable in ["Ubuntu-Light", "Hack", "NotoEmoji-Regular", "emoji-icon-font"] {
            assert!(!definitions.font_data.contains_key(unavailable));
        }
        let expected = [
            (FontFamily::Proportional, vec!["barlow", "vazirmatn", "phosphor", "egui-icons"]),
            (FontFamily::Monospace, vec!["plex", "vazirmatn", "phosphor", "egui-icons", "barlow"]),
            (heading(), vec!["chakra", "vazirmatn", "phosphor", "egui-icons", "barlow"]),
            (bold(), vec!["barlow-bold", "vazirmatn", "phosphor", "egui-icons", "barlow"]),
            (FontFamily::Name("egui-icons".into()), vec!["egui-icons"]),
        ];
        for (family, names) in &expected {
            assert_eq!(definitions.families[family].iter().map(String::as_str).collect::<Vec<_>>(), *names);
            assert!(names.iter().all(|n| definitions.font_data.contains_key(*n)));
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(definitions);
        let _ = ctx.run_pass(Default::default(), |ctx| {
            ctx.fonts_mut(|f| {
                for family in [FontFamily::Proportional, FontFamily::Monospace, heading(), bold()] {
                    assert!(f.has_glyphs(&FontId::new(14., family.clone()), "Persian فارسی پچژگکی ۱۲۳ √±×÷∑∞≤≥≈µ°−…"), "{family:?}");
                }
                let icons = FontId::new(14., FontFamily::Name("phosphor".into()));
                for icon in [egui_phosphor::regular::CPU, egui_phosphor::regular::GEAR, egui_phosphor::regular::HOUSE] {
                    assert!(f.has_glyphs(&icons, icon), "Phosphor icon {icon:?}");
                }
                let logos = FontId::new(14., FontFamily::Name("egui-icons".into()));
                for c in ['\u{e618}', '\u{e61f}', '\u{e624}', '\u{e625}', '\u{f8ff}'] {
                    assert!(f.has_glyph(&logos,c), "egui icon {c:?}");
                }
            });
        });
    }

    #[test]
    fn every_tint_is_readable() {
        for tint in Tint::ALL {
            for hc in [false, true] {
                let p = Palette::new(&Settings { tint, high_contrast: hc, ..Default::default() }, None);
                for (n, c, min) in [("text", p.text, 7.0), ("dim", p.dim, 4.5), ("cpu", p.cpu, 3.0), ("kernel", p.kernel, 3.0), ("mem", p.mem, 3.0), ("power", p.power, 3.0), ("accent", p.accent, 3.0)] {
                    for (b, bg) in [("bg", p.bg), ("panel", p.panel), ("card", p.card)] {
                        assert!(contrast(c, bg) >= min, "{tint:?} {n} on {b}: {:.1}", contrast(c, bg));
                    }
                }
            }
        }
    }

    #[test]
    fn cosmic_mode_is_strict_and_uses_built_in_palettes() {
        assert_eq!(cosmic_dark_mode("true\n"), Some(true));
        assert_eq!(cosmic_dark_mode("false"), Some(false));
        for invalid in ["", "True", "0", "false\ntrue", "corrupt"] { assert_eq!(cosmic_dark_mode(invalid), None); }
        assert!(cosmic_dark_mode("true").map(|dark| if dark { DARK } else { LIGHT }).unwrap().dark);
        assert!(!cosmic_dark_mode("false").map(|dark| if dark { DARK } else { LIGHT }).unwrap().dark);
    }

    #[test]
    fn omarchy_colors() {
        let p = omarchy("mode = \"dark\"\naccent = \"#faa968\"\nbackground = \"#05182e\"\nforeground = \"#f6dcac\"\nred = \"#06192f\"\n").unwrap();
        assert!(p.dark);
        assert_eq!(p.accent, c(0xfaa968));
        assert_eq!(p.bad, DARK.bad, "an unreadable theme color is replaced");
        assert!(omarchy("").is_none());
    }
}
