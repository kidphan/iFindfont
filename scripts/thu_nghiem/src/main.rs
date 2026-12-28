// Thu nghiem: nhan dien font bang so hinh dang tung chu + so ca dong chu.
use ab_glyph_rasterizer::{Point, Rasterizer, point};
use rayon::prelude::*;
use rustybuzz::{Face, UnicodeBuffer, ttf_parser};
use std::{collections::HashMap, fs, path::PathBuf, time::Instant};
use unicode_normalization::UnicodeNormalization;

const G: usize = 16;
const CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789đĐơƠưƯ";

struct Bitmap { w: usize, h: usize, px: Vec<f32> }
#[derive(Clone, Copy)]
struct Desc { grid: [u8; G * G], aspect: f32, top: f32, bottom: f32 }
struct FontRec { path: PathBuf, index: u32, name: String, glyphs: HashMap<char, Desc> }
#[derive(Clone)]
struct Comp { x0: usize, y0: usize, x1: usize, y1: usize, area: f32, id: u32 }

struct Pen<'a> { r: &'a mut Rasterizer, s: f32, ox: f32, oy: f32, start: Point, last: Point }
impl Pen<'_> { fn p(&self, x: f32, y: f32) -> Point { point(self.ox + x * self.s, self.oy - y * self.s) } }
impl ttf_parser::OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) { self.start = self.p(x, y); self.last = self.start; }
    fn line_to(&mut self, x: f32, y: f32) { let p = self.p(x, y); self.r.draw_line(self.last, p); self.last = p; }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { let (c, p) = (self.p(a, b), self.p(x, y)); self.r.draw_quad(self.last, c, p); self.last = p; }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { let (c1, c2, p) = (self.p(a, b), self.p(c, d), self.p(x, y)); self.r.draw_cubic(self.last, c1, c2, p); self.last = p; }
    fn close(&mut self) { if self.last != self.start { self.r.draw_line(self.last, self.start); } self.last = self.start; }
}

fn components(b: &Bitmap, thr: f32) -> (Vec<Comp>, Vec<u32>) {
    let mut lab = vec![0u32; b.w * b.h];
    let mut out = vec![];
    let mut stack = vec![];
    for i in 0..b.px.len() {
        if b.px[i] < thr || lab[i] != 0 { continue; }
        let id = out.len() as u32 + 1;
        let mut c = Comp { x0: b.w, y0: b.h, x1: 0, y1: 0, area: 0.0, id };
        lab[i] = id; stack.push(i);
        while let Some(j) = stack.pop() {
            let (x, y) = (j % b.w, j / b.w);
            c.x0 = c.x0.min(x); c.x1 = c.x1.max(x + 1); c.y0 = c.y0.min(y); c.y1 = c.y1.max(y + 1); c.area += 1.0;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || ny < 0 || nx >= b.w as i32 || ny >= b.h as i32 { continue; }
                let k = ny as usize * b.w + nx as usize;
                if b.px[k] >= thr && lab[k] == 0 { lab[k] = id; stack.push(k); }
            }
        }
        out.push(c);
    }
    (out, lab)
}

/// Bien cua thanh phan, noi suy theo do dam cua hang/cot ria de co do chinh xac duoi pixel.
fn sub_box(b: &Bitmap, lab: &[u32], c: &Comp) -> (f32, f32, f32, f32) {
    let val = |x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= b.w as i32 || y >= b.h as i32 { return 0.0; }
        let k = y as usize * b.w + x as usize;
        if lab[k] == c.id || lab[k] == 0 { b.px[k] } else { 0.0 }
    };
    let row = |y: i32| (c.x0 as i32..c.x1 as i32).map(|x| val(x, y)).fold(0.0, f32::max);
    let col = |x: i32| (c.y0 as i32..c.y1 as i32).map(|y| val(x, y)).fold(0.0, f32::max);
    (c.x0 as f32 - col(c.x0 as i32 - 1).min(1.0), c.y0 as f32 - row(c.y0 as i32 - 1).min(1.0),
     c.x1 as f32 + col(c.x1 as i32).min(1.0), c.y1 as f32 + row(c.y1 as i32).min(1.0))
}

