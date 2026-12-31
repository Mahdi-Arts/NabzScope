//! Interface languages. The English text is the key, so anything not yet
//! translated simply shows in English.

use std::cell::Cell;

thread_local! {
    /// Only the interface thread translates.
    static LANG: Cell<usize> = const { Cell::new(0) };
}

pub const LANGUAGES: [(&str, &str); 14] = [("en", "English"), ("fa", "فارسی"), ("ar", "العربية"), ("tr", "Türkçe"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"), ("ru", "Русский"), ("zh", "中文"), ("it", "Italiano"), ("pt", "Português (Brasil)"), ("ur", "اردو"), ("ja", "日本語"), ("hi", "हिन्दी")];

/// "" follows the system.
pub fn set(code: &str) {
    let sys;
    let code = if code.is_empty() {
        sys = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
        sys.get(..2).unwrap_or("en")
    } else {
        code
    };
    let code = code.split(['_', '-', '.', '@']).next().unwrap_or("en");
    LANG.set(LANGUAGES.iter().position(|l| l.0.eq_ignore_ascii_case(code)).unwrap_or(0));
}

pub fn is_rtl() -> bool {
    matches!(LANGUAGES[LANG.get()].0, "fa" | "ar" | "ur")
}

pub fn t(key: &str) -> &str {
    let l = LANG.get();
    if l == 0 {
        return key;
    }
    table().get(key).map_or(key, |r| r[l - 1])
}

/// Interpolate translated messages without recursively substituting user-provided
/// process names, paths or package names. Unknown placeholders stay visible.
pub fn t_args(key: &str, values: &[(&str, &str)]) -> String {
    let mut remaining = t(key);
    let mut out = String::new();
    while let Some((head, tail)) = remaining.split_once('{') {
        out.push_str(head);
        let Some((name, rest)) = tail.split_once('}') else {
            out.push('{'); out.push_str(tail); return out;
        };
        if let Some((_, value)) = values.iter().find(|(k, _)| *k == name) {
            out.push_str(value);
        } else {
            out.push('{'); out.push_str(name); out.push('}');
        }
        remaining = rest;
    }
    out.push_str(remaining);
    out
}

fn table() -> &'static std::collections::HashMap<&'static str, [&'static str; 13]> {
    static T: std::sync::OnceLock<std::collections::HashMap<&'static str, [&'static str; 13]>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        include_str!("../assets/languages.tsv")
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                Some((*f.first()?, f.get(1..14)?.try_into().ok()?))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn persian_and_english_select_without_affecting_other_languages() {
        super::set("fa");
        assert!(super::is_rtl());
        assert_eq!(super::t("Settings"), "تنظیمات");
        assert_eq!(super::t("NabzScope on GitHub"), "مخزن NabzScope در گیت‌هاب");
        assert_eq!(super::t("CPU, all cores"), "پردازنده، همه هسته‌ها");
        assert_eq!(super::t("untranslated technical key"), "untranslated technical key");
        super::set("en");
        assert!(!super::is_rtl());
        assert_eq!(super::t("Settings"), "Settings");
        super::set("es");
        assert!(!super::is_rtl());
        assert_eq!(super::t("Settings"), "Ajustes");
    }

    #[test]
    fn all_locales_select_and_preserve_rtl() {
        let expected = ["Summary", "نمای کلی", "الملخص", "Genel bakış", "Übersicht", "Résumé", "Resumen", "Сводка", "概览", "Riepilogo", "Resumo", "خلاصہ", "概要", "सारांश"];
        for (i, &(code, _)) in super::LANGUAGES.iter().enumerate() {
            super::set(code);
            assert_eq!(super::is_rtl(), matches!(code, "fa" | "ar" | "ur"));
            let actual = super::t("Summary");
            assert_eq!(actual, expected[i]);
            if i != 0 { assert_ne!(actual, "Summary"); }
        }
        super::set("ar_SA.UTF-8"); assert!(super::is_rtl());
        super::set("fa-IR"); assert!(super::is_rtl());
        super::set("ur-PK"); assert!(super::is_rtl());
        super::set("ja-JP"); assert!(!super::is_rtl());
        super::set("hi-IN"); assert!(!super::is_rtl());
        super::set("zh-CN"); assert!(!super::is_rtl());
        assert_eq!(super::LANG.get(), 8);
        super::set("invalid"); assert_eq!(super::t("Summary"), "Summary");
    }

    #[test]
    fn dynamic_values_are_not_reinterpreted_as_placeholders() {
        super::set("en");
        let key = "{name} cannot be removed because {dependency} still needs it.";
        let rendered = super::t_args(key, &[("name", "pkg{dependency}"), ("dependency", "dependent{name}")]);
        assert_eq!(rendered, "pkg{dependency} cannot be removed because dependent{name} still needs it.");
        assert_eq!(super::t_args("Before {unknown}", &[]), "Before {unknown}");
    }

    #[test]
    fn every_line_has_every_language() {
        let mut seen = std::collections::HashSet::new();
        for l in include_str!("../assets/languages.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let f: Vec<&str> = l.split('\t').collect();
            assert!(f.len() == super::LANGUAGES.len() && f.iter().all(|x| !x.trim().is_empty()), "{l}");
            assert!(seen.insert(f[0]), "twice: {}", f[0]);
        }
        assert!(seen.len() > 100);
    }
}
