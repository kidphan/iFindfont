//! Ve net chu tu file font va tom tat hinh dang tung chu thanh mot o 16 x 16.

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use rustybuzz::ttf_parser::{self, GlyphId, OutlineBuilder, PlatformId, Tag};
use rustybuzz::{Face, UnicodeBuffer};
use unicode_normalization::UnicodeNormalization;

pub const GRID: usize = 16;
const PACKED: usize = GRID * GRID / 2;

/// Chu duoc ghi vao chi muc. Chu co dau thanh so bang than chu; d gach, o va u co rau co hinh rieng.
pub const CHARS: [char; 68] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z',
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'đ', 'Đ', 'ơ', 'Ơ', 'ư', 'Ư',
];

pub fn slot(c: char) -> Option<usize> {
    CHARS.iter().position(|x| *x == c)
}

/// Bo dau thanh va dau mu, giu d gach va rau cua o, u.
pub fn base_char(c: char) -> char {
    if matches!(c, 'đ' | 'Đ') {
        return c;
    }
    let mut parts = c.nfd();
    let Some(first) = parts.next() else { return c };
    match (first, parts.any(|p| p == '\u{31b}')) {
        ('o', true) => 'ơ',
        ('O', true) => 'Ơ',
        ('u', true) => 'ư',
        ('U', true) => 'Ư',
        _ => first,
    }
}

/// Moi chu tieng Viet cung goc voi `c`, ke ca chinh no: "a" ra a à á ả ã ạ ă ằ... Chu khong bao gio mang dau thi rong.
pub fn accented(c: char) -> Vec<char> {
    let root = plain_text(&c.to_string()).chars().next().unwrap_or(c);
    let shapes: &[&str] = match root.to_ascii_lowercase() {
        'a' => &["", "\u{306}", "\u{302}"],
        'e' => &["", "\u{302}"],
        'o' => &["", "\u{302}", "\u{31b}"],
        'u' => &["", "\u{31b}"],
        'i' | 'y' => &[""],
        'd' => return if root == 'd' { vec!['d', 'đ'] } else { vec!['D', 'Đ'] },
        _ => return Vec::new(),
    };
    let tones = ["", "\u{300}", "\u{301}", "\u{309}", "\u{303}", "\u{323}"];
    shapes.iter().flat_map(|shape| tones.map(|tone| format!("{root}{shape}{tone}").nfc().next().unwrap_or(root))).collect()
}

/// Bo dau khong co trong tieng Viet. OCR khong biet tieng Viet hay doc "Trà" thanh "Trä".
pub fn vietnamese_only(text: &str) -> String {
    let fix = |c: char| if c.is_ascii() || !c.is_alphabetic() || accented(c).contains(&c) { c } else { base_char(c) };
    text.nfc().map(fix).collect()
}

/// Bo het dau tieng Viet, dung de ve chu mau bang font khong co chu Viet.
pub fn plain_text(text: &str) -> String {
    text.nfd()
        .filter(|c| !matches!(*c as u32, 0x300..=0x36F))
        .map(|c| match c {
            'đ' => 'd',
            'Đ' => 'D',
            _ => c,
        })
        .collect()
}

// ---- Anh do phu ----

/// Do phu muc cua tung diem anh, 0..=1.
#[derive(Clone, Debug, Default)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
}

/// Mot manh muc lien nhau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub id: u32,
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub area: usize,
}

