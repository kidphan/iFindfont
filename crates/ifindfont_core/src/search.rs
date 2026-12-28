//! So khop hai vong. Vong 1 so tung chu voi chi muc, qua duoc ca nghin font trong vai mili giay.
//! Vong 2 ve lai nhom dau bang dung font, lam nhoe cho giong anh, roi so tung diem anh.

use crate::glyph::{self, Bitmap, Brush, CHARS, Desc, Part, Placed, Rect};
use crate::index::Index;
use crate::phrases::PHRASES;
use anyhow::{Context, Result, bail};
use memmap2::Mmap;
use rayon::prelude::*;
use rustybuzz::Face;
use rustybuzz::ttf_parser::GlyphId;
use std::fs::File;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

/// So font duoc ve lai o vong 2.
const FINALISTS: usize = 64;
/// Chu cao hon muc nay thi thu nho truoc khi so: du net ma nhanh.
const WORK_HEIGHT: f32 = 56.0;
const ROWS: usize = 24;
const SIGMAS: [f32; 7] = [0.0, 0.45, 0.7, 1.0, 1.4, 1.9, 2.5];
/// Diem tot nhat ma kem hon muc nay thi chua chac, dang thu them cach khac.
pub const DOUBT: f32 = 0.3;
const DUST: usize = 18;
const FINE_DUST: usize = 40;
const HOPELESS: f32 = 9.0;
/// Phat font thieu het dau ma chu trong anh co.
const NO_ACCENT: f32 = 0.12;
/// Ban tu doc ma font tot nhat con lech qua muc nay thi coi nhu khong doc duoc.
const NONSENSE: f32 = 0.55;
/// Cau doan theo mau phai khop toi muc nay moi tin.
const GUESSED: f32 = 0.55;
/// Do dai cua cau mau lech dong chu trong anh qua muc nay (logarit) thi khoi ve.
const STRETCH: f32 = 0.08;
/// Dau moi phai khop hon chu dang co it nhat chung nay moi doi.
const SURE: f32 = 0.02;
/// Font co chu Viet ma kem font giong nhat qua muc nay thi khong dung de doc dau: chu trong anh nhieu kha nang khong dau.
const CLOSE: f32 = 0.08;

struct Letter {
    /// Thu tu cua chu trong `Query::text`.
    at: usize,
    char: char,
    slot: usize,
    desc: Desc,
    /// Khung than chu trong anh da thu nho.
    area: Rect,
    part: Part,
    /// Dau thanh, dau mu, dau cham cua chu nay.
    marks: Vec<Part>,
}

impl Letter {
    /// Dang so ca dau: chi khi chu co dau va trong anh cung thay dau.
    fn with_marks(&self) -> bool {
        !self.marks.is_empty() && (self.char != CHARS[self.slot] || matches!(self.char, 'i' | 'j'))
    }
}

struct Letters {
    list: Vec<Letter>,
    labels: Vec<u32>,
}

/// Mot dong chu da tach khoi anh, san sang de tim.
pub struct Query {
    text: String,
    ink: Bitmap,
    letters: Option<Letters>,
    /// Khung cua ca dong, ke ca dau.
    all: Rect,
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// Thu tu nguon trong danh sach dua vao `search`.
    pub source: usize,
    pub face: usize,
    /// Cang nho cang giong.
    pub score: f32,
    pub percent: u8,
}

impl Query {
    /// `text` la dong chu trong anh, `ink` lay tu `Photo::ink`.
    pub fn new(ink: Bitmap, text: &str) -> Result<Self> {
        let text: String = text.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.chars().any(|c| glyph::slot(glyph::base_char(c)).is_some()) {
            bail!("Chưa có chữ để so");
        }
        let ink = shrink(ink);
        let (parts, _) = ink.parts(0.5);
        let all = line_box(&ink, &parts).context("Không thấy chữ nổi trên nền")?;
        let letters = split(&ink, &text);
        Ok(Self { text, ink, letters, all })
    }

    /// Tach duoc roi tung chu, khong phai so ca dong.
    pub fn is_split(&self) -> bool {
        self.letters.is_some()
    }
}

/// Thu nho anh muc de chu cao vua phai.
fn shrink(ink: Bitmap) -> Bitmap {
    let (parts, _) = ink.parts(0.5);
    let mut tall: Vec<usize> = parts.iter().filter(|p| p.area > 8).map(|p| p.y1 - p.y0).collect();
    tall.sort_unstable();
    let Some(height) = tall.get(tall.len() * 3 / 4) else { return ink };
    let ratio = WORK_HEIGHT / *height as f32;
    if ratio >= 0.95 {
        return ink;
    }
    let (w, h) = (((ink.w as f32 * ratio) as usize).max(1), ((ink.h as f32 * ratio) as usize).max(1));
    let area = Rect { x0: 0.0, y0: 0.0, x1: w as f32 / ratio, y1: h as f32 / ratio };
    Bitmap { w, h, px: ink.sample(area, w, h, |_| true) }
}

/// Bo bui va manh cua dong tren, dong duoi lo vao mep vung khoanh.
/// Manh nho hon 1/`dust` chieu cao chu la bui.
fn clean(ink: &Bitmap, parts: &[Part], dust: usize) -> Vec<Part> {
    let tallest = parts.iter().map(|p| p.y1 - p.y0).max().unwrap_or(0);
    let keep = |p: &&Part| {
        let on_edge = p.y0 == 0 || p.y1 == ink.h;
        p.area >= 2 && (p.x1 - p.x0).max(p.y1 - p.y0) * dust >= tallest && !(on_edge && (p.y1 - p.y0) * 2 < tallest)
    };
    parts.iter().filter(keep).copied().collect()
}