fn sample(b: &Bitmap, keep: impl Fn(usize) -> bool, bx: (f32, f32, f32, f32), gw: usize, gh: usize) -> Vec<f32> {
    // Lay trung binh dien tich
    let (x0, y0, x1, y1) = bx;
    let (cw, ch) = ((x1 - x0) / gw as f32, (y1 - y0) / gh as f32);
    let mut out = vec![0.0; gw * gh];
    for gy in 0..gh { for gx in 0..gw {
        let (ax, ay) = (x0 + gx as f32 * cw, y0 + gy as f32 * ch);
        let (bx, by) = (ax + cw, ay + ch);
        let mut s = 0.0;
        for y in ay.floor().max(0.0) as usize..(by.ceil().max(0.0) as usize).min(b.h) {
            let wy = (by.min(y as f32 + 1.0) - ay.max(y as f32)).max(0.0);
            for x in ax.floor().max(0.0) as usize..(bx.ceil().max(0.0) as usize).min(b.w) {
                let k = y * b.w + x;
                if keep(k) { s += b.px[k] * wy * (bx.min(x as f32 + 1.0) - ax.max(x as f32)).max(0.0); }
            }
        }
        out[gy * gw + gx] = s / (cw * ch);
    }}
    out
}

fn describe(b: &Bitmap, lab: &[u32], c: &Comp) -> Desc {
    let bx = sub_box(b, lab, c);
    let v = sample(b, |k| lab[k] == c.id || lab[k] == 0, bx, G, G);
    let mut grid = [0u8; G * G];
    for (g, v) in grid.iter_mut().zip(&v) { *g = (v * 255.0).clamp(0.0, 255.0) as u8; }
    Desc { grid, aspect: ((bx.2 - bx.0) / (bx.3 - bx.1)).ln(), top: bx.1, bottom: bx.3 }
}

fn glyph_desc(face: &Face, ch: char) -> Option<Desc> {
    let gid = face.glyph_index(ch)?;
    let bb = face.glyph_bounding_box(gid)?;
    let (w, h) = ((bb.x_max - bb.x_min) as f32, (bb.y_max - bb.y_min) as f32);
    if w <= 0.0 || h <= 0.0 { return None; }
    let s = 48.0 / h.max(w);
    let (pw, ph) = ((w * s).ceil() as usize + 4, (h * s).ceil() as usize + 4);
    let mut r = Rasterizer::new(pw, ph);
    let (ox, oy) = (2.0 - bb.x_min as f32 * s, 2.0 + bb.y_max as f32 * s);
    let z = point(0.0, 0.0);
    face.outline_glyph(gid, &mut Pen { r: &mut r, s, ox, oy, start: z, last: z })?;
    let mut px = vec![0.0; pw * ph];
    r.for_each_pixel(|i, a| px[i] = a.min(1.0));
    let b = Bitmap { w: pw, h: ph, px };
    let (cs, lab) = components(&b, 0.5);
    let c = cs.iter().max_by(|a, b| a.area.total_cmp(&b.area))?;
    let mut d = describe(&b, &lab, c);
    let upm = face.units_per_em() as f32;
    d.top = (oy - d.top) / s / upm; d.bottom = (oy - d.bottom) / s / upm; // truc y huong len
    Some(d)
}

fn face_name(f: &Face) -> String {
    let get = |id| f.names().into_iter().filter(|n| n.name_id == id && n.is_unicode()).find_map(|n| n.to_string());
    get(4).or_else(|| get(1)).unwrap_or_default()
}

