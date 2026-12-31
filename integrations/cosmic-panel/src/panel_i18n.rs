//! Applet-only strings; common keys share the main application's table.
use std::{cell::Cell,io::Read,os::unix::fs::OpenOptionsExt,path::PathBuf};
thread_local! { static LANG:Cell<usize> = const { Cell::new(0) }; }
const PANEL:&str=include_str!("panel-languages.tsv");
fn language_index(code:&str)->Option<usize>{
    let base=code.split(['_','-','.','@']).next().unwrap_or("");
    crate::i18n::LANGUAGES.iter().position(|(c,_)|c.eq_ignore_ascii_case(base))
}
fn selected(main:Option<&str>,system:&str)->usize{
    main.filter(|s|!s.is_empty()).and_then(language_index).or_else(||language_index(system)).unwrap_or(0)
}
fn parse_language(bytes:&[u8])->Option<String>{
    let v:serde_json::Value=serde_json::from_slice(bytes).ok()?;
    let s=v.get("language")?.as_str()?;
    (s.is_empty()||language_index(s).is_some()).then(||s.to_owned())
}
fn read_main_language()->Option<String>{
    let base=std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p|p.is_absolute())
        .or_else(||std::env::var_os("HOME").map(PathBuf::from).filter(|p|p.is_absolute()).map(|p|p.join(".config")))?;
    // Main NabzScope paths::config() intentionally retains legacy tlig-benchmark.
    // Read only the language value; no writes, no log of settings or paths.
    let file=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK)
        .open(base.join("tlig-benchmark/settings.json")).ok()?;
    let meta=file.metadata().ok()?;
    if !meta.is_file()||meta.len()>65536{return None;}
    let mut bytes=Vec::new();file.take(65537).read_to_end(&mut bytes).ok()?;
    if bytes.len()>65536{return None;}
    parse_language(&bytes)
}
/// At startup and popup reopening only; no additional sampling or periodic IO.
pub fn refresh(){
    let main=read_main_language();
    let sys=["LC_ALL","LC_MESSAGES","LANG"].iter().find_map(|k|std::env::var(k).ok().filter(|v|!v.is_empty())).unwrap_or_default();
    let n=selected(main.as_deref(),&sys);
    LANG.set(n);crate::i18n::set(crate::i18n::LANGUAGES[n].0);
}
pub fn t(key:&'static str)->&'static str{
    let lang=LANG.get();
    if lang==0{return key;}
    for line in PANEL.lines().filter(|l|!l.starts_with('#')){
        let mut f=line.split('\t');
        if f.next()==Some(key){return f.nth(lang-1).filter(|s|!s.is_empty()).unwrap_or(key);}
    }
    crate::i18n::t(key)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn locale_and_main_setting(){assert_eq!(selected(Some("fa"),"en_US.UTF-8"),1);assert_eq!(selected(Some(""),"ja_JP.UTF-8"),12);assert_eq!(selected(Some("invalid"),"hi_IN.UTF-8"),13);assert_eq!(selected(None,"pt-BR.UTF-8"),10);assert_eq!(selected(None,"C.UTF-8"),0);assert_eq!(parse_language(br#"{"language":"ur","unused":true}"#).as_deref(),Some("ur"));assert_eq!(parse_language(br#"{"language":2}"#),None);}
    #[test]fn catalog_shape(){let mut keys=std::collections::BTreeSet::new();for l in PANEL.lines().filter(|l|!l.starts_with('#')){let f:Vec<_>=l.split('\t').collect();assert_eq!(f.len(),14);assert!(f.iter().all(|s|!s.is_empty()));assert!(keys.insert(f[0]));}assert_eq!(keys.len(),17);}
}