/// Khung cua ca dong. Dau cham cua font manh rat nho nen chi nhan khi nam sat dong chu.
fn line_box(ink: &Bitmap, parts: &[Part]) -> Option<Rect> {
    let bounds = |list: &[Part]| {
        Some(Rect {
            x0: list.iter().map(|p| p.x0).min()? as f32,
            y0: list.iter().map(|p| p.y0).min()? as f32,
            x1: list.iter().map(|p| p.x1).max()? as f32,
            y1: list.iter().map(|p| p.y1).max()? as f32,
        })
    };
    let main = bounds(&clean(ink, parts, DUST))?;
    let near = main.h() * 0.35;
    let mut all = clean(ink, parts, FINE_DUST);
    all.retain(|p| p.x0 as f32 >= main.x0 && p.x1 as f32 <= main.x1 && p.y0 as f32 >= main.y0 - near && p.y1 as f32 <= main.y1 + near);
    let marks = bounds(&all).unwrap_or(main);
    Some(Rect { y0: main.y0.min(marks.y0), y1: main.y1.max(marks.y1), ..main })
}

/// Dau thanh, dau mu, dau cham: manh nho nam tren hoac duoi mot than chu lon hon.
fn is_mark(part: &Part, all: &[Part]) -> bool {
    all.iter().any(|o| belongs(part, o))
}

fn belongs(mark: &Part, body: &Part) -> bool {
    let (middle, height) = ((mark.x0 + mark.x1) as f32 / 2.0, body.y1 - body.y0);
    body.id != mark.id
        && body.area as f32 > mark.area as f32 * 1.15
        && middle > body.x0 as f32 - 2.0
        && middle < body.x1 as f32 + 2.0
        && (mark.y1 <= body.y0 + height / 4 || mark.y0 + height / 6 >= body.y1)
}

/// Cat dong thanh tung chu. None khi so manh khong khop so chu, vi du chu viet tay dinh nhau.
fn split(ink: &Bitmap, text: &str) -> Option<Letters> {
    // Dau cau chiem mot manh nhung khong dem ra so.
    let mut expected: Vec<Option<(usize, char, usize)>> = Vec::new();
    for (at, c) in text.chars().enumerate().filter(|c| !c.1.is_whitespace()) {
        match glyph::slot(glyph::base_char(c)) {
            Some(slot) => expected.push(Some((at, c, slot))),
            None if ".,-–—_'’/\\()[]&+*~!?@#$|".contains(c) => expected.push(None),
            None => return None,
        }
    }
    for (threshold, dust) in [(0.5, DUST), (0.5, FINE_DUST), (0.6, DUST), (0.7, DUST), (0.4, DUST), (0.8, DUST)] {
        let (parts, labels) = ink.parts(threshold);
        let all = clean(ink, &parts, dust);
        let mut bodies: Vec<Part> = all.iter().filter(|p| !is_mark(p, &all)).copied().collect();
        if bodies.len() != expected.len() {
            continue;
        }
        bodies.sort_by_key(|p| p.x0 + p.x1);
        // Dau thuoc ve than chu gan no nhat theo chieu ngang.
        let mut marks: Vec<Vec<Part>> = vec![Vec::new(); bodies.len()];
        for mark in all.iter().filter(|p| is_mark(p, &all)) {
            let far = |at: &usize| (bodies[*at].x0 + bodies[*at].x1).abs_diff(mark.x0 + mark.x1);
            if let Some(owner) = (0..bodies.len()).filter(|at| belongs(mark, &bodies[*at])).min_by_key(far) {
                marks[owner].push(*mark);
            }
        }
        let list = bodies
            .into_iter()
            .zip(marks)
            .zip(&expected)
            .filter_map(|((part, marks), known)| {
                let (at, char, slot) = (*known)?;
                let (desc, area) = Desc::of(ink, &labels, &part);
                Some(Letter { at, char, slot, desc, area, part, marks })
            })
            .collect();
        return Some(Letters { list, labels });
    }
    None
}

/// Duong thang khop tung cap (don vi em, diem anh): y = base - k * em.
struct Fit {
    k: f32,
    base: f32,
    /// Do lech trung binh, tinh theo em. Lon la ti le chu thuong, chu hoa khong khop.
    error: f32,
}

fn fit(letters: &[Letter], descs: &[Desc; CHARS.len()]) -> Option<Fit> {
    fit_pairs(|| letters.iter().map(|l| (&descs[l.slot], l.area)))
}

fn fit_pairs<'a, I: Iterator<Item = (&'a Desc, Rect)>>(list: impl Fn() -> I) -> Option<Fit> {
    let pairs = || list().filter(|l| l.0.is_present()).flat_map(|(d, area)| [(d.top(), -area.y0), (d.bottom(), -area.y1)]);
    let count = pairs().count() as f32;
    if count == 0.0 {
        return None;
    }
    let (mx, my) = pairs().fold((0.0, 0.0), |a, p| (a.0 + p.0 / count, a.1 + p.1 / count));
    let (xy, xx) = pairs().fold((0.0, 0.0), |a, p| (a.0 + (p.0 - mx) * (p.1 - my), a.1 + (p.0 - mx).powi(2)));
    let k = xy / xx.max(1e-6);
    if k <= 0.5 {
        return None;
    }
    let error = pairs().map(|p| (p.1 - my - k * (p.0 - mx)).abs()).sum::<f32>() / k / count;
    Some(Fit { k, base: k * mx - my, error })
}

// ---- Tu doc chu ----

pub struct Reading {
    /// Chu khong dau; o va u co rau, d gach van giu.
    pub text: String,
    /// Cang nho cang chac.
    pub score: f32,
}