fn build(paths: &[PathBuf]) -> Vec<FontRec> {
    paths.par_iter().flat_map_iter(|p| {
        let mut v = vec![];
        let Ok(f) = fs::File::open(p) else { return v };
        let Ok(m) = (unsafe { memmap2::Mmap::map(&f) }) else { return v };
        for i in 0..ttf_parser::fonts_in_collection(&m).unwrap_or(1) {
            let Some(face) = Face::from_slice(&m, i) else { continue };
            let glyphs: HashMap<_, _> = CHARS.chars().filter_map(|c| Some((c, glyph_desc(&face, c)?))).collect();
            if glyphs.len() < 30 { continue; }
            v.push(FontRec { path: p.clone(), index: i, name: face_name(&face), glyphs });
        }
        v
    }).collect()
}

fn load_query(p: &str) -> Bitmap {
    let im = image::open(p).unwrap().to_luma8();
    let (w, h) = (im.width() as usize, im.height() as usize);
    let raw = im.into_raw();
    // Otsu tren do sang, sau do keo gian giua muc nen va muc chu
    let mut hist = [0f64; 256];
    for &v in &raw { hist[v as usize] += 1.0; }
    let total: f64 = hist.iter().sum();
    let sum: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    let (mut wb, mut sb, mut best, mut t) = (0.0, 0.0, -1.0, 128);
    for i in 0..256 {
        wb += hist[i]; sb += i as f64 * hist[i];
        if wb == 0.0 || wb == total { continue; }
        let d = sb / wb - (sum - sb) / (total - wb);
        let v = wb * (total - wb) * d * d;
        if v > best { best = v; t = i; }
    }
    let med = |lo: usize, hi: usize| { let n: f64 = hist[lo..hi].iter().sum(); let mut a = 0.0; for i in lo..hi { a += hist[i]; if a >= n / 2.0 { return i as f32; } } lo as f32 };
    let (dark, light) = (med(0, t + 1), med(t + 1, 256));
    let border: f32 = { let e: Vec<f32> = (0..w).flat_map(|x| [raw[x], raw[(h - 1) * w + x]]).map(|v| v as f32).collect(); e.iter().sum::<f32>() / e.len() as f32 };
    let (bg, fg) = if (border - light).abs() < (border - dark).abs() { (light, dark) } else { (dark, light) };
    Bitmap { w, h, px: raw.iter().map(|&v| ((v as f32 - bg) / (fg - bg)).clamp(0.0, 1.0)).collect() }
}

/// Bo dau thanh, giu nguyen d gach, o/u co rau.
fn base_char(c: char) -> char {
    if "đĐơƠưƯ".contains(c) { return c; }
    let d: Vec<char> = c.nfd().collect();
    match (d.first(), d.contains(&'\u{31b}')) { (Some('o'), true) => 'ơ', (Some('O'), true) => 'Ơ', (Some('u'), true) => 'ư', (Some('U'), true) => 'Ư', (Some(&b), _) => b, _ => c }
}

/// Tach chu: thanh phan lon la than chu, thanh phan nho nam tren/duoi than khac la dau.
fn split(b: &Bitmap, n: usize) -> Option<Vec<Desc>> {
    let (cs, lab) = components(b, 0.5);
    let maxa = cs.iter().map(|c| c.area).fold(0.0, f32::max);
    let mut cs: Vec<Comp> = cs.into_iter().filter(|c| c.area > maxa * 0.01 && c.area >= 3.0).collect();
    let is_mark = |c: &Comp, all: &[Comp]| all.iter().any(|o| {
        let mid = (c.x0 + c.x1) as f32 / 2.0;
        o.id != c.id && o.area > c.area * 1.15 && mid > o.x0 as f32 - 2.0 && mid < o.x1 as f32 + 2.0 && (c.y1 <= o.y0 + (o.y1 - o.y0) / 4 || c.y0 + (o.y1 - o.y0) / 6 >= o.y1)
    });
    let all = cs.clone();
    cs.retain(|c| !is_mark(c, &all));
    if cs.len() != n { return None; }
    cs.sort_by_key(|c| c.x0 + c.x1);
    Some(cs.iter().map(|c| describe(b, &lab, c)).collect())
}

