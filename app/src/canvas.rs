//! Be mat ve: mot DIB vua du cho phan can ve lai, dung xong bo ngay.
//! GDI viet chu, tiny-skia ve net min canh. Toa do luon la toa do cua so, canvas tu tru goc cua no.
//! Lay tu iRemoBG, them ve chu mau.

use anyhow::{Context, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pattern, PixmapMut, PixmapRef,
    Rect as SkiaRect, SpreadMode, Stroke, StrokeDash, Transform,
};
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DeleteDC,
    DeleteObject, DrawTextW, GdiFlush, GetTextExtentPoint32W, GetTextFaceW, HBITMAP, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::core::HSTRING;

/// Anh nho da nhan do duc, thu tu byte BGRA nhu DIB cua Windows.
pub struct Small {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

// ---- Hinh chu nhat ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn grow(&self, by: i32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + by * 2, self.h + by * 2)
    }
    pub fn clip(&self, other: &Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (w, h) = (self.right().min(other.right()) - x, self.bottom().min(other.bottom()) - y);
        (w > 0 && h > 0).then_some(Self::new(x, y, w, h))
    }
    /// O vuong canh `size` nam giua.
    pub fn center(&self, size: i32) -> Self {
        Self::new(self.x + (self.w - size) / 2, self.y + (self.h - size) / 2, size, size)
    }
    pub fn rect(&self) -> RECT {
        RECT { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

// ---- Phong chu ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    pub px: i32,
    pub bold: bool,
}

impl Font {
    pub fn ui(px: i32, bold: bool) -> Self {
        Self { px, bold }
    }
}

struct Measure {
    dc: HDC,
    fonts: HashMap<Font, HFONT>,
    /// Windows 10 khong co Segoe UI Variable.
    modern: bool,
}

thread_local! {
    static MEASURE: RefCell<Measure> = RefCell::new(unsafe {
        let dc = CreateCompatibleDC(None);
        let probe = make_font(16, "Segoe UI Variable Text");
        let old = SelectObject(dc, probe.into());
        let mut face = [0u16; 64];
        let len = GetTextFaceW(dc, Some(&mut face)).max(1) as usize;
        let modern = String::from_utf16_lossy(&face[..len - 1]).starts_with("Segoe UI Variable");
        SelectObject(dc, old);
        let _ = DeleteObject(probe.into());
        Measure { dc, fonts: HashMap::new(), modern }
    });
}

impl Drop for Measure {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            for font in self.fonts.values() {
                let _ = DeleteObject((*font).into());
            }
        }
    }
}

fn make_font(px: i32, face: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -px.max(1), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY, 0,
            &HSTRING::from(face),
        )
    }
}

/// Phong chu dung chung cho ca luong, song toi khi luong ket thuc.
pub fn handle(font: Font) -> HFONT {
    MEASURE.with_borrow_mut(|m| {
        // Keo cua so qua nhieu man hinh khac ti le co the sinh nhieu co chu.
        if m.fonts.len() > 48 {
            for old in m.fonts.drain().map(|(_, f)| f) {
                let _ = unsafe { DeleteObject(old.into()) };
            }
        }
        let face = match (m.modern, font.bold) {
            (true, false) => "Segoe UI Variable Text",
            (true, true) => "Segoe UI Variable Text Semibold",
            (false, false) => "Segoe UI",
            (false, true) => "Segoe UI Semibold",
        };
        *m.fonts.entry(font).or_insert_with(|| make_font(font.px, face))
    })
}