/// Doc chu bang chinh hinh chu cua cac font trong chi muc: font nao giai thich duoc ca dong tot nhat thi lay chu theo font do.
/// OCR cua Windows khong co tieng Viet nen hay sai chu co dau; cach nay chi can chu roi nhau.
pub fn read(ink: Bitmap, sources: &[Arc<Index>]) -> Option<Reading> {
    let ink = shrink(ink);
    let (parts, labels) = ink.parts(0.5);
    let all = clean(&ink, &parts, DUST);
    let mut bodies: Vec<Part> = all.iter().filter(|p| !is_mark(p, &all)).copied().collect();
    if !(2..=80).contains(&bodies.len()) {
        return None;
    }
    bodies.sort_by_key(|p| p.x0 + p.x1);
    let seen: Vec<(Desc, Rect)> = bodies.iter().map(|p| Desc::of(&ink, &labels, p)).collect();
    let (score, slots, k) = everything(sources)
        .par_iter()
        .filter_map(|&(s, f)| read_with(&seen, sources[s].descs(f)))
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    // Khoang trong giua hai tu rong hon han khoang cach thuong gap giua cac chu.
    let gaps: Vec<f32> = seen.windows(2).map(|w| w[1].1.x0 - w[0].1.x1).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f32::total_cmp);
    let space = sorted[sorted.len() / 2].max(0.0) + k * 0.12;
    let mut text = String::new();
    for (at, slot) in slots.iter().enumerate() {
        text.push(CHARS[*slot]);
        if gaps.get(at).is_some_and(|gap| *gap > space) {
            text.push(' ');
        }
    }
    Some(Reading { text, score })
}

/// Chu hop nhat cho tung manh neu dong nay viet bang font `descs`: (diem, chu, diem anh tren mot em).
fn read_with(seen: &[(Desc, Rect)], descs: &[Desc; CHARS.len()]) -> Option<(f32, Vec<usize>, f32)> {
    let shape = |desc: &Desc, font: &Desc| {
        let aspect = (desc.aspect() - font.aspect()).abs();
        if !font.is_present() || aspect > 0.5 { HOPELESS } else { font.distance(desc) + 0.35 * aspect }
    };
    let costs: Vec<[f32; CHARS.len()]> = seen.iter().map(|(desc, _)| std::array::from_fn(|slot| shape(desc, &descs[slot]))).collect();
    let best = |cost: &dyn Fn(usize) -> f32| (0..CHARS.len()).map(|slot| (cost(slot), slot)).min_by(|a, b| a.0.total_cmp(&b.0));
    let mut slots: Vec<usize> = costs.iter().map(|c| best(&|slot| c[slot]).map(|b| b.1)).collect::<Option<_>>()?;
    let (mut total, mut k) = (HOPELESS, 0.0);
    // Chu o, O, 0 cung hinh: phai dua vao co va vi tri tren dong. Lan dau doan, lan sau sua theo duong chan vua tim duoc.
    for _ in 0..3 {
        let line = fit_pairs(|| slots.iter().zip(seen).map(|(slot, (_, area))| (&descs[*slot], *area)))?;
        k = line.k;
        total = 0.0;
        for ((slot, cost), (_, area)) in slots.iter_mut().zip(&costs).zip(seen) {
            let (top, bottom) = ((line.base - area.y0) / k, (line.base - area.y1) / k);
            let place = |slot: usize| ((descs[slot].top() - top).abs() + (descs[slot].bottom() - bottom).abs()).min(1.0);
            let (score, found) = best(&|slot| cost[slot] + place(slot))?;
            *slot = found;
            total += score;
        }
    }
    Some((total / seen.len() as f32, slots, k))
}

/// Vong 1: chi dung chi muc.
fn quick_score(letters: &[Letter], descs: &[Desc; CHARS.len()]) -> f32 {
    let (mut sum, mut count) = (0.0, 0.0);
    for letter in letters {
        let desc = &descs[letter.slot];
        if desc.is_present() {
            sum += desc.distance(&letter.desc) + 0.35 * (desc.aspect() - letter.desc.aspect()).abs().min(1.0);
            count += 1.0;
        }
    }
    let total = letters.len() as f32;
    if count < total * 0.7 || count == 0.0 {
        return HOPELESS;
    }
    let Some(fit) = fit(letters, descs) else { return HOPELESS };
    sum / count + 2.0 * fit.error + (1.0 - count / total) * 0.2
}

/// Vong 2 khi tach duoc chu: ve tung chu dung co, dung cho, cung do nhoe.
fn close_score(query: &Query, letters: &Letters, descs: &[Desc; CHARS.len()], face: &Face, sigma: f32, brush: &mut Brush) -> f32 {
    let Some(fit) = fit(&letters.list, descs) else { return HOPELESS };
    let mut pairs = Vec::with_capacity(16 << 10);
    let mut missing = 0;
    for letter in &letters.list {
        let accented = letter.with_marks().then(|| drawable(face, letter.char)).flatten();
        missing += (letter.with_marks() && accented.is_none()) as usize;
        let Some(id) = accented.or_else(|| drawable(face, CHARS[letter.slot])) else { continue };
        if !lay_over(query, letters, letter, face, &fit, (id, accented.is_some()), sigma, brush, &mut pairs) {
            return HOPELESS;
        }
    }
    // Chu trong anh co dau ma font khong co: van co the dung nhung kem chac hon font cung than chu ma co dau.
    difference(&pairs) + NO_ACCENT * missing as f32 / letters.list.len() as f32
}

fn drawable(face: &Face, c: char) -> Option<GlyphId> {
    glyph::glyph_of(face, c).filter(|id| face.glyph_bounding_box(*id).is_some())
}

