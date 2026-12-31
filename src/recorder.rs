//! Flight recorder files (`.tligtrace`): gzip-compressed JSON lines, one
//! header followed by one snapshot per line. See docs/recordings.md.

use crate::model::{Reading, Snapshot};
use crate::privacy::PublicSnapshot;
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const EXTENSION: &str = "tligtrace";
const FORMAT: &str = "tlig-trace";
const VERSION: u32 = 1;
// Conservative preview limits, not a claim about exact process RSS.
const MAX_BYTES: u64 = 64 << 20;
const MAX_LINE: usize = 8 << 20;
const MAX_HEADER: usize = 64 << 10;
const MAX_RETAINED: usize = 128 << 20;
const MAX_FRAMES: usize = 36_000;

#[derive(Clone, Copy)]
struct LoadLimits {
    bytes: u64,
    line: usize,
    header: usize,
    retained: usize,
    frames: usize,
}
impl Default for LoadLimits {
    fn default()->Self{Self{bytes:MAX_BYTES,line:MAX_LINE,header:MAX_HEADER,retained:MAX_RETAINED,frames:MAX_FRAMES}}
}

#[derive(Debug, PartialEq, Eq)]
enum LineRead { Line, Eof, Incomplete, Limit }

// Read at most the caller's remaining byte/line budget. One lookahead
// byte (bounded by decoder Take) distinguishes a limit from a real EOF.
// A JSON value without its newline is not a complete trace record.
fn read_line(r:&mut impl BufRead,line:&mut Vec<u8>,remaining:&mut u64,max_line:usize)->std::io::Result<LineRead>{
    line.clear();
    loop{
        let b=r.fill_buf()?;
        if b.is_empty(){return Ok(if line.is_empty(){LineRead::Eof}else{LineRead::Incomplete});}
        let room=max_line.saturating_sub(line.len());
        let n=room.min((*remaining).min(usize::MAX as u64) as usize).min(b.len());
        if n==0{return Ok(LineRead::Limit);}
        let newline=b[..n].iter().position(|x|*x==b'\n');
        let take=newline.map_or(n,|i|i+1);
        if line.try_reserve(take).is_err(){return Ok(LineRead::Limit);}
        line.extend_from_slice(&b[..take]);
        r.consume(take);*remaining-=take as u64;
        if newline.is_some(){return Ok(LineRead::Line);}
    }
}

fn vec_heap<T>(v:&Vec<T>)->usize{v.capacity().saturating_mul(std::mem::size_of::<T>())}
fn denied_heap<T>(v:&Reading<T>)->usize{if let Reading::Denied(s)=v{s.capacity()}else{0}}
fn opt_string(v:&Option<String>)->usize{v.as_ref().map_or(0,String::capacity)}

// Account for retained vector capacities, heap strings, Arc allocations and
// a conservative multiplier, rather than counting only decompressed text.
// The parser's single transient frame is separately bounded by MAX_LINE.
// Allocation overhead/RSS vary, so this is a protective estimate only.
fn retained_frame(s:&Snapshot,line_len:usize)->usize{
    use std::mem::size_of;
    let mut n=size_of::<Snapshot>()+2*size_of::<usize>();
    let mut add=|v:usize|{n=n.saturating_add(v);};
    add(vec_heap(&s.cpu.cores));
    add(vec_heap(&s.disks));for d in &s.disks{add(d.name.capacity());}
    add(vec_heap(&s.nets));for d in &s.nets{add(d.name.capacity());}
    add(vec_heap(&s.gpus));for g in &s.gpus{add(g.name.capacity());add(g.driver.capacity());add(denied_heap(&g.busy));}
    add(vec_heap(&s.npus));for g in &s.npus{add(g.name.capacity());add(denied_heap(&g.busy));}
    add(vec_heap(&s.temps));for t in &s.temps{add(t.chip.capacity());add(t.label.capacity());}
    add(vec_heap(&s.fans));for f in &s.fans{add(f.label.capacity());}
    add(denied_heap(&s.power.watts));add(s.power.source.capacity());
    add(vec_heap(&s.power.domains));for (name,_) in &s.power.domains{add(name.capacity());}
    add(vec_heap(&s.power.batteries));for b in &s.power.batteries{add(b.name.capacity());add(b.status.capacity());}
    add(opt_string(&s.power.profile));add(opt_string(&s.power.governor));add(opt_string(&s.power.driver));add(opt_string(&s.power.preference));
    add(vec_heap(&s.procs));
    for p in &s.procs{
        add(size_of::<crate::model::ProcFacts>()+2*size_of::<usize>());
        add(p.facts.name.capacity());add(p.facts.cmdline.capacity());add(p.facts.exe.capacity());add(p.facts.user.capacity());add(opt_string(&p.facts.app));
        add(denied_heap(&p.read_bps));add(denied_heap(&p.write_bps));add(denied_heap(&p.net_bps));add(denied_heap(&p.gpu));
    }
    n.max(line_len).saturating_mul(2)
}
fn retained_header(h:&Header)->usize{
    std::mem::size_of::<Header>().saturating_add(h.format.capacity()).saturating_add(h.app.capacity()).saturating_add(h.cpu.capacity()).saturating_mul(2)
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub app: String,
    pub created: f64,
    pub interval_ms: u64,
    pub cpu: String,
}

