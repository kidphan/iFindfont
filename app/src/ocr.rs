//! Tim cac dong chu trong anh bang OCR co san cua Windows. Chay ngay tren may, khong gui anh di dau.

use anyhow::{Context, Result};
use ifindfont_core::photo::{Photo, Region, resize_rgb};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub region: Region,
}

/// Chu nghieng it hon chung nay do thi khoi xoay anh.
const TILTED: f32 = 1.0;
/// OCR tu nhan ra goc nghieng nho. Khong thay chu nao thi thu xoay san cac goc nay.
const PROBES: [f32; 4] = [-15.0, 15.0, -30.0, 30.0];
/// Anh thu goc chi can co nay.
const PROBE_SIDE: usize = 1400;

/// Cac dong chu, tu tren xuong. Chu chup nghieng thi tra kem buc anh da xoay thang, khung chu tinh theo anh do.
pub fn read(photo: &Photo) -> Result<(Vec<Line>, Option<Photo>)> {
    let (lines, tilt) = look(photo)?;
    let Some(angle) = tilt else { return Ok((lines, None)) };
    let straight = photo.straighten(angle);
    let after = scan(&straight)?.0;
    // Dang doc duoc chu ma xoay xong lai khong thay gi nghia la goc sai: giu anh goc.
    Ok(if after.is_empty() && !lines.is_empty() { (after, None) } else { (after, Some(straight)) })
}

/// Cac dong chu va goc nghieng, neu dang ke. Co goc thi khung chu khong con khop voi `photo`.
pub fn look(photo: &Photo) -> Result<(Vec<Line>, Option<f32>)> {
    let (lines, angle) = scan(photo)?;
    let tilt = known_tilt(photo, &lines, angle);
    Ok((lines, tilt))
}

fn known_tilt(photo: &Photo, lines: &[Line], angle: f32) -> Option<f32> {
    let angle = match main_line(lines) {
        None => probe(photo).or_else(|| Some(photo.blind_tilt())),
        Some(_) if angle.abs() < TILTED => None,
        Some(best) => Some(photo.measure_tilt(lines[best].region, angle)),
    };
    angle.filter(|angle| angle.abs() >= TILTED)
}

/// Chu nghieng nhieu: thu tung goc, chi tin khi doc ra han may dong, vi chu viet tay thang hang cung hay bi doc bua thanh vai chu.
fn probe(photo: &Photo) -> Option<f32> {
    let side = photo.width.max(photo.height);
    let small = (side > PROBE_SIDE).then(|| {
        let to = ((photo.width * PROBE_SIDE / side).max(1), (photo.height * PROBE_SIDE / side).max(1));
        resize_rgb(&photo.rgb, (photo.width, photo.height), to).map(|rgb| Photo { width: to.0, height: to.1, rgb })
    });
    let small = small.transpose().ok()?;
    let photo = small.as_ref().unwrap_or(photo);
    let tries = PROBES.iter().filter_map(|turn| {
        let (lines, rest) = scan(&photo.straighten(*turn)).ok()?;
        let letters: usize = lines.iter().map(|l| l.text.chars().filter(|c| c.is_alphabetic()).count()).sum();
        (lines.len() >= 2 && letters >= 12).then_some((letters, turn + rest))
    });
    tries.max_by_key(|t| t.0).map(|t| t.1)
}

/// Cac dong chu va goc nghieng theo chieu kim dong ho. Khi chu nghieng, OCR tra khung chu theo anh da xoay thang.
fn scan(photo: &Photo) -> Result<(Vec<Line>, f32)> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().context("Windows chưa có bộ đọc chữ")?;
    let limit = OcrEngine::MaxImageDimension()? as f32;
    let (w, h) = (photo.width as f32, photo.height as f32);
    // OCR doc chu nho rat kem: anh cat tu man hinh phai phong to truoc.
    let zoom = if h < 120.0 { 3.0 } else if w.max(h) < 1400.0 { 2.0 } else { 1.0f32 };
    let zoom = zoom.min(limit / w.max(h));
    // Anh qua thap thi OCR tu choi, nen dem them nen o duoi.
    let to = (((w * zoom) as usize).max(1), ((h * zoom) as usize).max(1));
    let rgb = if zoom == 1.0 { photo.rgb.clone() } else { resize_rgb(&photo.rgb, (photo.width, photo.height), to)? };
    let (full_w, full_h) = (to.0.max(64), to.1.max(64));
    let mut pixels = Vec::with_capacity(full_w * full_h * 4);
    let paper = [rgb[2], rgb[1], rgb[0], 255];
    for y in 0..full_h {
        let row = if y < to.1 { &rgb[y * to.0 * 3..][..to.0 * 3] } else { &[] };
        row.as_chunks::<3>().0.iter().for_each(|p| pixels.extend([p[2], p[1], p[0], 255]));
        (row.len() / 3..full_w).for_each(|_| pixels.extend(paper));
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(&pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, full_w as i32, full_h as i32)?;
    drop(pixels);
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    let angle = found.TextAngle().and_then(|angle| angle.Value()).unwrap_or(0.0) as f32;
    let mut lines = Vec::new();
    for line in found.Lines()? {
        let text = line.Text()?.to_string();
        let mut area: Option<(f32, f32, f32, f32)> = None;
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            let (x1, y1) = (r.X + r.Width, r.Y + r.Height);
            area = Some(area.map_or((r.X, r.Y, x1, y1), |a| (a.0.min(r.X), a.1.min(r.Y), a.2.max(x1), a.3.max(y1))));
        }
        let Some((x0, y0, x1, y1)) = area else { continue };
        if !looks_like_text(&text) {
            continue;
        }
        // Khung cua OCR om sat than chu, hay cat mat dau: noi rong ra mot chut.
        let height = y1 - y0;
        let (side, up, down) = (height * 0.18, height * 0.28, height * 0.2);
        let region = Region {
            x: ((x0 - side) / zoom) as i32,
            y: ((y0 - up) / zoom) as i32,
            w: ((x1 - x0 + side * 2.0) / zoom).ceil() as i32,
            h: ((height + up + down) / zoom).ceil() as i32,
        };
        lines.push(Line { text, region: region.clip(photo) });
    }
    lines.sort_by_key(|l| (l.region.y, l.region.x));
    Ok((lines, angle))
}

/// Cham tron, hoa tiet hay bi doc thanh "00o": khong phai chu.
fn looks_like_text(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
    letters.len() >= 2 && letters.iter().any(|c| !"oO0Qe".contains(*c))
}

/// Dong nen tim truoc: chu to nhat thuong la chu nguoi ta muon hoi.
pub fn main_line(lines: &[Line]) -> Option<usize> {
    let weight = |l: &Line| l.region.h as f32 * (l.text.chars().count().min(12) as f32).sqrt();
    (0..lines.len()).max_by(|a, b| weight(&lines[*a]).total_cmp(&weight(&lines[*b])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bo_hoa_tiet_tron_giu_chu() {
        assert!(["Sale", "99", "Quê", "2k"].iter().all(|t| looks_like_text(t)));
        assert!(["0oo", "•", "O0", "- a"].iter().all(|t| !looks_like_text(t)));
    }

    #[test]
    fn chon_dong_to_nhat() {
        let line = |text: &str, h| Line { text: text.into(), region: Region { x: 0, y: 0, w: 100, h } };
        assert_eq!(main_line(&[line("Địa chỉ 12 Hàng Bông", 12), line("Trà Sữa", 40), line("A1", 44)]), Some(1));
        assert_eq!(main_line(&[]), None);
    }
}