/// Ve mot chu cua font chong len chu do trong anh, ghi tung cap (muc trong anh, muc cua font).
/// `whole` la tinh ca dau, khong thi chi than chu.
#[allow(clippy::too_many_arguments)]
fn lay_over(
    query: &Query, letters: &Letters, letter: &Letter, face: &Face, fit: &Fit, (id, whole): (GlyphId, bool), sigma: f32, brush: &mut Brush,
    pairs: &mut Vec<(f32, f32)>,
) -> bool {
    let Some(bounds) = face.glyph_bounding_box(id) else { return true };
    let scale = fit.k / face.units_per_em() as f32;
    let margin = 2.0 + sigma * 2.0;
    // Khung muc trong anh, ke ca dau neu co tinh.
    let marks = if whole { &letter.marks[..] } else { &[] };
    let seen_box = marks.iter().fold(letter.part, |a, m| Part { x0: a.x0.min(m.x0), y0: a.y0.min(m.y0), x1: a.x1.max(m.x1), y1: a.y1.max(m.y1), ..a });
    // Cua so tren anh, chua du ca chu cua anh lan chu cua font.
    let (top, bottom) = (fit.base - bounds.y_max as f32 * scale, fit.base - bounds.y_min as f32 * scale);
    let width = (bounds.x_max as f32 - bounds.x_min as f32) * scale;
    let middle = (letter.area.x0 + letter.area.x1) / 2.0;
    let x0 = ((seen_box.x0 as f32).min(middle - width / 2.0) - margin).floor();
    let x1 = ((seen_box.x1 as f32).max(middle + width / 2.0) + margin).ceil();
    let y0 = ((seen_box.y0 as f32).min(top) - margin).floor();
    let y1 = ((seen_box.y1 as f32).max(bottom) + margin).ceil();
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if w > 600 || h > 600 {
        return false;
    }
    let full = (bounds.x_min as f32 + bounds.x_max as f32) / 2.0 * scale;
    let mut place = Placed { id, x: middle - x0 - full, y: fit.base - y0 };
    let mut drawn = brush.draw(face, w, h, scale, &[place]);
    let (mut parts, mut labels) = drawn.parts(0.5);
    if parts.len() > 1
        && let Some(main) = parts.iter().max_by_key(|p| p.area).copied()
    {
        // Dau khong tinh vao than, nen canh giua lai theo than chu.
        let area = drawn.sub_box(&labels, &main);
        place.x += middle - x0 - (area.x0 + area.x1) / 2.0;
        drawn = brush.draw(face, w, h, scale, &[place]);
        (parts, labels) = drawn.parts(0.5);
    }
    if !whole && let Some(main) = parts.iter().max_by_key(|p| p.area) {
        for (px, label) in drawn.px.iter_mut().zip(&labels) {
            if *label != 0 && *label != main.id {
                *px = 0.0;
            }
        }
    }
    drawn.blur(sigma);
    for y in 0..h {
        for x in 0..w {
            let (ix, iy) = (x as isize + x0 as isize, y as isize + y0 as isize);
            let inside = ix >= 0 && iy >= 0 && ix < query.ink.w as isize && iy < query.ink.h as isize;
            let seen = if inside {
                let at = iy as usize * query.ink.w + ix as usize;
                let label = letters.labels[at];
                // Muc mo ngoai khung chu co the la cua chu ben canh.
                let near = |p: &Part| {
                    ix >= p.x0 as isize - 2 && ix < p.x1 as isize + 2 && iy >= p.y0 as isize - 2 && iy < p.y1 as isize + 2
                };
                let own = |p: &Part| label == p.id || (label == 0 && near(p));
                if own(&letter.part) || marks.iter().any(own) { query.ink.px[at] } else { 0.0 }
            } else {
                0.0
            };
            let font = drawn.px[y * w + x];
            if seen > 0.0 || font > 0.0 {
                pairs.push((seen, font));
            }
        }
    }
    true
}

/// Phan khong trung nhau giua muc trong anh va muc cua font, 0 la trung khit.
fn difference(pairs: &[(f32, f32)]) -> f32 {
    // Net manh bi nhoe khong bao gio dat mau muc that, nen muc do duoc trong anh hay dam hon that. Bu lai bang mot he so.
    let (both, own) = pairs.iter().fold((0.0, 0.0), |a, (seen, font)| (a.0 + seen * font, a.1 + font * font));
    if own <= 0.0 {
        return HOPELESS;
    }
    let gain = (both / own).clamp(0.8, 1.6);
    let (mut wrong, mut total) = (0.0, 0.0);
    for (seen, font) in pairs {
        let font = (font * gain).min(1.0);
        wrong += (seen - font).abs();
        total += seen.max(font);
    }
    wrong / total
}

/// So ca dong chu: dung khi chu dinh nhau.
struct WholeLine {
    grid: Vec<f32>,
    columns: usize,
    aspect: f32,
}

impl WholeLine {
    fn of(ink: &Bitmap, all: Rect) -> Self {
        let aspect = all.w() / all.h().max(1.0);
        let columns = ((ROWS as f32 * aspect) as usize).clamp(8, 900);
        Self { grid: ink.sample(all, columns, ROWS, |_| true), columns, aspect: aspect.ln() }
    }

    fn score(&self, text: &str, face: &Face, height: f32, sigma: f32, brush: &mut Brush) -> f32 {
        let line = glyph::lay_out(face, text).or_else(|| glyph::lay_out(face, &glyph::plain_text(text)));
        line.map_or(HOPELESS, |line| self.compare(&line, face, height, sigma, brush))
    }