pub struct Writer {
    out: GzEncoder<BufWriter<File>>,
    pub path: PathBuf,
    pub frames: usize,
    first: f64,
    last: f64,
    public: PublicSnapshot,
}

impl Writer {
    pub fn create(folder: &Path, interval_ms: u64) -> std::io::Result<Self> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        let created = crate::fmt::now();
        let stem = crate::fmt::datetime(created).replace(':', "-").replace(' ', " at ");
        // Two recordings in the same second must not overwrite each other.
        let (path, file) = (0..100)
            .find_map(|i| {
                let n = if i == 0 { format!("{stem}.{EXTENSION}") } else { format!("{stem} ({i}).{EXTENSION}") };
                let p = folder.join(n);
                match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&p) {
                    Ok(f) => Some(Ok((p, f))),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(e) => Some(Err(e)),
                }
            })
            .unwrap_or_else(|| Err(std::io::Error::other("too many recordings with this name")))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        let mut w = Self { out: GzEncoder::new(BufWriter::new(file), Compression::fast()), path, frames: 0, first: 0.0, last: 0.0, public: PublicSnapshot::default() };
        // Do not include a raw hardware identity in a shareable trace header.
        let h = Header { format: FORMAT.into(), version: VERSION, app: env!("CARGO_PKG_VERSION").into(), created, interval_ms, cpu: String::new() };
        serde_json::to_writer(&mut w.out, &h)?;
        w.out.write_all(b"\n")?;
        Ok(w)
    }

    pub fn push(&mut self, s: &Snapshot) -> std::io::Result<()> {
        let s = self.public.project(s).map_err(std::io::Error::other)?;
        serde_json::to_writer(&mut self.out, &s)?;
        self.out.write_all(b"\n")?;
        if self.frames == 0 {
            self.first = s.t;
        }
        self.last = s.t;
        self.frames += 1;
        // If the computer crashes, everything up to the last flush can still be replayed.
        if self.frames.is_multiple_of(10) {
            self.out.flush()?;
        }
        Ok(())
    }

    pub fn seconds(&self) -> f64 {
        self.last - self.first
    }

    pub fn finish(self) -> std::io::Result<PathBuf> {
        let mut f = self.out.finish()?;
        f.flush()?;
        f.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(self.path)
    }
}

pub struct Recording {
    pub header: Header,
    pub frames: Vec<Arc<Snapshot>>,
    pub path: PathBuf,
    /// The file ended early, for example after a power cut.
    pub cut_short: bool,
    /// A safety budget stopped loading an otherwise potentially valid trace.
    pub limit_reached: bool,
}

