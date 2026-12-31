//! Decorative live-data screensavers, not a system lock. Missing readings are
//! never converted into real zeroes. Geometry is bounded and purely painter-based.
use super::theme::{Palette, heading, mix};
use crate::{fmt, i18n::t, model::Snapshot, settings::Settings};
use crate::egui::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SaverDesign {
    #[default]
    PulseSignature,
    StarTunnel,
    OrbitalCores,
    Aurora,
    Chronos,
    ThermalMap,
    DataStreams,
    MemoryBlocks,
    GpuSpectrum,
    DiskFlow,
    ObsidianMinimal,
    MatrixGrid,
    LiveDashboard,
    Constellation,
}
impl SaverDesign {
    pub const ALL: [Self; 14] = [Self::PulseSignature, Self::StarTunnel, Self::OrbitalCores, Self::Aurora, Self::Chronos, Self::ThermalMap, Self::DataStreams, Self::MemoryBlocks, Self::GpuSpectrum, Self::DiskFlow, Self::ObsidianMinimal, Self::MatrixGrid, Self::LiveDashboard, Self::Constellation];
    pub fn name(self) -> &'static str {
        match self {
            Self::PulseSignature => "Pulse Signature", Self::StarTunnel => "Star Tunnel",
            Self::OrbitalCores => "Orbital Cores", Self::Aurora => "Aurora", Self::Chronos => "Chronos",
            Self::ThermalMap => "Thermal Map", Self::DataStreams => "Data Streams",
            Self::MemoryBlocks => "Memory Blocks", Self::GpuSpectrum => "GPU Spectrum",
            Self::DiskFlow => "Disk Flow", Self::ObsidianMinimal => "Obsidian Minimal",
            Self::MatrixGrid => "Matrix Grid", Self::LiveDashboard => "Live Dashboard",
            Self::Constellation => "Constellation",
        }
    }
}
#[derive(Default)]
pub struct Saver {
    phase: f32,
    last_generation: Option<u64>,
    cpu_history: VecDeque<Option<f32>>,
}
fn fraction(v: Option<f32>) -> Option<f32> {
    v.filter(|n| n.is_finite() && (0.0..=100.0).contains(n)).map(|n| n / 100.0)
}
fn reading(v: Option<f32>) -> Option<f32> { v.filter(|n| n.is_finite()) }
fn rate(v: Option<f32>) -> Option<f32> { reading(v).filter(|n| *n >= 0.0) }
fn ratio(used: u64, total: u64) -> Option<f32> {
    (total > 0 && used <= total).then(|| used as f32 / total as f32)
}
fn rate_scale(v: Option<f32>) -> Option<f32> {
    rate(v).map(|n| (1.0 + n).log10().min(9.0) / 9.0)
}
fn temperature(v: Option<f32>) -> Option<f32> {
    reading(v).map(|n| ((n - 20.0) / 85.0).clamp(0.0, 1.0))
}
fn value(v: Option<f32>) -> String { fmt::opt(v, |n| format!("{:.0}%", n * 100.0)) }
fn tone(opt: Option<f32>, col: Color32, dim: Color32) -> Color32 {
    if opt.is_some() { col } else { dim.gamma_multiply(0.45) }
}
fn hash(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15; x = x.wrapping_mul(0x2C1B_3C6D); x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}
fn label(g: &Painter, pos: Pos2, text: impl ToString, size: f32, color: Color32) {
    g.text(pos, Align2::CENTER_CENTER, text, FontId::new(size.clamp(8.0, 72.0), heading()), color);
}
fn box_stroke(g: &Painter, r: Rect, c: Color32) {
    g.rect_stroke(r, 8.0, Stroke::new(1.0, c.gamma_multiply(0.4)), StrokeKind::Inside);
}
fn bar(g: &Painter, r: Rect, fraction: Option<f32>, color: Color32, dim: Color32) {
    g.rect_filled(r, 3.0, dim.gamma_multiply(0.12));
    if let Some(v) = fraction {
        let fill = Rect::from_min_size(r.min, vec2(r.width() * v.clamp(0.0, 1.0), r.height()));
        if fill.width() > 0.0 { g.rect_filled(fill, 3.0, color.gamma_multiply(0.75)); }
    } else { box_stroke(g, r, dim); }
}
fn metric(g: &Painter, r: Rect, name: &str, text: &str, amount: Option<f32>, col: Color32, dim: Color32) {
    box_stroke(g, r, col);
    label(g, pos2(r.center().x, r.top() + r.height() * 0.22), t(name), (r.height()*0.16).min(18.0), dim);
    label(g, r.center(), text, (r.height()*0.24).min(36.0), tone(amount, col, dim));
    bar(g, Rect::from_center_size(pos2(r.center().x, r.bottom()-r.height()*0.16), vec2(r.width()*0.76, 5.0)), amount, col, dim);
}
fn cell(r: Rect, i: usize, columns: usize, rows: usize) -> Rect {
    let w = r.width() / columns as f32; let h = r.height() / rows as f32;
    Rect::from_min_size(r.min + vec2((i % columns) as f32 * w, (i / columns) as f32 * h), vec2(w,h)).shrink(5.0_f32.min(w.min(h)*0.18))
}
fn arc(g: &Painter, center: Pos2, radius: f32, start: f32, span: f32, color: Color32, width: f32) {
    if radius <= 0.0 || span.abs() < 0.001 { return; }
    let pts = (0..=32).map(|i| center + Vec2::angled(start+span*i as f32/32.0)*radius).collect();
    g.add(Shape::line(pts, Stroke::new(width, color)));
}