    fn stretch(&self, line: &glyph::Line) -> f32 {
        ((line.ink.w() / line.ink.h()).ln() - self.aspect).abs()
    }

    fn compare(&self, line: &glyph::Line, face: &Face, height: f32, sigma: f32, brush: &mut Brush) -> f32 {
        let scale = height / line.ink.h();
        let Some(mut drawn) = line.draw(face, scale, 0.0, brush) else { return HOPELESS };
        drawn.blur(sigma);
        let area = Rect { x0: 0.0, y0: 0.0, x1: line.ink.w() * scale, y1: line.ink.h() * scale };
        let cells = drawn.sample(area, self.columns, ROWS, |_| true);
        let pairs: Vec<(f32, f32)> = self.grid.iter().copied().zip(cells).collect();
        difference(&pairs) + 1.5 * self.stretch(line)
    }
}

fn map_font(index: &Index, face: usize) -> Option<Mmap> {
    let file = File::open(index.path(face)).ok()?;
    unsafe { Mmap::map(&file) }.ok()
}

fn with_face<T>(index: &Index, face: usize, work: impl FnOnce(&Face) -> T) -> Option<T> {
    let data = map_font(index, face)?;
    let info = &index.faces[face];
    glyph::open_face(&data, info.index, info.weight).map(|f| work(&f))
}

/// Hai kieu chu trung net hoan toan, chi khac ten hoac khac noi luu.
fn is_twin(a: &[Desc; CHARS.len()], b: &[Desc; CHARS.len()]) -> bool {
    a.iter().zip(b).all(|(x, y)| {
        x.is_present() == y.is_present()
            && (x.aspect() - y.aspect()).abs() < 0.004
            && x.grid.iter().zip(&y.grid).all(|(p, q)| (p & 15).abs_diff(q & 15) <= 1 && (p >> 4).abs_diff(q >> 4) <= 1)
    })
}

/// Ve chu mau bang mot font trong chi muc, chu hoa cao `cap` diem anh.
pub fn preview(index: &Index, face: usize, text: &str, cap: f32) -> Option<Bitmap> {
    with_face(index, face, |f| glyph::preview(f, text, cap))?
}

pub fn percent(score: f32) -> u8 {
    (100.0 - score * 100.0).clamp(0.0, 99.0).round() as u8
}

/// Tim trong cac nguon da cho, giong nhat dung dau. Font trung net chi hien mot lan, uu tien nguon dung truoc.
pub fn search(query: &Query, sources: &[Arc<Index>], limit: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    if let Some(letters) = &query.letters {
        hits = by_letters(query, letters, sources);
    }
    // Chu dinh nhau co khi tinh co cat ra dung so manh; khi khong font nao giong thi so ca dong roi lay cach khop hon.
    if hits.first().is_none_or(|h| h.score > DOUBT) {
        let whole = by_line(query, sources);
        if whole.first().map_or(HOPELESS, |h| h.score) < hits.first().map_or(HOPELESS, |h| h.score) {
            hits = whole;
        }
    }
    hits.truncate(limit);
    hits
}

type Ranked = (f32, usize, usize);

/// Chon chu giua ban OCR cua Windows va ban tu doc: chu nao lam font tot nhat khop anh hon thi dung chu do.
/// OCR duoc uu tien khi ngang nhau vi no hieu tu, giu duoc khoang trang. Dau tieng Viet thi doc lai bang font khop nhat.
pub fn decide(ink: &Bitmap, ocr: &str, sources: &[Arc<Index>], limit: usize) -> Option<(String, Vec<Hit>)> {
    let attempt = |text: &str| {
        let mut query = Query::new(ink.clone(), text).ok()?;
        let mut hits = search(&query, sources, limit);
        // Sua duoc chu nao thi font dung noi ro hon, nho do lan sau doc duoc them dau.
        for _ in 0..3 {
            // Font tot nhat con khac xa thi dau doc lai bang font do khong dang tin.
            if hits.first().is_none_or(|h| h.score > NONSENSE) {
                break;
            }
            let Some(text) = restore(&query, &hits, sources).filter(|t| *t != query.text) else { break };
            query = Query::new(ink.clone(), &text).ok()?;
            hits = search(&query, sources, limit);
        }
        Some((query.text, hits))
    };
    let score = |found: &Option<(String, Vec<Hit>)>| found.as_ref().and_then(|f| f.1.first()).map_or(HOPELESS, |h| h.score);
    let first = attempt(&glyph::vietnamese_only(ocr));
    if score(&first) < 0.08 {
        return first;
    }
    // Chu viet noi net thi ban tu doc chi ra chu vo nghia: tha noi khong doc duoc con hon.
    let own = read(ink.clone(), sources).and_then(|r| attempt(&r.text)).filter(|f| f.1.first().is_some_and(|h| h.score < NONSENSE));
    let read = if score(&own) + 0.04 < score(&first) || first.is_none() { own } else { first };
    if score(&read) <= DOUBT {
        return read;
    }
    let guessed = guess(ink, sources, limit).filter(|f| f.1[0].score < GUESSED);
    if score(&guessed) + 0.04 < score(&read) { guessed } else { read }
}

