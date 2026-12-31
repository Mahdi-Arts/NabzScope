//! Scoped visual-run ordering for shaped RTL text. Input remains logical Unicode.
use core::ops::Range;
use unicode_bidi::BidiInfo;

/// Return visual-order ranges, each still in logical character order for Harfrust.
pub(super) fn visual_runs(text: &str) -> Option<Vec<(Range<usize>, bool)>> {
    if text.is_ascii() { return None; }
    let bidi = BidiInfo::new(text, None);
    if !bidi.has_rtl() { return None; }
    let mut result = Vec::new();
    for para in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(para, para.range.clone());
        for range in runs {
            if !range.is_empty() {
                let rtl = levels[range.start].is_rtl();
                result.push((range, rtl));
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persian_words_remain_logical_for_shaping() {
        let s = "نمای کلی";
        let runs = visual_runs(s).unwrap();
        assert_eq!(runs, vec![(0..s.len(), true)]);
        assert_eq!(&s[runs[0].0.clone()], "نمای کلی");
        // Font fallback may split at spaces. Reversing the *runs*, not characters,
        // makes the rightmost word visually "نمای".
        let font_runs = ["نمای", " ", "کلی"];
        assert_eq!(font_runs.iter().rev().copied().collect::<Vec<_>>(), ["کلی", " ", "نمای"]);
    }
    #[test]
    fn mixed_latin_number_unit_stays_ltr() {
        let s = "مصرف CPU 42.5 MB/s";
        let r = visual_runs(s).unwrap();
        let visual: Vec<_> = r.iter().map(|(range,rtl)| (&s[range.clone()],*rtl)).collect();
        assert_eq!(visual, [("CPU 42.5 MB/s", false), ("مصرف ", true)]);
    }
    #[test]
    fn mixed_persian_number() {
        let s = "حافظه ۱۲٫۵ GB";
        let r = visual_runs(s).unwrap();
        let visual: Vec<_> = r.iter().map(|(range,rtl)| (&s[range.clone()],*rtl)).collect();
        assert_eq!(visual, [("GB", false), (" ", true), ("۱۲٫۵", false), ("حافظه ", true)]);
    }
    #[test]
    fn english_and_latin_unchanged() {
        assert!(visual_runs("CPU 42.5 MB/s").is_none());
        assert!(visual_runs("Mémoire 12,5 GB").is_none());
        assert!(visual_runs("").is_none());
    }
}