impl Saver {
    /// Compatibility entry point; the parent can call show_design with settings.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, s: &Snapshot, set: &Settings) {
        self.show_design(ui, p, s, set, SaverDesign::default(), false);
    }
    pub fn show_design(&mut self, ui: &mut Ui, p: &Palette, s: &Snapshot, set: &Settings, design: SaverDesign, reduced_motion: bool) {
        let cpu = fraction(s.cpu.usage); let mem = fraction(s.mem.pct()); let gpu = fraction(s.gpu_busy());
        let thermal = reading(s.hotspot());
        if self.last_generation != Some(s.generation) {
            self.last_generation = Some(s.generation);
            if self.cpu_history.len() == 64 { self.cpu_history.pop_front(); }
            self.cpu_history.push_back(cpu);
        }
        let dt = if reduced_motion { 0.0 } else { ui.input(|i| i.stable_dt).clamp(0.0,0.1) };
        // Decorative phase independent of missing samples; CPU speed only when known.
        self.phase = (self.phase + dt * (0.12 + cpu.unwrap_or(0.0)*0.45)).rem_euclid(10000.0);
        let ph = self.phase;
        let r = ui.max_rect();
        let g = ui.painter();
        let bg = Color32::from_rgb(5, 10, 17);
        let dim = Color32::from_rgb(144, 169, 180);
        let cyan = Color32::from_rgb(63, 224, 202);
        let gold = Color32::from_rgb(232, 191, 108);
        let violet = Color32::from_rgb(169, 144, 245);
        let blue = Color32::from_rgb(94, 164, 244);
        g.rect_filled(r, 0.0, if design == SaverDesign::ObsidianMinimal { Color32::BLACK } else { bg });
        if r.width() < 120.0 || r.height() < 100.0 { return; }
        let scale = r.width().min(r.height());
        let center = r.center() + if reduced_motion { Vec2::ZERO } else { vec2((ph*0.45).sin()*scale*0.024,(ph*0.37).cos()*scale*0.024) };
        let body = Rect::from_center_size(center, vec2(r.width()*0.76,r.height()*0.65));
        let rad = body.width().min(body.height())*0.44;
        let text_size = (scale*0.033).clamp(12.0,36.0);
        let dark = dim.gamma_multiply(0.18);
        let heat_col = match temperature(thermal) { Some(v) => mix(blue, p.bad, v), None => dim.gamma_multiply(0.35) };
        match design {
            SaverDesign::PulseSignature => {
                label(g, pos2(center.x, body.top()+body.height()*0.12), "NabzScope", text_size*1.3, cyan);
                let trace = Rect::from_center_size(center, vec2(body.width()*0.9, body.height()*0.42));
                for i in 0..5 { let y=trace.top()+trace.height()*i as f32/4.0;g.line_segment([pos2(trace.left(),y),pos2(trace.right(),y)],Stroke::new(1.0,dark)); }
                let mut prev = None;
                for (i, v) in self.cpu_history.iter().enumerate() {
                    let q = v.map(|a| pos2(trace.left()+trace.width()*i as f32/63.0, trace.bottom()-trace.height()*a));
                    if let (Some(a),Some(b))=(prev,q) { g.line_segment([a,b],Stroke::new(3.0,cyan)); }
                    prev=q;
                }
                label(g,pos2(center.x,body.bottom()-body.height()*0.12),format!("CPU  {}",value(cpu)),text_size,gold);
            }
            SaverDesign::StarTunnel => {
                let far = body.size().length()*0.54;
                for i in 0..80 { let z=(hash(i,1)+ph*0.4).fract();let a=hash(i,2)*TAU+ph*0.08;let v=Vec2::angled(a);let d=z*z*far;g.line_segment([center+v*(d-12.0*z).max(0.0),center+v*d],Stroke::new(1.0,heat_col.gamma_multiply(z.max(0.15)))); }
                let cores = &s.cpu.cores[..s.cpu.cores.len().min(32)];
                for k in 0..7 {
                    let radius=((k as f32+ph.fract())/7.0).powi(2)*rad+4.0;
                    g.circle_stroke(center,radius,Stroke::new(1.0,dark));
                    for (i,c) in cores.iter().enumerate() {
                        let v=fraction(Some(c.usage)); let n=cores.len().max(1) as f32;
                        arc(g,center,radius,ph*0.15+i as f32*TAU/n,TAU/n*0.78,tone(v,heat_col,dim),1.0+v.unwrap_or(0.0)*4.0);
                    }
                }
            }
            SaverDesign::OrbitalCores => {
                g.circle_filled(center,rad*0.13,tone(cpu,cyan,dim).gamma_multiply(0.65));
                let cores = &s.cpu.cores[..s.cpu.cores.len().min(24)];
                if cores.is_empty() { label(g,center,t("Unknown"),text_size,dim); }
                for (i,c) in cores.iter().enumerate() {
                    let d=rad*(0.28+0.70*(i+1) as f32/cores.len() as f32);
                    let v=fraction(Some(c.usage)); let ang=hash(i as u32,3)*TAU+ph*(0.11+v.unwrap_or(0.0)*0.15);
                    g.circle_stroke(center,d,Stroke::new(1.0,dark));
                    let q=center+Vec2::angled(ang)*d;
                    g.circle_filled(q,3.0+v.unwrap_or(0.0)*9.0,tone(v,cyan,dim));
                    if cores.len()<=12 { label(g,q+vec2(0.0,-15.0),format!("{}: {}",i+1,value(v)),text_size*0.43,dim); }
                }
            }
            SaverDesign::Aurora => {
                let v=temperature(thermal);
                for k in 0..5 {
                    let mut pts=Vec::with_capacity(49);
                    for i in 0..=48 {
                        let x=i as f32/48.0;
                        let amp=body.height()*(0.047+v.unwrap_or(0.0)*0.12);
                        let y=center.y+(k as f32-2.0)*body.height()*0.085+(x*TAU*1.3+ph*0.7+k as f32*0.8).sin()*amp;
                        pts.push(pos2(body.left()+body.width()*x,y));
                    }
                    g.add(Shape::line(pts,Stroke::new(5.0+k as f32*2.0,mix(heat_col,cyan,k as f32/6.0).gamma_multiply(if v.is_some(){0.2+0.1*k as f32}else{0.12}))));
                }
                label(g,pos2(center.x,body.bottom()),fmt::opt(thermal,|n|fmt::temp(n,set.fahrenheit)),text_size,heat_col);
            }
            SaverDesign::Chronos => {
                let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d|fmt::datetime(d.as_secs_f64()));
                let (date,time)=now.as_deref().and_then(|s|s.split_once(' ')).unwrap_or(("—","—"));
                g.circle_stroke(center,rad,Stroke::new(1.0,dark));
                for i in 0..60 { let v=Vec2::angled(i as f32*TAU/60.0);g.line_segment([center+v*rad*if i%5==0{0.90}else{0.97},center+v*rad],Stroke::new(if i%5==0{2.0}else{1.0},if i%5==0{gold}else{dark})); }
                label(g,center+vec2(0.0,-text_size*0.5),time,text_size*2.0,cyan);
                label(g,center+vec2(0.0,text_size*1.4),date,text_size*0.72,dim);
            }
            SaverDesign::ThermalMap => {
                let samples:Vec<_>=s.temps.iter().take(12).collect();
                if samples.is_empty(){label(g,center,t("Unknown"),text_size,dim);}
                let cols=samples.len().max(1).min(3);let rows=samples.len().max(1).div_ceil(cols);
                for (i,x) in samples.iter().enumerate() {
                    let temp=reading(Some(x.celsius)); let a=temperature(temp); let q=cell(body,i,cols,rows);
                    g.rect_filled(q,8.0,mix(bg,match a{Some(v)=>mix(blue,p.bad,v),None=>dim},0.28));
                    metric(g,q,&x.label,&fmt::opt(temp,|n|fmt::temp(n,set.fahrenheit)),a,heat_col,dim);
                }
            }
            SaverDesign::DataStreams => {
                let (a,b) = (rate(s.net_rx()),rate(s.net_tx()));
                let names=["Down","Up"];
                for (i,v) in [a,b].into_iter().enumerate(){
                    let q=cell(body,i,1,2);let col=if i==0{cyan}else{gold}; let f=rate_scale(v);
                    let y=q.center().y;
                    for j in 0..16 {let x=((j as f32/16.0+ph*0.2*if i==0{1.0}else{-1.0}).rem_euclid(1.0))*q.width()+q.left();
                        if let Some(v)=f {g.line_segment([pos2(x,y-8.0),pos2(x+if i==0{7.0}else{-7.0},y),],Stroke::new(2.0,col.gamma_multiply(0.22+v*0.55)));}
                    }
                    label(g,pos2(q.center().x,q.top()+q.height()*0.22),t(names[i]),text_size*0.60,dim);
                    label(g,pos2(q.center().x,q.bottom()-q.height()*0.20),fmt::opt(v,|n|fmt::rate(n,set.bits)),text_size,col);
                    bar(g,Rect::from_center_size(pos2(q.center().x,q.bottom()-5.0),vec2(q.width()*0.7,4.0)),f,col,dim);
                }
            }
            SaverDesign::DiskFlow => {
                let readings = [rate(s.disk_read()), rate(s.disk_write())];
                let busy = fraction(s.disk_busy());
                for (i, v) in readings.into_iter().enumerate() {
                    let q = cell(body,i,2,1); let col=if i==0 {cyan} else {gold};
                    let cr=q.center();let radius=q.width().min(q.height())*0.32;let amount=rate_scale(v);
                    for k in 1..=4 {g.circle_stroke(cr,radius*k as f32/4.0,Stroke::new(1.0,dark));}
                    if let Some(a)=amount {arc(g,cr,radius,-TAU*0.25,TAU*a,col,5.0);let ang=ph*0.7+if i==0{0.0}else{TAU*0.5};if a>0.0{g.circle_filled(cr+Vec2::angled(ang)*radius,4.0,col);}}
                    label(g,cr,t(if i==0{"Read"}else{"Write"}),text_size*0.7,dim);
                    label(g,pos2(cr.x,q.bottom()-text_size),fmt::opt(v,|n|fmt::rate(n,false)),text_size*0.66,tone(v,col,dim));
                }
                label(g,pos2(center.x,body.top()),format!("{} {}",t("Disk"),value(busy)),text_size*0.65,dim);
            }
            SaverDesign::MemoryBlocks => {
                let swap=ratio(s.mem.swap_used,s.mem.swap_total);
                for (i,(name,v,col)) in [("Memory",mem,cyan),("Swap",swap,violet)].into_iter().enumerate(){
                    let q=cell(body,i,1,2);
                    label(g,pos2(q.center().x,q.top()+q.height()*0.13),format!("{}  {}",t(name),value(v)),text_size*0.7,col);
                    let grid=Rect::from_center_size(q.center()+vec2(0.0,q.height()*0.1),vec2(q.width()*0.92,q.height()*0.55));
                    for j in 0..40 {let a=cell(grid,j,10,4);let active=v.is_some_and(|n|n>(j as f32/40.0));g.rect_filled(a,2.0,if active{col.gamma_multiply(0.65)}else{dark});if v.is_none(){box_stroke(g,a,dim);}}
                }
            }
            SaverDesign::GpuSpectrum => {
                let gt=s.gpus.iter().filter_map(|x|reading(x.temp)).reduce(f32::max);
                let gx=temperature(gt);
                for i in 0..28 {
                    let x=body.left()+body.width()*(i as f32+0.5)/28.0;
                    let v=if i<14{gpu}else{gx};let col=if i<14{violet}else{heat_col};
                    let height=body.height()*0.54*v.unwrap_or(0.0)*(0.55+0.45*((i as f32*0.31+ph).sin().abs()));
                    if v.is_some(){g.line_segment([pos2(x,center.y+8.0),pos2(x,center.y+8.0-height)],Stroke::new((body.width()/40.0).clamp(1.0,10.0),tone(v,col,dim)));}
                    else {g.circle_filled(pos2(x,center.y+8.0),1.5,dark);}
                }
                label(g,pos2(center.x-body.width()*0.24,body.bottom()),format!("GPU {}",value(gpu)),text_size*0.8,violet);
                label(g,pos2(center.x+body.width()*0.24,body.bottom()),fmt::opt(gt,|n|fmt::temp(n,set.fahrenheit)),text_size*0.8,heat_col);
            }
            SaverDesign::ObsidianMinimal => {
                let ink=Color32::from_rgb(93,109,116);
                label(g,center+vec2(0.0,-text_size*0.5),"NabzScope",text_size*0.92,ink);
                label(g,center+vec2(0.0,text_size*0.8),format!("CPU {}    MEM {}",value(cpu),value(mem)),text_size*0.55,ink);
            }
            SaverDesign::MatrixGrid => {
                let grid=body.shrink(10.0);
                for i in 0..96 {let x=cell(grid,i,12,8);let lit=cpu.is_some_and(|v|v>i as f32/96.0);let col=if lit{cyan.gamma_multiply(0.35+0.30*hash(i as u32,1))}else{dark};g.rect_filled(x,2.0,col);}
                label(g,center,format!("CPU {}",value(cpu)),text_size,Color32::WHITE);
            }
            SaverDesign::LiveDashboard => {
                let pairs=[("CPU",value(cpu),cpu,cyan),("Memory",value(mem),mem,blue),("GPU",value(gpu),gpu,violet),
                    ("Temperature",fmt::opt(thermal,|n|fmt::temp(n,set.fahrenheit)),temperature(thermal),heat_col),
                    ("Network",fmt::opt(rate(s.net_bps()),|n|fmt::rate(n,set.bits)),rate_scale(s.net_bps()),gold),
                    ("Disk",fmt::opt(rate(s.disk_bps()),|n|fmt::rate(n,false)),rate_scale(s.disk_bps()),cyan)];
                for(i,(name,txt,v,c))in pairs.iter().enumerate(){metric(g,cell(body,i,3,2),name,txt,*v,*c,dim);}
            }
            SaverDesign::Constellation => {
                let entries=[("CPU",cpu,cyan),("Memory",mem,blue),("GPU",gpu,violet),("Temperature",temperature(thermal),heat_col),("Network",rate_scale(s.net_bps()),gold),("Disk",rate_scale(s.disk_bps()),cyan)];
                for (i,(name,v,col)) in entries.iter().enumerate(){
                    let a=i as f32*TAU/entries.len() as f32+ph*0.13;let q=center+Vec2::angled(a)*rad*0.78;
                    if v.is_some(){g.line_segment([center,q],Stroke::new(1.0,col.gamma_multiply(0.35)));}
                    g.circle_stroke(q,9.0+v.unwrap_or(0.0)*12.0,Stroke::new(2.0,tone(*v,*col,dim)));
                    if v.is_some(){g.circle_filled(q,3.0+v.unwrap_or(0.0)*5.0,*col);}
                    let txt=if i<3{value(*v)}else if i==3{fmt::opt(thermal,|n|fmt::temp(n,set.fahrenheit))}else if i==4{fmt::opt(rate(s.net_bps()),|n|fmt::rate(n,set.bits))}else{fmt::opt(rate(s.disk_bps()),|n|fmt::rate(n,false))};
                    label(g,q+vec2(0.0,text_size*0.96),format!("{} {}",t(name),txt),text_size*0.46,dim);
                }
                g.circle_filled(center,6.0,gold);
            }
        }
        if design!=SaverDesign::ObsidianMinimal {
            label(g,pos2(center.x,r.top()+r.height()*0.06),t(design.name()),text_size*0.58,dim);
            let foot=format!("CPU {}   MEM {}   GPU {}   {}",value(cpu),value(mem),value(gpu),fmt::opt(thermal,|n|fmt::temp(n,set.fahrenheit)));
            if r.width()>=360.0 { label(g,pos2(center.x,r.bottom()-r.height()*0.05),foot,text_size*0.58,dim); }
        }
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_designs_unique_and_roundtrip() {
        let names:std::collections::HashSet<_>=SaverDesign::ALL.iter().map(|d|d.name()).collect();
        assert_eq!(names.len(),14);
        for d in SaverDesign::ALL { let text=serde_json::to_string(&d).unwrap();assert_eq!(serde_json::from_str::<SaverDesign>(&text).unwrap(),d); }
    }
    #[test]
    fn unknown_is_not_zero() {
        assert_eq!(fraction(None),None);assert_eq!(fraction(Some(f32::NAN)),None);assert_eq!(fraction(Some(101.0)),None);
        assert_eq!(fraction(Some(0.0)),Some(0.0));assert_eq!(ratio(0,0),None);assert_eq!(ratio(0,8),Some(0.0));assert_eq!(rate_scale(None),None);
        assert_eq!(rate(Some(-1.0)),None);assert_eq!(value(None),"—");
    }
    #[test]
    fn bounded_snapshot_values() {
        assert_eq!(rate_scale(Some(0.0)),Some(0.0));assert!(rate_scale(Some(f32::MAX)).unwrap()<=1.0);
        assert_eq!(temperature(None),None);assert!(temperature(Some(200.0)).unwrap()<=1.0);
    }
}