/// Tim cau mau giong ca dong chu nhat, thu bang moi font. Vong nay cung la vong 1 cua viec tim font nen khong phai so lai tu dau.
fn guess(ink: &Bitmap, sources: &[Arc<Index>], limit: usize) -> Option<(String, Vec<Hit>)> {
    let query = Query::new(ink.clone(), PHRASES[0]).ok()?;
    let seen = WholeLine::of(&query.ink, query.all);
    let mut ranked: Vec<(usize, Ranked)> = everything(sources)
        .par_iter()
        .map_init(Brush::default, |brush, &(s, f)| {
            with_face(&sources[s], f, |face| {
                let score = |(at, text): (usize, &&str)| {
                    let line = glyph::lay_out(face, text).filter(|line| seen.stretch(line) < STRETCH)?;
                    Some((at, (seen.compare(&line, face, ROWS as f32 * 1.5, 0.0, brush), s, f)))
                };
                PHRASES.iter().enumerate().filter_map(score).collect::<Vec<_>>()
            })
            .unwrap_or_default()
        })
        .flatten()
        .collect();
    ranked.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let mut best: Vec<usize> = Vec::new();
    for (at, _) in &ranked {
        if best.len() < 2 && !best.contains(at) {
            best.push(*at);
        }
    }
    let height = query.all.h().max(ROWS as f32);
    let tries = best.into_iter().filter_map(|at| {
        let list = ranked.iter().filter(|r| r.0 == at).map(|r| r.1).collect();
        let hits = finish(finalists(list, sources), sources, |_, _, face, sigma, brush| seen.score(PHRASES[at], face, height, sigma, brush));
        Some((hits.first()?.score, at, hits))
    });
    let (_, at, mut hits) = tries.min_by(|a, b| a.0.total_cmp(&b.0))?;
    // Cat duoc roi tung chu thi so tung chu chinh xac hon so ca dong.
    let query = Query::new(ink.clone(), PHRASES[at]).ok()?;
    if let Some(letters) = &query.letters {
        let exact = by_letters(&query, letters, sources);
        if exact.first().map_or(HOPELESS, |h| h.score) < hits[0].score {
            hits = exact;
        }
    }
    hits.truncate(limit);
    Some((query.text, hits))
}

/// Doc lai dau cua tung chu: thu moi dau tieng Viet bang vai font giong nhat, lay dau nao ve ra trung anh nhat.
fn restore(query: &Query, hits: &[Hit], sources: &[Arc<Index>]) -> Option<String> {
    let letters = query.letters.as_ref()?;
    let near = hits.first()?.score + CLOSE;
    let fonts: Vec<&Hit> = hits.iter().filter(|h| h.score < near && sources[h.source].faces[h.face].vietnamese).take(3).collect();
    let maps: Vec<(Mmap, &Hit)> = fonts.into_iter().filter_map(|h| Some((map_font(&sources[h.source], h.face)?, h))).collect();
    let faces: Vec<(Face, Fit)> = maps
        .iter()
        .filter_map(|(data, hit)| {
            let info = &sources[hit.source].faces[hit.face];
            Some((glyph::open_face(data, info.index, info.weight)?, fit(&letters.list, sources[hit.source].descs(hit.face))?))
        })
        .collect();
    if faces.is_empty() {
        return None;
    }
    let better: Vec<(usize, char)> = letters
        .list
        .par_iter()
        .map_init(Brush::default, |brush, letter| {
            let mut pairs = Vec::new();
            let mut cost = |c: char| {
                let tries = faces.iter().filter_map(|(face, fit)| {
                    pairs.clear();
                    let id = drawable(face, c)?;
                    lay_over(query, letters, letter, face, fit, (id, true), 0.6, brush, &mut pairs).then(|| difference(&pairs))
                });
                tries.fold(HOPELESS, f32::min)
            };
            let now = cost(letter.char);
            let (best, char) = glyph::accented(letter.char).into_iter().map(|c| (cost(c), c)).min_by(|a, b| a.0.total_cmp(&b.0))?;
            (best + SURE < now).then_some((letter.at, char))
        })
        .flatten()
        .collect();
    let mut text: Vec<char> = query.text.chars().collect();
    better.into_iter().for_each(|(at, c)| text[at] = c);
    Some(text.into_iter().collect())
}

fn everything(sources: &[Arc<Index>]) -> Vec<(usize, usize)> {
    sources.iter().enumerate().flat_map(|(s, index)| (0..index.faces.len()).map(move |f| (s, f))).collect()
}

fn by_letters(query: &Query, letters: &Letters, sources: &[Arc<Index>]) -> Vec<Hit> {
    let ranked = everything(sources).par_iter().map(|&(s, f)| (quick_score(&letters.list, sources[s].descs(f)), s, f)).collect();
    finish(finalists(ranked, sources), sources, |s, f, face, sigma, brush| close_score(query, letters, sources[s].descs(f), face, sigma, brush))
}

fn by_line(query: &Query, sources: &[Arc<Index>]) -> Vec<Hit> {
    let line = WholeLine::of(&query.ink, query.all);
    let ranked = everything(sources)
        .par_iter()
        .map_init(Brush::default, |brush, &(s, f)| {
            (with_face(&sources[s], f, |face| line.score(&query.text, face, ROWS as f32 * 1.5, 0.0, brush)).unwrap_or(HOPELESS), s, f)
        })
        .collect();
    let height = query.all.h().max(ROWS as f32);
    finish(finalists(ranked, sources), sources, |_, _, face, sigma, brush| line.score(&query.text, face, height, sigma, brush))
}

/// Nhom dau cua vong 1. Gop font trung net ngay tu day de nhom khong bi mot font chiem nhieu cho.
fn finalists(mut ranked: Vec<Ranked>, sources: &[Arc<Index>]) -> Vec<Ranked> {
    ranked.retain(|r| r.0 < HOPELESS);
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut chosen: Vec<Ranked> = Vec::with_capacity(FINALISTS);
    for item in ranked {
        if chosen.len() >= FINALISTS {
            break;
        }
        let descs = sources[item.1].descs(item.2);
        let mut near = chosen.iter_mut().rev().take_while(|c| item.0 - c.0 < 0.01);
        match near.find(|c| is_twin(sources[c.1].descs(c.2), descs)) {
            Some(twin) => {
                if (item.1, item.2) < (twin.1, twin.2) {
                    (twin.1, twin.2) = (item.1, item.2);
                }
            }
            None => chosen.push(item),
        }
    }
    chosen
}