fn glyph_score(q: &[Desc], chars: &[char], f: &FontRec) -> f32 {
    let (mut s, mut n) = (0.0, 0.0);
    let mut pts = vec![];
    for (d, c) in q.iter().zip(chars) {
        let Some(g) = f.glyphs.get(c) else { continue };
        let sad: u32 = d.grid.iter().zip(&g.grid).map(|(a, b)| a.abs_diff(*b) as u32).sum();
        s += sad as f32 / (G * G) as f32 / 255.0 + 0.35 * (d.aspect - g.aspect).abs().min(1.0);
        n += 1.0;
        pts.push((g.top, -d.top)); pts.push((g.bottom, -d.bottom));
    }
    if n < chars.len() as f32 * 0.7 { return 9.0; }
    // Hoi quy ty le + duong chan: phan du cho biet x-height, do cao chu hoa co khop khong
    let m = pts.len() as f32;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f32>() / m, pts.iter().map(|p| p.1).sum::<f32>() / m);
    let (sxy, sxx) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + (p.0 - mx) * (p.1 - my), a.1 + (p.0 - mx).powi(2)));
    let k = (sxy / sxx).max(1e-3);
    let res = pts.iter().map(|p| (p.1 - my - k * (p.0 - mx)).abs() / k).sum::<f32>() / m;
    s / n + 2.0 * res + (1.0 - n / chars.len() as f32) * 0.2
}

/// So ca dong chu, dung khi chu dinh nhau (font viet tay).
fn line_bitmap(face: &Face, text: &str) -> Option<Bitmap> {
    let mut buf = UnicodeBuffer::new(); buf.push_str(text);
    let g = rustybuzz::shape(face, &[], buf);
    let (mut x, mut bb) = (0f32, (f32::MAX, f32::MAX, f32::MIN, f32::MIN));
    let mut run = vec![];
    for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
        if i.glyph_id == 0 { return None; }
        let id = ttf_parser::GlyphId(i.glyph_id as u16);
        let (ox, oy) = (x + p.x_offset as f32, p.y_offset as f32);
        if let Some(r) = face.glyph_bounding_box(id) {
            bb = (bb.0.min(ox + r.x_min as f32), bb.1.min(oy + r.y_min as f32), bb.2.max(ox + r.x_max as f32), bb.3.max(oy + r.y_max as f32));
            run.push((id, ox, oy));
        }
        x += p.x_advance as f32;
    }
    if run.is_empty() { return None; }
    let s = 40.0 / (bb.3 - bb.1);
    let (w, h) = (((bb.2 - bb.0) * s).ceil() as usize, 40);
    if w == 0 || w > 4000 { return None; }
    let mut r = Rasterizer::new(w + 1, h + 1);
    let z = point(0.0, 0.0);
    for (id, ox, oy) in run { face.outline_glyph(id, &mut Pen { r: &mut r, s, ox: (ox - bb.0) * s, oy: (bb.3 - oy) * s, start: z, last: z }); }
    let mut px = vec![0.0; (w + 1) * (h + 1)];
    r.for_each_pixel(|i, a| px[i] = a.min(1.0));
    Some(Bitmap { w: w + 1, h: h + 1, px })
}