impl Recording {
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::load_with_limits(path,LoadLimits::default())
    }

    fn load_with_limits(path:&Path,limits:LoadLimits)->Result<Self,String>{
        let f=File::open(path).map_err(|e|format!("Couldn't open {}: {e}",path.display()))?;
        // An extra decompressed byte is allowed only to distinguish EOF from
        // budget exhaustion. The actual buffered stream cannot exceed this cap.
        let mut r=BufReader::new(MultiGzDecoder::new(BufReader::new(f)).take(limits.bytes.saturating_add(1)));
        let mut remaining=limits.bytes;
        let bad=||"This isn't a NabzScope recording.".to_owned();
        let limit_error=||"Recording exceeds safe replay limits before the first frame. Use a smaller recording.".to_owned();
        let mut line=Vec::new();
        match read_line(&mut r,&mut line,&mut remaining,limits.header).map_err(|_|bad())?{
            LineRead::Line=>{},LineRead::Limit=>return Err(limit_error()),_=>return Err(bad()),
        }
        let header:Header=serde_json::from_slice(&line).map_err(|_|bad())?;
        if header.format!=FORMAT{return Err(bad());}
        if header.version>VERSION{return Err("This recording was made by a newer version. Update NabzScope to open it.".into());}
        let mut retained=retained_header(&header);
        if retained>limits.retained{return Err(limit_error());}
        let mut frames:Vec<Arc<Snapshot>>=Vec::new();
        let mut cut_short=false;
        let mut limit_reached=false;
        loop{
            if frames.len()>=limits.frames{
                match r.fill_buf(){Ok(b) if b.is_empty()=>{},Ok(_)=>limit_reached=true,Err(_)=>cut_short=true}
                break;
            }
            match read_line(&mut r,&mut line,&mut remaining,limits.line){
                Ok(LineRead::Eof)=>break,
                Ok(LineRead::Limit)=>{limit_reached=true;break;}
                Ok(LineRead::Incomplete)|Err(_)=>{cut_short=true;break;}
                Ok(LineRead::Line)=>{
                    match serde_json::from_slice::<Snapshot>(&line){
                        Ok(s) if s.t.is_finite() && frames.last().is_none_or(|f|s.t>=f.t)=>{
                            let cost=retained_frame(&s,line.len());
                            // Include vector allocation and Arc pointer capacity.
                            // try_reserve can fail; retain only completed frames.
                            if frames.try_reserve(1).is_err(){limit_reached=true;break;}
                            let proposed=retained.saturating_add(cost);
                            if proposed.saturating_add(vec_heap(&frames))>limits.retained{limit_reached=true;break;}
                            retained=proposed;frames.push(Arc::new(s));
                        }
                        // A finite clock step backwards is skipped, preserving
                        // valid legacy behavior; a non-finite timestamp is corrupt.
                        Ok(s) if s.t.is_finite()=>{},
                        _=>{cut_short=true;break;}
                    }
                }
            }
        }
        if frames.is_empty(){
            return Err(if limit_reached{limit_error()}else if cut_short{"The recording is damaged before the first complete frame.".into()}else{"This recording is empty.".into()});
        }
        Ok(Self{header,frames,path:path.into(),cut_short,limit_reached})
    }

    pub fn duration(&self) -> f64 {
        self.frames.last().map_or(0.0, |l| l.t) - self.frames.first().map_or(0.0, |f| f.t)
    }

    /// The last frame at or before `at` seconds from the start.
    pub fn index_at(&self, at: f64) -> usize {
        let t = self.frames[0].t + at;
        self.frames.partition_point(|f| f.t <= t).saturating_sub(1)
    }
}