impl Bitmap {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0.0; w * h] }
    }

    /// Cac manh muc lien nhau va nhan cua tung diem (0 la nen).
    pub fn parts(&self, threshold: f32) -> (Vec<Part>, Vec<u32>) {
        let mut labels = vec![0u32; self.px.len()];
        let mut parts = Vec::new();
        let mut stack = Vec::new();
        for start in 0..self.px.len() {
            if self.px[start] < threshold || labels[start] != 0 {
                continue;
            }
            let id = parts.len() as u32 + 1;
            let mut part = Part { id, x0: self.w, y0: self.h, x1: 0, y1: 0, area: 0 };
            labels[start] = id;
            stack.push(start);
            while let Some(at) = stack.pop() {
                let (x, y) = (at % self.w, at / self.w);
                part.x0 = part.x0.min(x);
                part.x1 = part.x1.max(x + 1);
                part.y0 = part.y0.min(y);
                part.y1 = part.y1.max(y + 1);
                part.area += 1;
                for ny in y.saturating_sub(1)..(y + 2).min(self.h) {
                    for nx in x.saturating_sub(1)..(x + 2).min(self.w) {
                        let next = ny * self.w + nx;
                        if labels[next] == 0 && self.px[next] >= threshold {
                            labels[next] = id;
                            stack.push(next);
                        }
                    }
                }
            }
            parts.push(part);
        }
        (parts, labels)
    }

    /// Bien cua mot manh, noi suy theo do dam cua hang va cot ria nen chinh xac duoi mot diem anh.
    pub fn sub_box(&self, labels: &[u32], part: &Part) -> Rect {
        let value = |x: isize, y: isize| {
            if x < 0 || y < 0 || x >= self.w as isize || y >= self.h as isize {
                return 0.0;
            }
            let at = y as usize * self.w + x as usize;
            if labels[at] == part.id || labels[at] == 0 { self.px[at].min(1.0) } else { 0.0 }
        };
        let row = |y: isize| (part.x0 as isize..part.x1 as isize).map(|x| value(x, y)).fold(0.0, f32::max);
        let column = |x: isize| (part.y0 as isize..part.y1 as isize).map(|y| value(x, y)).fold(0.0, f32::max);
        Rect {
            x0: part.x0 as f32 - column(part.x0 as isize - 1),
            y0: part.y0 as f32 - row(part.y0 as isize - 1),
            x1: part.x1 as f32 + column(part.x1 as isize),
            y1: part.y1 as f32 + row(part.y1 as isize),
        }
    }

    /// Lay mau trung binh dien tich cua `area` thanh luoi `w` x `h`; `keep` chon diem duoc tinh.
    pub fn sample(&self, area: Rect, w: usize, h: usize, keep: impl Fn(usize) -> bool) -> Vec<f32> {
        let (cell_w, cell_h) = (area.w() / w as f32, area.h() / h as f32);
        // Trong so theo tung chieu tinh mot lan, khoi lap lai trong vong trong.
        let spans = |start: f32, size: f32, count: usize, limit: usize| -> Vec<Vec<(usize, f32)>> {
            (0..count)
                .map(|i| {
                    let (a, b) = (start + i as f32 * size, start + (i + 1) as f32 * size);
                    (a.floor().max(0.0) as usize..(b.ceil().max(0.0) as usize).min(limit))
                        .map(|p| (p, (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0) / size))
                        .collect()
                })
                .collect()
        };
        let (columns, rows) = (spans(area.x0, cell_w, w, self.w), spans(area.y0, cell_h, h, self.h));
        let mut out = Vec::with_capacity(w * h);
        for row in &rows {
            for column in &columns {
                let mut sum = 0.0;
                for (y, wy) in row {
                    for (x, wx) in column {
                        let at = y * self.w + x;
                        if keep(at) {
                            sum += self.px[at] * wx * wy;
                        }
                    }
                }
                out.push(sum);
            }
        }
        out
    }

    /// Goc nghieng cua dong chu trong khoang `from`..`to`, 0 neu goc tot nhat khong ro hon dung yen `clear` lan.
    /// Muc gon theo hang nhat khi chan chu, than chu nam ngang: dich tung cot theo goc roi dem muc tung hang.
    pub fn tilt(&self, from: f32, to: f32, clear: f32) -> f32 {
        let dots: Vec<(f32, f32, f32)> = self.px.iter().enumerate().filter(|v| *v.1 > 0.1)
            .map(|(at, v)| ((at % self.w) as f32 - self.w as f32 / 2.0, (at / self.w) as f32, *v))
            .collect();
        let reach = self.w as f32 / 2.0 * from.abs().max(to.abs()).to_radians().tan() + 1.0;
        let focus = |angle: f32| {
            let slope = angle.to_radians().tan();
            let mut rows = vec![0f32; self.h + reach as usize * 2 + 4];
            for (x, y, v) in &dots {
                let y = y - x * slope + reach;
                rows[y as usize] += v * (1.0 - y.fract());
                rows[y as usize + 1] += v * y.fract();
            }
            rows.windows(2).map(|r| (r[1] - r[0]).powi(2)).sum::<f32>()
        };
        let tries = (0..=((to - from) * 2.0) as i32).map(|i| from + i as f32 / 2.0);
        let (best, angle) = tries.map(|angle| (focus(angle), angle)).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
        if best > focus(0.0) * clear { angle } else { 0.0 }
    }

    /// Lam nhoe Gauss, dung de bat chuoc anh goc.
    pub fn blur(&mut self, sigma: f32) {
        if sigma < 0.05 {
            return;
        }
        let radius = (sigma * 2.5).ceil() as usize;
        let mut kernel: Vec<f32> = (0..=radius).map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp()).collect();
        let total = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
        kernel.iter_mut().for_each(|k| *k /= total);
        let mut other = vec![0.0; self.px.len()];
        for y in 0..self.h {
            let (from, to) = (&self.px[y * self.w..][..self.w], &mut other[y * self.w..][..self.w]);
            for (x, out) in to.iter_mut().enumerate() {
                let mut sum = from[x] * kernel[0];
                for (i, k) in kernel.iter().enumerate().skip(1) {
                    sum += k * (if x >= i { from[x - i] } else { 0.0 } + from.get(x + i).copied().unwrap_or(0.0));
                }
                *out = sum;
            }
        }
        self.px.fill(0.0);
        for y in 0..self.h {
            for (i, k) in kernel.iter().enumerate() {
                let mut add = |source: usize| {
                    let (from, to) = (&other[source * self.w..][..self.w], &mut self.px[y * self.w..][..self.w]);
                    for (out, value) in to.iter_mut().zip(from) {
                        *out += k * value;
                    }
                };
                if y >= i {
                    add(y - i);
                }
                if i > 0 && y + i < self.h {
                    add(y + i);
                }
            }
        }
    }
}