pub fn text_size(text: &str, font: Font) -> (i32, i32) {
    let handle = handle(font);
    let wide: Vec<u16> = text.encode_utf16().collect();
    MEASURE.with_borrow(|m| unsafe {
        let old = SelectObject(m.dc, handle.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(m.dc, &wide, &mut size);
        SelectObject(m.dc, old);
        (size.cx, size.cy)
    })
}

// ---- Canvas ----

pub struct Canvas {
    pub area: Area,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

/// Mau dang 0xRRGGBB kem do duc 0..=1.
#[derive(Clone, Copy)]
pub struct Ink(pub u32, pub f32);

impl From<u32> for Ink {
    fn from(color: u32) -> Self {
        Self(color, 1.0)
    }
}

impl Ink {
    fn paint(self) -> Paint<'static> {
        let [b, g, r, _] = self.0.to_le_bytes();
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        // DIB la BGRA con tiny-skia nghi la RGBA: dao do va xanh ngay tu dau thi moi phep tron van dung.
        paint.set_color(Color::from_rgba8(b, g, r, (self.1.clamp(0.0, 1.0) * 255.0).round() as u8));
        paint
    }
}

fn colorref(color: u32) -> COLORREF {
    let [b, g, r, _] = color.to_le_bytes();
    COLORREF(u32::from_le_bytes([r, g, b, 0]))
}

impl Canvas {
    pub fn new(area: Area) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: area.w.max(1),
                biHeight: -area.h.max(1),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let area = Area::new(area.x, area.y, area.w.max(1), area.h.max(1));
        unsafe {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).context("Không đủ bộ nhớ để vẽ")?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Ok(Self { area, dc, bitmap, old, bits: bits.cast() })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.area.w * self.area.h) as usize)
        }
    }

    fn skia(&mut self) -> PixmapMut<'_> {
        let (w, h) = (self.area.w as u32, self.area.h as u32);
        let pixels = self.pixels();
        let bytes = unsafe { std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), pixels.len() * 4) };
        PixmapMut::from_bytes(bytes, w, h).expect("co canvas luon hop le")
    }

    fn shift(&self) -> Transform {
        Transform::from_translate(-self.area.x as f32, -self.area.y as f32)
    }

    pub fn clear(&mut self, color: u32) {
        self.pixels().fill(0xFF00_0000 | color);
    }

    pub fn fill_area(&mut self, area: Area, color: u32) {
        let Some(cut) = area.clip(&self.area) else { return };
        let (own, stride) = (self.area, self.area.w as usize);
        let pixels = self.pixels();
        for y in cut.y..cut.bottom() {
            let start = (y - own.y) as usize * stride + (cut.x - own.x) as usize;
            pixels[start..start + cut.w as usize].fill(0xFF00_0000 | color);
        }
    }

    pub fn fill(&mut self, path: &Path, ink: impl Into<Ink>) {
        let shift = self.shift();
        self.skia().fill_path(path, &ink.into().paint(), FillRule::Winding, shift, None);
    }

    pub fn stroke(&mut self, path: &Path, ink: impl Into<Ink>, width: f32, dash: Option<(f32, f32, f32)>) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: dash.and_then(|(on, off, start)| StrokeDash::new(vec![on, off], start)),
            ..Default::default()
        };
        let stroke = if dash.is_some() { Stroke { line_cap: LineCap::Butt, ..stroke } } else { stroke };
        let shift = self.shift();
        self.skia().stroke_path(path, &ink.into().paint(), &stroke, shift, None);
    }

    /// Dat anh nho vao `area`, cat theo duong `shape`.
    pub fn image(&mut self, image: &Small, area: Area, shape: &Path) {
        let bytes = unsafe { std::slice::from_raw_parts(image.pixels.as_ptr().cast::<u8>(), image.pixels.len() * 4) };
        let Some(source) = PixmapRef::from_bytes(bytes, image.width, image.height) else { return };
        let place = Transform::from_translate(area.x as f32, area.y as f32);
        let paint = Paint {
            shader: Pattern::new(source, SpreadMode::Pad, FilterQuality::Nearest, 1.0, place),
            anti_alias: true,
            ..Default::default()
        };
        let shift = self.shift();
        self.skia().fill_path(shape, &paint, FillRule::Winding, shift, None);
    }

    pub fn text(&mut self, text: &str, area: Area, font: Font, color: u32, format: DRAW_TEXT_FORMAT) {
        if text.is_empty() || area.clip(&self.area).is_none() {
            return;
        }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = Area::new(area.x - self.area.x, area.y - self.area.y, area.w, area.h).rect();
        let handle = handle(font);
        unsafe {
            let old = SelectObject(self.dc, handle.into());
            SetTextColor(self.dc, colorref(color));
            DrawTextW(self.dc, &mut wide, &mut rect, format);
            SelectObject(self.dc, old);
        }
    }

    pub fn copy_to(&self, target: HDC) {
        let a = self.area;
        let _ = unsafe { BitBlt(target, a.x, a.y, a.w, a.h, Some(self.dc), 0, 0, SRCCOPY) };
    }

}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

// ---- Duong net ----

pub fn circle(x: f32, y: f32, radius: f32) -> Path {
    PathBuilder::from_circle(x, y, radius.max(0.1)).expect("ban kinh duong")
}