/// Saved recordings, newest first: (path, bytes, modified).
pub fn saved(folder: &Path) -> Vec<(PathBuf, u64, f64)> {
    let mut v: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == EXTENSION))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
            Some((e.path(), m.len(), t))
        })
        .collect();
    v.sort_by(|a, b| b.2.total_cmp(&a.2));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Proc, ProcFacts};
    use std::os::unix::fs::PermissionsExt;

    fn dir(n: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tlig-rec-{n}-{}", std::process::id()))
    }

    fn snap(t: f64) -> Snapshot {
        let facts = ProcFacts { name: "app".into(), cmdline: "app --password=hunter2".into(), user: "me".into(), ..Default::default() };
        let mut s = Snapshot { t, procs: vec![Proc { pid: 9, facts: Arc::new(facts), ..Default::default() }], ..Default::default() };
        s.cpu.usage = Some(t as f32);
        s
    }

    #[test]
    fn round_trip_without_private_details() {
        let d = dir("a");
        let mut w = Writer::create(&d, 1000).unwrap();
        for i in 0..25 {
            w.push(&snap(100.0 + i as f64)).unwrap();
        }
        assert_eq!(w.seconds(), 24.0);
        let p = w.finish().unwrap();
        let r = Recording::load(&p).unwrap();
        assert_eq!((r.frames.len(), r.duration(), r.cut_short, r.limit_reached), (25, 24.0, false, false));
        assert_eq!(r.frames[3].cpu.usage, Some(103.0));
        assert_eq!(r.frames[0].procs[0].facts.name, "Process 1");
        assert_eq!(r.frames[0].procs[0].pid, r.frames[24].procs[0].pid);
        assert_ne!(r.frames[0].procs[0].pid, 9);
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(r.header.cpu.is_empty());
        assert_eq!(r.frames[0].procs[0].facts.cmdline, "");
        assert_eq!((r.index_at(0.0), r.index_at(3.9), r.index_at(999.0)), (0, 3, 24));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn survives_a_crash_and_rejects_junk() {
        let d = dir("b");
        let mut w = Writer::create(&d, 1000).unwrap();
        for i in 0..35 {
            w.push(&snap(i as f64)).unwrap();
        }
        let p = w.finish().unwrap();
        let bytes = std::fs::read(&p).unwrap();
        std::fs::write(&p, &bytes[..bytes.len() - 60]).unwrap();
        let r = Recording::load(&p).unwrap();
        assert!(r.cut_short && !r.limit_reached && r.frames.len() >= 25, "{}", r.frames.len());
        std::fs::write(&p, b"hello").unwrap();
        assert!(Recording::load(&p).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
    fn raw_trace(path:&Path,lines:&[Vec<u8>]){
        let file=File::create(path).unwrap();let mut w=GzEncoder::new(file,Compression::fast());
        for line in lines{w.write_all(line).unwrap();}
        w.finish().unwrap();
    }
    fn raw_header()->Vec<u8>{
        let h=Header{format:FORMAT.into(),version:VERSION,app:"old".into(),..Default::default()};
        let mut b=serde_json::to_vec(&h).unwrap();b.push(b'\n');b
    }
    fn raw_frame(s:&Snapshot)->Vec<u8>{let mut b=serde_json::to_vec(s).unwrap();b.push(b'\n');b}

    #[test]
    fn budget_limit_is_not_corruption_and_exact_eof_is_complete(){
        let d=dir("limits");std::fs::create_dir_all(&d).unwrap();let p=d.join("trace.tligtrace");
        let h=raw_header();let a=raw_frame(&snap(1.0));let b=raw_frame(&snap(2.0));
        raw_trace(&p,&[h.clone(),a.clone(),b.clone()]);
        let exact=LoadLimits{bytes:(h.len()+a.len()+b.len()) as u64,frames:2,..Default::default()};
        let r=Recording::load_with_limits(&p,exact).unwrap();assert_eq!(r.frames.len(),2);assert!(!r.limit_reached&&!r.cut_short);
        let r=Recording::load_with_limits(&p,LoadLimits{frames:1,..exact}).unwrap();assert_eq!(r.frames.len(),1);assert!(r.limit_reached&&!r.cut_short);
        let r=Recording::load_with_limits(&p,LoadLimits{bytes:(h.len()+a.len()) as u64,..exact}).unwrap();assert_eq!(r.frames.len(),1);assert!(r.limit_reached&&!r.cut_short);
        assert!(Recording::load_with_limits(&p,LoadLimits{bytes:h.len() as u64,..exact}).err().unwrap().contains("safe replay limits"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn line_limit_and_missing_newline_never_accept_partial_record(){
        let d=dir("lines");std::fs::create_dir_all(&d).unwrap();let p=d.join("trace.tligtrace");
        let h=raw_header();let a=raw_frame(&snap(1.0));let mut large=snap(2.0);
        Arc::make_mut(&mut large.procs[0].facts).cmdline="x".repeat(4096);
        let b=raw_frame(&large);raw_trace(&p,&[h.clone(),a.clone(),b.clone()]);
        let l=LoadLimits{line:a.len(),..Default::default()};
        let r=Recording::load_with_limits(&p,l).unwrap();assert_eq!(r.frames.len(),1);assert!(r.limit_reached&&!r.cut_short);
        assert!(Recording::load_with_limits(&p,LoadLimits{line:a.len()-1,..l}).err().unwrap().contains("safe replay limits"));
        raw_trace(&p,&[h.clone(),a.clone(),b[..b.len()-1].to_vec()]);
        let r=Recording::load(&p).unwrap();assert_eq!(r.frames.len(),1);assert!(r.cut_short&&!r.limit_reached);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn retained_budget_uses_heap_and_preserves_legacy_local_details(){
        let d=dir("heap");std::fs::create_dir_all(&d).unwrap();let p=d.join("trace.tligtrace");
        let h=raw_header();let a=snap(1.0);let mut b=snap(2.0);
        Arc::make_mut(&mut b.procs[0].facts).cmdline="LEGACY_PRIVATE_MARKER".repeat(1024);
        let ah=raw_frame(&a);let bh=raw_frame(&b);
        let header:Header=serde_json::from_slice(&h).unwrap();
        let decoded_a:Snapshot=serde_json::from_slice(&ah).unwrap();
        let decoded_b:Snapshot=serde_json::from_slice(&bh).unwrap();
        let small=retained_frame(&decoded_a,ah.len());let large=retained_frame(&decoded_b,bh.len());assert!(large>small);
        raw_trace(&p,&[h,ah,bh]);
        let r=Recording::load_with_limits(&p,LoadLimits{retained:retained_header(&header)+small+1024,..Default::default()}).unwrap();
        assert_eq!(r.frames.len(),1);assert!(r.limit_reached&&!r.cut_short);
        assert!(Recording::load_with_limits(&p,LoadLimits{retained:1,..Default::default()}).err().unwrap().contains("safe replay limits"));
        let r=Recording::load(&p).unwrap();assert_eq!(r.frames.len(),2);assert!(r.frames[1].procs[0].facts.cmdline.contains("LEGACY_PRIVATE_MARKER"));
        assert!(!serde_json::to_string(&PublicSnapshot::default().project(&r.frames[1]).unwrap()).unwrap().contains("LEGACY_PRIVATE_MARKER"));
        std::fs::remove_dir_all(d).unwrap();
    }

}