// ---- Mo ta mot chu ----

/// Hinh cua mot chu keo ve o vuong 16 x 16 (4 bit moi o), kem ti le va vi tri so voi dong.
/// Doc thang tu file chi muc nen bo cuc bo nho phai co dinh.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desc {
    pub grid: [u8; PACKED],
    /// ln(rong / cao) x 4096.
    aspect: i16,
    /// Mep tren va duoi, don vi em x 8192, truc y huong len.
    top: i16,
    bottom: i16,
    present: u16,
}

pub const DESC_SIZE: usize = size_of::<Desc>();
const _: () = assert!(DESC_SIZE == 136 && align_of::<Desc>() == 2);

impl Desc {
    pub const EMPTY: Self = Self { grid: [0; PACKED], aspect: 0, top: 0, bottom: 0, present: 0 };

    pub fn of(bitmap: &Bitmap, labels: &[u32], part: &Part) -> (Self, Rect) {
        let area = bitmap.sub_box(labels, part);
        let cells = bitmap.sample(area, GRID, GRID, |at| labels[at] == part.id || labels[at] == 0);
        let mut grid = [0u8; PACKED];
        for (out, pair) in grid.iter_mut().zip(cells.chunks_exact(2)) {
            let level = |v: f32| (v.clamp(0.0, 1.0) * 15.0).round() as u8;
            *out = level(pair[0]) | level(pair[1]) << 4;
        }
        let aspect = ((area.w() / area.h().max(0.01)).max(0.01).ln() * 4096.0) as i16;
        (Self { grid, aspect, top: 0, bottom: 0, present: 1 }, area)
    }

    pub fn is_present(&self) -> bool {
        self.present == 1
    }
    pub fn aspect(&self) -> f32 {
        self.aspect as f32 / 4096.0
    }
    pub fn top(&self) -> f32 {
        self.top as f32 / 8192.0
    }
    pub fn bottom(&self) -> f32 {
        self.bottom as f32 / 8192.0
    }
    /// 0 la trung khit, 1 la nguoc hoan toan.
    pub fn distance(&self, other: &Self) -> f32 {
        let mut sum = 0u32;
        for (a, b) in self.grid.iter().zip(&other.grid) {
            sum += ((a & 15).abs_diff(b & 15) + (a >> 4).abs_diff(b >> 4)) as u32;
        }
        sum as f32 / (GRID * GRID * 15) as f32
    }
}

// ---- Doc font ----

/// Mo mot kieu chu; `weight` khac 0 la do dam cua font bien thien.
pub fn open_face(data: &[u8], index: u32, weight: u16) -> Option<Face<'_>> {
    let mut face = ttf_parser::Face::parse(data, index).ok()?;
    if weight > 0 {
        face.set_variation(Tag::from_bytes(b"wght"), weight as f32);
    }
    Some(Face::from_face(face))
}

/// Tim hinh cua mot chu, ke ca font cu danh ma kieu ky hieu.
pub fn glyph_of(face: &Face, c: char) -> Option<GlyphId> {
    if let Some(id) = face.glyph_index(c) {
        return Some(id);
    }
    if !c.is_ascii() || face.tables().cmap?.subtables.into_iter().any(|t| t.is_unicode()) {
        return None;
    }
    face.tables().cmap?.subtables.into_iter().filter(|t| t.platform_id == PlatformId::Windows).find_map(|t| t.glyph_index(0xF000 + c as u32))
}