fn line_score(q: &(Vec<f32>, usize, f32), face: &Face, text: &str) -> f32 {
    let Some(b) = line_bitmap(face, text) else { return 9.0 };
    let v = sample(&b, |_| true, (0.0, 0.0, b.w as f32 - 1.0, b.h as f32 - 1.0), q.1, 24);
    let asp = ((b.w - 1) as f32 / (b.h - 1) as f32).ln();
    let (d, t) = v.iter().zip(&q.0).fold((0.0, 0.0), |a, (x, y)| (a.0 + (x - y).abs(), a.1 + x.max(*y)));
    d / t + 1.5 * (asp - q.2).abs()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut paths = vec![];
    for d in a[2].split(';') { for e in fs::read_dir(d).unwrap().flatten() {
        let p = e.path();
        if matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_lowercase()).as_deref(), Some("ttf" | "otf" | "ttc")) { paths.push(p); }
    }}
    let t = Instant::now();
    let fonts = build(&paths);
    println!("LAP CHI MUC: {} file -> {} font trong {:?}", paths.len(), fonts.len(), t.elapsed());
    let maps: HashMap<PathBuf, memmap2::Mmap> = paths.iter().filter_map(|p| Some((p.clone(), unsafe { memmap2::Mmap::map(&fs::File::open(p).ok()?) }.ok()?))).collect();
    // Danh sach: anh \t chu \t duong dan font dung \t index \t muc
    let list = fs::read_to_string(&a[1]).unwrap();
    let mut stat: HashMap<String, [f32; 8]> = HashMap::new();
    for l in list.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        let text: String = c[1].nfc().collect();
        let chars: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).map(base_char).collect();
        let b = load_query(c[0]);
        let e = stat.entry(c[4].into()).or_default();
        e[0] += 1.0;
        let t = Instant::now();
        let split = split(&b, chars.len());
        let mut rank: Vec<(f32, usize)> = if let Some(q) = &split {
            e[1] += 1.0;
            fonts.par_iter().enumerate().map(|(i, f)| (glyph_score(q, &chars, f), i)).collect()
        } else {
            let (cs, _) = components(&b, 0.5);
            let cs: Vec<_> = cs.into_iter().filter(|c| c.area >= 4.0).collect();
            let bx = cs.iter().fold((b.w, b.h, 0, 0), |a, c| (a.0.min(c.x0), a.1.min(c.y0), a.2.max(c.x1), a.3.max(c.y1)));
            let bx = (bx.0 as f32, bx.1 as f32, bx.2 as f32, bx.3 as f32);
            let asp = (bx.2 - bx.0) / (bx.3 - bx.1);
            let gw = ((24.0 * asp) as usize).clamp(8, 800);
            let q = (sample(&b, |_| true, bx, gw, 24), gw, asp.ln());
            fonts.par_iter().enumerate().map(|(i, f)| (Face::from_slice(&maps[&f.path], f.index).map_or(9.0, |fc| line_score(&q, &fc, &text)), i)).collect()
        };
        rank.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        let truth = fonts.iter().position(|f| f.path.to_string_lossy() == c[2] && f.index.to_string() == c[3]);
        // Font trung net hoan toan (ban sao, doi ten) tinh la dung
        let pos = rank.iter().position(|(_, i)| Some(*i) == truth || truth.is_some_and(|t| same(&fonts[t], &fonts[*i]))).unwrap_or(999);
        if pos == 0 { e[2] += 1.0; } if pos < 5 { e[3] += 1.0; } if pos < 20 { e[4] += 1.0; }
        e[5] += ms; e[6] = e[6].max(ms);
        if split.is_none() && pos < 5 { e[7] += 1.0; }
        if pos > 4 && a.len() > 3 { println!("  sai[{}] {} | {} | tach={} hang={} | dung={} | doan={}", c[4], c[0], text, split.is_some(), pos + 1, truth.map_or("?".into(), |t| fonts[t].name.clone()), fonts[rank[0].1].name); }
    }
    let mut k: Vec<_> = stat.into_iter().collect(); k.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, e) in k { println!("{n:8} n={} | tach duoc {:.0}% | top1 {:.1}% top5 {:.1}% top20 {:.1}% | khong tach: top5 {}/{} | TB {:.1} ms, max {:.1} ms", e[0], e[1] / e[0] * 100.0, e[2] / e[0] * 100.0, e[3] / e[0] * 100.0, e[4] / e[0] * 100.0, e[7], e[0] - e[1], e[5] / e[0], e[6]); }
}

fn same(a: &FontRec, b: &FontRec) -> bool {
    let mut n = 0;
    for (c, x) in &a.glyphs { let Some(y) = b.glyphs.get(c) else { continue }; n += 1;
        if (x.aspect - y.aspect).abs() > 0.01 || x.grid.iter().zip(&y.grid).any(|(p, q)| p.abs_diff(*q) > 12) { return false; } }
    n > 25
}