/// Vong 2: ve lai bang font that.
fn finish(chosen: Vec<Ranked>, sources: &[Arc<Index>], score: impl Fn(usize, usize, &Face, f32, &mut Brush) -> f32 + Sync) -> Vec<Hit> {
    let again = |sigma: f32, list: &[Ranked]| -> Vec<f32> {
        list.par_iter()
            .map_init(Brush::default, |brush, &(_, s, f)| with_face(&sources[s], f, |face| score(s, f, face, sigma, brush)).unwrap_or(HOPELESS))
            .collect()
    };
    // Do nhoe cua anh: muc nao lam nhom dau khop nhat thi dung muc do cho moi font.
    let head = &chosen[..chosen.len().min(10)];
    let best_three = |mut scores: Vec<f32>| {
        scores.sort_by(f32::total_cmp);
        scores.iter().take(3).sum::<f32>()
    };
    let sigma = SIGMAS.map(|sigma| (best_three(again(sigma, head)), sigma)).into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |s| s.1);
    let mut hits: Vec<Hit> = again(sigma, &chosen)
        .into_iter()
        .zip(&chosen)
        .filter(|(score, _)| *score < HOPELESS)
        .map(|(score, &(first, source, face))| {
            // Hai vong nhin hai mat khac nhau cua chu, lay trung binh thi on dinh hon tung cai.
            let score = (score + first) / 2.0;
            Hit { source, face, score, percent: percent(score) }
        })
        .collect();
    hits.sort_by(|a, b| a.score.total_cmp(&b.score));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{self, FontFace};
    use crate::photo::{Photo, Region};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str, fonts: &[(&str, &str)]) -> Self {
            let path = std::env::temp_dir().join(format!("ifindfont_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("con")).unwrap();
            for (from, to) in fonts {
                fs::copy(Path::new("C:/Windows/Fonts").join(from), path.join(to)).unwrap();
            }
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn scan(cache: &Folder, root: &Folder, old: Option<&Index>) -> (Option<Index>, usize) {
        let read = AtomicUsize::new(0);
        let found = index::scan(&cache.0, std::slice::from_ref(&root.0), old, &AtomicBool::new(false), &|_, total| {
            read.store(total, Ordering::Relaxed);
        });
        (found.unwrap(), read.into_inner())
    }

    /// Anh chu trang tren nen xanh, them khoang cach chu nhu nguoi thiet ke hay lam.
    fn picture(font: &str, text: &str, cap: f32, blur: f32) -> Photo {
        let data = fs::read(Path::new("C:/Windows/Fonts").join(font)).unwrap();
        let mut ink = glyph::preview(&glyph::open_face(&data, 0, 0).unwrap(), text, cap).unwrap();
        ink.blur(blur);
        let (w, h) = (ink.w + 24, ink.h + 24);
        let mut pixels = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                let inside = (12..12 + ink.w).contains(&x) && (12..12 + ink.h).contains(&y);
                let v = if inside { ink.px[(y - 12) * ink.w + x - 12] } else { 0.0 };
                let mix = |a: f32, b: f32| (a + (b - a) * v) as u32;
                pixels[y * w + x] = mix(20.0, 255.0) << 16 | mix(70.0, 250.0) << 8 | mix(160.0, 240.0);
            }
        }
        Photo::from_bgra(w, h, &pixels).unwrap()
    }

    fn find(photo: &Photo, text: &str, sources: &[Arc<Index>]) -> Vec<Hit> {
        search(&Query::new(photo.ink(photo.whole()).unwrap(), text).unwrap(), sources, 20)
    }

    #[test]
    fn tim_dung_font_va_chi_quet_lai_file_doi() {
        let cache = Folder::new("cache", &[]);
        let main = Folder::new("chinh", &[("arial.ttf", "arial.ttf"), ("georgia.ttf", "con/georgia.ttf"), ("times.ttf", "times.ttf"), ("verdana.ttf", "verdana.ttf")]);
        let own = Folder::new("rieng", &[("arial.ttf", "ban_sao.ttf"), ("tahoma.ttf", "tahoma.ttf")]);
        fs::write(main.0.join("hong.ttf"), b"khong phai font").unwrap();

        let (first, read) = scan(&cache, &main, None);
        let first = first.unwrap();
        assert_eq!((first.files.len(), first.faces.len(), read), (5, 4, 5));
        assert!(scan(&cache, &main, Some(&first)).0.is_none(), "khong co gi doi thi khong ghi lai");
        assert_eq!(index::load(&cache.0, std::slice::from_ref(&main.0)).unwrap().faces, first.faces);

        // Bot mot file, them mot file: chi doc file moi.
        fs::remove_file(main.0.join("times.ttf")).unwrap();
        fs::copy("C:/Windows/Fonts/segoeui.ttf", main.0.join("segoeui.ttf")).unwrap();
        let (second, read) = scan(&cache, &main, Some(&first));
        let second = second.unwrap();
        assert_eq!(read, 1);
        let names: Vec<String> = second.faces.iter().map(FontFace::title).collect();
        assert!(names.contains(&"Segoe UI".into()) && names.contains(&"Georgia".into()) && !names.contains(&"Times New Roman".into()), "{names:?}");
        // Georgia cua Windows khong co chu "ộ".
        assert!(second.faces.iter().all(|f| f.vietnamese == (f.family != "Georgia")));

        let sources = [Arc::new(second), Arc::new(scan(&cache, &own, None).0.unwrap())];
        for (font, name) in [("arial.ttf", "Arial"), ("georgia.ttf", "Georgia"), ("verdana.ttf", "Verdana"), ("tahoma.ttf", "Tahoma"), ("segoeui.ttf", "Segoe UI")] {
            for (text, cap, blur) in [("Mở cửa từ 8h", 40.0, 0.4), ("TIỆC CƯỚI", 90.0, 1.0), ("Trà sữa", 18.0, 0.7)] {
                let hits = find(&picture(font, text, cap, blur), text, &sources);
                let titles: Vec<String> = hits.iter().map(|h| sources[h.source].faces[h.face].title()).collect();
                assert_eq!(titles[0], name, "{text} {cap}: {titles:?}");
                assert_eq!(titles.iter().filter(|t| *t == "Arial").count(), 1, "ban sao chi hien mot lan");
                assert!(hits[0].percent >= 75 && hits.is_sorted_by_key(|h| h.score), "{text} {font} {}", hits[0].percent);
            }
        }
        // Anh chup nghieng: xoay thang lai thi tim van dung, vung khoanh di theo chu.
        let flat = picture("verdana.ttf", "Mở cửa từ 8h", 60.0, 0.6);
        let tilted = flat.straighten(-12.0);
        let straight = tilted.straighten(12.0);
        assert!((tilted.blind_tilt() - 12.0).abs() <= 1.0 && flat.blind_tilt() == 0.0, "{} {}", tilted.blind_tilt(), flat.blind_tilt());
        assert_eq!(flat.measure_tilt(flat.whole(), 5.0), 0.0, "OCR bao nghieng nham thi khong xoay");
        let region = tilted.straight_region(flat.straight_region(flat.whole(), -12.0), 12.0).clip(&straight);
        let middle = |r: Region| (r.x + r.w / 2 - straight.width as i32 / 2).abs().max((r.y + r.h / 2 - straight.height as i32 / 2).abs());
        assert!(tilted.height > flat.height * 2 && middle(region) <= 2, "{region:?}");
        let around = Region { x: (straight.width - flat.width) as i32 / 2, y: (straight.height - flat.height) as i32 / 2, w: flat.width as i32, h: flat.height as i32 };
        let hits = search(&Query::new(straight.ink(around).unwrap(), "Mở cửa từ 8h").unwrap(), &sources, 10);
        assert_eq!(sources[hits[0].source].faces[hits[0].face].title(), "Verdana");

        // Chu bi doc sai het, OCR chiu: van nhan ra cau quen thuoc.
        let (text, hits) = decide(&{ let p = picture("georgia.ttf", "Save the Date", 40.0, 0.5); p.ink(p.whole()).unwrap() }, "", &sources, 10).unwrap();
        assert_eq!((text.as_str(), sources[hits[0].source].faces[hits[0].face].title().as_str()), ("Save the Date", "Georgia"));

        let arial = &find(&picture("arial.ttf", "Mở cửa", 40.0, 0.4), "Mở cửa", &sources)[0];
        assert_eq!(arial.source, 0, "font trung thi uu tien nguon dung truoc");
    }

    #[test]
    fn tu_doc_chu_khi_ocr_sai() {
        let (cache, main) = (Folder::new("cache_doc", &[]), Folder::new("doc", &[("arial.ttf", "a.ttf"), ("verdana.ttf", "b.ttf"), ("tahoma.ttf", "c.ttf")]));
        let sources = [Arc::new(scan(&cache, &main, None).0.unwrap())];
        let photo = picture("verdana.ttf", "Mở cửa từ 8h", 40.0, 0.4);
        let ink = photo.ink(photo.whole()).unwrap();
        assert_eq!(read(ink.clone(), &sources).unwrap().text, "Mơ cưa tư 8h");
        for (ocr, want) in [("Md cira tir 8h", "Mở cửa từ 8h"), ("Mở cửa từ 8h", "Mở cửa từ 8h"), ("Mö cua tü 8h", "Mở cửa từ 8h"), ("", "Mở cửa từ 8h")] {
            let (text, hits) = decide(&ink, ocr, &sources, 5).unwrap();
            assert_eq!((text.as_str(), sources[0].faces[hits[0].face].family.as_str()), (want, "Verdana"));
        }
    }

    #[test]
    fn khong_co_chu_hoac_khong_co_font_thi_khong_sap() {
        let photo = picture("arial.ttf", "Alo", 30.0, 0.3);
        let ink = || photo.ink(photo.whole()).unwrap();
        assert!(Query::new(ink(), "  ... ").is_err());
        assert!(Query::new(Bitmap::new(40, 20), "Alo").is_err());
        assert!(search(&Query::new(ink(), "Alo").unwrap(), &[], 20).is_empty());
    }

    #[test]
    fn dau_cau_va_dau_thanh_khong_lam_lech_chu() {
        let text = "Giá: 50.000đ - sỉ!";
        let photo = picture("arial.ttf", "Giá 50.000đ - sỉ!", 40.0, 0.3);
        let query = Query::new(photo.ink(photo.whole()).unwrap(), "Giá 50.000đ - sỉ!").unwrap();
        let slots: Vec<char> = query.letters.as_ref().unwrap().list.iter().map(|l| CHARS[l.slot]).collect();
        assert_eq!(slots, "Gia50000đsi".chars().collect::<Vec<_>>());
        // Dau hai cham gom hai manh, khong dem duoc chac chan nen so ca dong.
        assert!(!Query::new(photo.ink(photo.whole()).unwrap(), text).unwrap().is_split());
    }
}