pub fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Path {
    let (w, h) = (w.max(0.1), h.max(0.1));
    let r = radius.min(w / 2.0).min(h / 2.0);
    if r <= 0.0 {
        return PathBuilder::from_rect(SkiaRect::from_xywh(x, y, w, h).expect("kich thuoc duong"));
    }
    let (right, bottom, k) = (x + w, y + h, r * 0.447_715);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(right - r, y);
    p.cubic_to(right - k, y, right, y + k, right, y + r);
    p.line_to(right, bottom - r);
    p.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
    p.line_to(x + r, bottom);
    p.cubic_to(x + k, bottom, x, bottom - k, x, bottom - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish().expect("duong khong rong")
}

/// Dau cua iFindfont: chu F net deu.
pub fn draw_logo(canvas: &mut Canvas, area: Area, ink: u32) {
    let k = area.w as f32 / 24.0;
    let (x, y) = (area.x as f32, area.y as f32);
    for (left, top, w, h) in [(6.5, 4.0, 3.6, 16.0), (6.5, 4.0, 12.0, 3.6), (6.5, 10.6, 9.6, 3.4)] {
        canvas.fill(&rounded(x + left * k, y + top * k, w * k, h * k, 0.8 * k), ink);
    }
}

// ---- Icon ----

/// Khung 24x24. Cu phap SVG rut gon, them `O x y r` la hinh tron.
const ICONS: [(&str, &str); 14] = [
    ("scan", "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M12 9v6M9 12h6"),
    ("image", "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"),
    ("paste", "M8 4H5v17h14V4h-3M8 2.5h8v4H8z"),
    ("folder", "M3 6h6l2 2h10v11H3z"),
    ("copy", "M9 9h11v11H9zM5 15H4V4h11v1"),
    ("plus", "M12 5v14M5 12h14"),
    ("down", "M7 10l5 5 5-5"),
    ("check", "M5 13l4 4L19 7"),
    ("download", "M12 4v11M7 10l5 5 5-5M4 20h16"),
    ("screen", "M3 5h18v11H3zM8 20h8M12 16v4"),
    ("globe", "O12 12 9M3 12h18M12 3C7 8 7 16 12 21C17 16 17 8 12 3"),
    ("more", "O5 12 1O12 12 1O19 12 1"),
    ("warn", "O12 12 9M12 7v6M12 16.4v.4"),
    ("search", "O11 11 7M20 20l-4-4"),
];

pub fn icon(name: &str, area: Area) -> Option<Path> {
    let scale = area.w as f32 / 24.0;
    let (ox, oy) = (area.x as f32, area.y as f32);
    let mut path = PathBuilder::new();
    let data = ICONS.iter().find(|(n, _)| *n == name)?.1;
    let (mut x, mut y, mut command) = (0.0, 0.0, 'M');
    let mut numbers = Numbers(data);
    let at = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    loop {
        if let Some(letter) = numbers.command() {
            command = letter;
            if letter == 'z' {
                path.close();
                continue;
            }
        }
        let Some(first) = numbers.next() else { break };
        let mut more = || numbers.next().unwrap_or(0.0);
        match command {
            'O' => {
                let ((cx, cy), radius) = (at(first, more()), more() * scale);
                path.push_circle(cx, cy, radius);
                continue;
            }
            'C' => {
                let (a, b) = (at(first, more()), at(more(), more()));
                (x, y) = (more(), more());
                let end = at(x, y);
                path.cubic_to(a.0, a.1, b.0, b.1, end.0, end.1);
                continue;
            }
            'H' => x = first,
            'h' => x += first,
            'V' => y = first,
            'v' => y += first,
            'l' => (x, y) = (x + first, y + more()),
            _ => (x, y) = (first, more()),
        }
        let point = at(x, y);
        if command == 'M' { path.move_to(point.0, point.1) } else { path.line_to(point.0, point.1) }
    }
    path.finish()
}

struct Numbers<'a>(&'a str);

impl Numbers<'_> {
    fn command(&mut self) -> Option<char> {
        self.0 = self.0.trim_start();
        let letter = self.0.chars().next().filter(|c| c.is_ascii_alphabetic())?;
        self.0 = &self.0[1..];
        Some(letter)
    }
}

impl Iterator for Numbers<'_> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.0 = self.0.trim_start();
        let end = self.0.char_indices().skip(1).find(|(_, c)| !c.is_ascii_digit() && *c != '.').map_or(self.0.len(), |(i, _)| i);
        let value = self.0.get(..end)?.parse().ok()?;
        self.0 = &self.0[end..];
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chu_rong_khong_lam_sap() {
        let font = Font::ui(14, false);
        let area = Area::new(0, 0, 40, 20);
        let mut canvas = Canvas::new(area).unwrap();
        canvas.clear(0xFFFFFF);
        canvas.text("", area, font, 0, DRAW_TEXT_FORMAT(0));
        assert!(canvas.pixels().iter().all(|p| *p == 0xFFFF_FFFF));
        assert_eq!(text_size("", font).0, 0);
    }

    #[test]
    fn moi_icon_deu_doc_duoc_va_nam_trong_khung() {
        for name in ICONS.iter().map(|(n, _)| *n) {
            let path = icon(name, Area::new(100, 50, 24, 24)).unwrap_or_else(|| panic!("icon {name}"));
            let b = path.bounds();
            assert!(b.left() >= 101.0 && b.top() >= 51.0 && b.right() <= 123.0 && b.bottom() <= 73.0, "{name}: {b:?}");
        }
        assert!(icon("khong_co", Area::new(0, 0, 24, 24)).is_none());
    }

    #[test]
    fn mau_ve_ra_dung_thu_tu_byte() {
        let mut canvas = Canvas::new(Area::new(100, 200, 20, 20)).unwrap();
        canvas.clear(0xFFFFFF);
        canvas.fill(&rounded(105.0, 205.0, 10.0, 10.0, 0.0), 0xE11D48);
        let pixels = canvas.pixels();
        assert_eq!(pixels[10 * 20 + 10] & 0xFF_FFFF, 0xE11D48);
        assert_eq!(pixels[0] & 0xFF_FFFF, 0xFFFFFF);
    }
}