pub fn has_vietnamese(face: &Face) -> bool {
    ['đ', 'ơ', 'ư', 'ế', 'ữ', 'ậ', 'Đ', 'Ộ'].iter().all(|c| {
        face.glyph_index(*c).is_some_and(|id| face.glyph_bounding_box(id).is_some())
    })
}

struct Pen<'a> {
    raster: &'a mut Rasterizer,
    scale: f32,
    x: f32,
    y: f32,
    start: Point,
    last: Point,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        point(self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.at(x, y);
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.raster.draw_line(self.last, to);
        self.last = to;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (control, to) = (self.at(x1, y1), self.at(x, y));
        self.raster.draw_quad(self.last, control, to);
        self.last = to;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.raster.draw_cubic(self.last, a, b, to);
        self.last = to;
    }
    fn close(&mut self) {
        if self.last != self.start {
            self.raster.draw_line(self.last, self.start);
        }
        self.last = self.start;
    }
}

/// Mot chu dat san: goc chu o (x, y) diem anh, `scale` la diem anh tren moi don vi font.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub id: GlyphId,
    pub x: f32,
    pub y: f32,
}

/// Bo ve dung lai duoc cho nhieu chu.
pub struct Brush(Rasterizer);

impl Default for Brush {
    fn default() -> Self {
        Self(Rasterizer::new(1, 1))
    }
}

impl Brush {
    pub fn draw(&mut self, face: &Face, w: usize, h: usize, scale: f32, glyphs: &[Placed]) -> Bitmap {
        self.0.reset(w, h);
        let zero = point(0.0, 0.0);
        for glyph in glyphs {
            face.outline_glyph(glyph.id, &mut Pen { raster: &mut self.0, scale, x: glyph.x, y: glyph.y, start: zero, last: zero });
        }
        let mut out = Bitmap::new(w, h);
        self.0.for_each_pixel(|at, value| out.px[at] = value.min(1.0));
        out
    }
}

/// Mo ta moi chu trong `CHARS` cua mot font. None neu font gan nhu khong co chu Latin.
pub fn describe_face(face: &Face, brush: &mut Brush) -> Option<Box<[Desc; CHARS.len()]>> {
    let mut out = Box::new([Desc::EMPTY; CHARS.len()]);
    let mut count = 0;
    for (desc, c) in out.iter_mut().zip(CHARS) {
        if let Some(found) = glyph_of(face, c).and_then(|id| describe_glyph(face, id, brush)) {
            *desc = found;
            count += 1;
        }
    }
    (count >= 24).then_some(out)
}

fn describe_glyph(face: &Face, id: GlyphId, brush: &mut Brush) -> Option<Desc> {
    let bounds = face.glyph_bounding_box(id)?;
    let (w, h) = (bounds.x_max as f32 - bounds.x_min as f32, bounds.y_max as f32 - bounds.y_min as f32);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale = 48.0 / w.max(h);
    let at = Placed { id, x: 2.0 - bounds.x_min as f32 * scale, y: 2.0 + bounds.y_max as f32 * scale };
    let bitmap = brush.draw(face, (w * scale).ceil() as usize + 4, (h * scale).ceil() as usize + 4, scale, &[at]);
    let (parts, labels) = bitmap.parts(0.5);
    // Chi lay than chu: dau cham cua i, j bo qua, giong cach tach chu tu anh.
    let main = parts.iter().max_by_key(|p| p.area)?;
    let (mut desc, area) = Desc::of(&bitmap, &labels, main);
    let em = face.units_per_em() as f32 * scale;
    let quantize = |y: f32| ((at.y - y) / em * 8192.0).clamp(-32000.0, 32000.0) as i16;
    (desc.top, desc.bottom) = (quantize(area.y0), quantize(area.y1));
    Some(desc)
}

/// Xep mot dong chu nhu trinh soan thao: co can chu, chu noi, dau. Toa do theo don vi font, goc o duong chan.
pub struct Line {
    pub glyphs: Vec<Placed>,
    /// Khung muc, truc y huong len.
    pub ink: Rect,
}

pub fn lay_out(face: &Face, text: &str) -> Option<Line> {
    let mut buffer = UnicodeBuffer::new();
    if face.glyph_index('A').is_none() {
        // Font ky hieu: chu nam o vung ma rieng.
        text.chars().for_each(|c| buffer.add(if c.is_ascii() { char::from_u32(0xF000 + c as u32).unwrap_or(c) } else { c }, 0));
    } else {
        buffer.push_str(text);
    }
    buffer.guess_segment_properties();
    let shaped = rustybuzz::shape(face, &[], buffer);
    let mut pen = 0.0;
    let mut ink = Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN };
    let mut glyphs = Vec::new();
    for (info, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
        if info.glyph_id == 0 {
            return None;
        }
        let id = GlyphId(info.glyph_id as u16);
        let (x, y) = (pen + position.x_offset as f32, position.y_offset as f32);
        if let Some(b) = face.glyph_bounding_box(id) {
            ink.x0 = ink.x0.min(x + b.x_min as f32);
            ink.y0 = ink.y0.min(y + b.y_min as f32);
            ink.x1 = ink.x1.max(x + b.x_max as f32);
            ink.y1 = ink.y1.max(y + b.y_max as f32);
            glyphs.push(Placed { id, x, y });
        }
        pen += position.x_advance as f32;
    }
    (!glyphs.is_empty() && ink.w() > 0.0 && ink.h() > 0.0).then_some(Line { glyphs, ink })
}

impl Line {
    /// Ve sao cho khung muc cham mep `margin`. Anh qua rong thi bo.
    pub fn draw(&self, face: &Face, scale: f32, margin: f32, brush: &mut Brush) -> Option<Bitmap> {
        let w = (self.ink.w() * scale + margin * 2.0).ceil() as usize;
        let h = (self.ink.h() * scale + margin * 2.0).ceil() as usize;
        if w == 0 || h == 0 || w > 8000 || h > 2000 {
            return None;
        }
        let placed: Vec<Placed> = self
            .glyphs
            .iter()
            .map(|g| Placed { id: g.id, x: margin + (g.x - self.ink.x0) * scale, y: margin + (self.ink.y1 - g.y) * scale })
            .collect();
        Some(brush.draw(face, w, h, scale, &placed))
    }
}

/// Chu mau de hien trong danh sach: chu hoa cao `cap` diem anh. Font thieu chu Viet thi ve chu khong dau, thieu ky hieu la thi bo ky hieu do.
pub fn preview(face: &Face, text: &str, cap: f32) -> Option<Bitmap> {
    let known = || plain_text(text).chars().filter(|c| c.is_whitespace() || glyph_of(face, *c).is_some()).collect::<String>();
    let line = lay_out(face, text).or_else(|| lay_out(face, &plain_text(text))).or_else(|| lay_out(face, &known()))?;
    let height = ['H', 'E', 'x']
        .iter()
        .find_map(|c| face.glyph_bounding_box(glyph_of(face, *c)?).map(|b| b.y_max as f32 * if *c == 'x' { 1.4 } else { 1.0 }))
        .filter(|h| *h > 0.0)
        .unwrap_or(face.units_per_em() as f32 * 0.7);
    line.draw(face, cap / height, 1.0, &mut Brush::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bo_dau_thanh_giu_rau() {
        let base: String = "Trường Đặng ẤỚỰ".chars().map(base_char).collect();
        assert_eq!(base, "Trương Đang AƠƯ");
        assert_eq!(plain_text("Trường Đặng ẤỚỰ"), "Truong Dang AOU");
        assert!(base.chars().filter(|c| *c != ' ').all(|c| slot(c).is_some()));
    }

    #[test]
    fn tach_manh_va_lay_mau() {
        let mut b = Bitmap::new(10, 6);
        for y in 1..5 {
            for x in [1, 2, 6, 7, 8] {
                b.px[y * 10 + x] = 1.0;
            }
        }
        let (parts, labels) = b.parts(0.5);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].x0, parts[0].x1, parts[0].area), (1, 3, 8));
        let area = b.sub_box(&labels, &parts[1]);
        assert_eq!(area, Rect { x0: 6.0, y0: 1.0, x1: 9.0, y1: 5.0 });
        assert!(b.sample(area, 4, 4, |_| true).iter().all(|v| (v - 1.0).abs() < 1e-4));
        // Lam nhoe khong lam mat muc.
        let before: f32 = b.px.iter().sum();
        let mut wide = Bitmap::new(30, 26);
        for y in 0..6 {
            wide.px[(y + 10) * 30 + 10..][..10].copy_from_slice(&b.px[y * 10..][..10]);
        }
        wide.blur(1.2);
        assert!((wide.px.iter().sum::<f32>() - before).abs() < 0.05);
    }

    #[test]
    fn khoang_cach_hai_o() {
        let mut a = Desc::EMPTY;
        assert_eq!(a.distance(&a), 0.0);
        a.grid = [0xFF; PACKED];
        assert_eq!(a.distance(&Desc::EMPTY), 1.0);
    }
}
