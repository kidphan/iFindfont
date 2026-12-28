//! Anh dau vao va viec tach muc chu khoi nen.

use crate::glyph::Bitmap;
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::io::Cursor;
use std::path::Path;

pub const EXTENSIONS: [&str; 8] = ["jpg", "jpeg", "jfif", "png", "webp", "bmp", "tif", "tiff"];
/// Khong co OCR lam chung thi goc nghieng phai ro hon.
const BLIND: f32 = 1.8;
/// Chu tren nen tron chi chiem it dien tich. Nhieu hon the la anh chup canh, nguoi: khong xoay.
const PLAIN: f32 = 0.18;
/// Canh dai toi da giu lai. Du net de doc chu nho ma khong ton RAM.
const MAX_SIDE: usize = 3200;

#[derive(Clone, Debug, Default)]
pub struct Photo {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// Vung chu trong anh, don vi diem anh cua `Photo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Region {
    pub fn clip(self, photo: &Photo) -> Self {
        let (x, y) = (self.x.clamp(0, photo.width as i32), self.y.clamp(0, photo.height as i32));
        let (right, bottom) = ((self.x + self.w).clamp(x, photo.width as i32), (self.y + self.h).clamp(y, photo.height as i32));
        Self { x, y, w: right - x, h: bottom - y }
    }
    pub fn grow(self, by: i32) -> Self {
        Self { x: self.x - by, y: self.y - by, w: self.w + by * 2, h: self.h + by * 2 }
    }
}

pub fn resize_rgb(rgb: &[u8], from: (usize, usize), to: (usize, usize)) -> Result<Vec<u8>> {
    if from.0 * from.1 == 0 || to.0 * to.1 == 0 || rgb.len() != from.0 * from.1 * 3 {
        bail!("Ảnh rỗng hoặc sai kích thước");
    }
    // Lam tung chieu mot: moi diem ra la tong co trong so cua vai diem vao lien nhau.
    let (columns, rows) = (weights(from.0, to.0), weights(from.1, to.1));
    let mut wide = vec![0f32; to.0 * from.1 * 3];
    wide.par_chunks_exact_mut(to.0 * 3).zip(rgb.par_chunks_exact(from.0 * 3)).for_each(|(out, row)| {
        for (out, (start, parts)) in out.as_chunks_mut::<3>().0.iter_mut().zip(&columns) {
            for (pixel, weight) in row.as_chunks::<3>().0[*start..].iter().zip(parts) {
                (0..3).for_each(|c| out[c] += pixel[c] as f32 * weight);
            }
        }
    });
    let mut out = vec![0u8; to.0 * to.1 * 3];
    out.par_chunks_exact_mut(to.0 * 3).zip(&rows).for_each_init(
        || vec![0f32; to.0 * 3],
        |sum, (out, (start, parts))| {
            sum.fill(0.0);
            for (row, weight) in wide.chunks_exact(to.0 * 3).skip(*start).zip(parts) {
                sum.iter_mut().zip(row).for_each(|(sum, v)| *sum += v * weight);
            }
            out.iter_mut().zip(sum).for_each(|(out, v)| *out = (*v + 0.5) as u8);
        },
    );
    Ok(out)
}

/// Bo loc tam giac: phong to thi noi suy thang, thu nho thi lay trung binh ca vung nen khong rang cua.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    (0..to)
        .map(|at| {
            let center = (at as f32 + 0.5) * ratio - 0.5;
            let start = (center - reach).ceil().max(0.0) as usize;
            let end = ((center + reach).floor() as usize).min(from - 1);
            let mut parts: Vec<f32> = (start..=end).map(|p| (1.0 - (p as f32 - center).abs() / reach).max(0.0)).collect();
            let total: f32 = parts.iter().sum();
            parts.iter_mut().for_each(|w| *w /= total);
            (start, parts)
        })
        .collect()
}

impl Photo {
    pub fn open(path: &Path) -> Result<Self> {
        Self::decode(std::fs::read(path).context("Không đọc được file ảnh")?)
    }

    pub fn decode(bytes: Vec<u8>) -> Result<Self> {
        let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(1 << 30);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().context("File này không phải ảnh JPG, PNG, WebP, BMP hay TIFF")?;
        let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let mut picture = DynamicImage::from_decoder(decoder).context("Ảnh bị hỏng hoặc quá lớn")?;
        picture.apply_orientation(turn);
        // Phan trong suot xem nhu giay trang.
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let rgb = if picture.color().has_alpha() {
            let rgba = picture.into_rgba8().into_raw();
            // Chu trang tren nen trong suot se mat neu dat len giay trang.
            let (mut light, mut ink) = (0u64, 0u64);
            for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
                light += (p[0] as u64 + p[1] as u64 + p[2] as u64) / 3;
                ink += 1;
            }
            let paper = if ink > 0 && ink < (width * height) as u64 && light / ink > 200 { 40u32 } else { 255 };
            rgba.as_chunks::<4>().0.iter().flat_map(|p| {
                let a = p[3] as u32;
                [p[0], p[1], p[2]].map(|c| ((c as u32 * a + paper * (255 - a) + 127) / 255) as u8)
            }).collect()
        } else {
            picture.into_rgb8().into_raw()
        };
        Self { width, height, rgb }.limited()
    }

    /// Diem anh kieu Windows 0xAARRGGBB, bo qua do trong suot.
    pub fn from_bgra(width: usize, height: usize, pixels: &[u32]) -> Result<Self> {
        ensure!(width > 0 && height > 0 && pixels.len() >= width * height, "Ảnh trống");
        let rgb = pixels[..width * height].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        Self { width, height, rgb }.limited()
    }

    fn limited(self) -> Result<Self> {
        ensure!(self.width > 0 && self.height > 0, "Ảnh trống");
        let side = self.width.max(self.height);
        if side <= MAX_SIDE {
            return Ok(self);
        }
        let fit = |v: usize| (v * MAX_SIDE / side).max(1);
        let to = (fit(self.width), fit(self.height));
        Ok(Self { width: to.0, height: to.1, rgb: resize_rgb(&self.rgb, (self.width, self.height), to)? })
    }

    pub fn whole(&self) -> Region {
        Region { x: 0, y: 0, w: self.width as i32, h: self.height as i32 }
    }

    pub fn crop(&self, region: Region) -> Self {
        let r = region.clip(self);
        let rgb = (r.y..r.y + r.h).flat_map(|y| self.row(y as usize, r.x as usize, r.w as usize)).copied().collect();
        Self { width: r.w as usize, height: r.h as usize, rgb }
    }

    /// Xoay thang buc anh co chu nghieng `angle` do theo chieu kim dong ho. Goc trong lap bang mau vien anh.
    pub fn straighten(&self, angle: f32) -> Self {
        let (w, h) = (self.width, self.height);
        let ((sin, cos), to) = (angle.to_radians().sin_cos(), self.straight_size(angle));
        let edge = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1]));
        let pixels = self.rgb.as_chunks::<3>().0;
        let paper = median(edge.map(|at| pixels[at]).collect());
        let at = |x: isize, y: isize| {
            let inside = x >= 0 && y >= 0 && x < w as isize && y < h as isize;
            if inside { pixels[y as usize * w + x as usize].map(|v| v as f32) } else { paper }
        };
        let mut rgb = vec![0u8; to.0 * to.1 * 3];
        rgb.par_chunks_exact_mut(to.0 * 3).enumerate().for_each(|(row, out)| {
            let y = row as f32 + 0.5 - to.1 as f32 / 2.0;
            for (column, out) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let x = column as f32 + 0.5 - to.0 as f32 / 2.0;
                let (from_x, from_y) = (x * cos - y * sin + w as f32 / 2.0 - 0.5, x * sin + y * cos + h as f32 / 2.0 - 0.5);
                let (left, top) = (from_x.floor(), from_y.floor());
                let (part_x, part_y) = (from_x - left, from_y - top);
                let (left, top) = (left as isize, top as isize);
                let near = [at(left, top), at(left + 1, top), at(left, top + 1), at(left + 1, top + 1)];
                *out = [0, 1, 2].map(|c| {
                    let (up, down) = (near[0][c] + (near[1][c] - near[0][c]) * part_x, near[2][c] + (near[3][c] - near[2][c]) * part_x);
                    (up + (down - up) * part_y + 0.5) as u8
                });
            }
        });
        Self { width: to.0, height: to.1, rgb }
    }

    fn straight_size(&self, angle: f32) -> (usize, usize) {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (w, h) = (self.width as f32, self.height as f32);
        ((w * cos.abs() + h * sin.abs()).ceil() as usize, (w * sin.abs() + h * cos.abs()).ceil() as usize)
    }

    /// Vung `region` cua anh nay nam o dau trong anh da xoay thang.
    pub fn straight_region(&self, region: Region, angle: f32) -> Region {
        self.turn_region(region, self.straight_size(angle), -angle)
    }

    /// Do lai goc nghieng cua mot dong bang chinh net muc, vi OCR hay bao nghieng cho chu ngan von thang.
    /// `line` la khung dong chu trong anh cung co da xoay thang quanh tam theo goc `guess`.
    pub fn measure_tilt(&self, line: Region, guess: f32) -> f32 {
        let area = self.turn_region(line, (self.width, self.height), guess);
        self.ink(area).map_or(0.0, |ink| ink.tilt(guess.min(0.0) - 2.0, guess.max(0.0) + 2.0, 1.15))
    }

    /// Goc nghieng cua ca buc anh khi OCR khong thay chu nao: thuong la mot dong chu viet tay tren nen tron.
    pub fn blind_tilt(&self) -> f32 {
        self.plain_ink().map_or(0.0, |ink| ink.tilt(-16.0, 16.0, BLIND))
    }

    /// Muc cua ca buc anh, neu day la chu tren nen tron chu khong phai anh chup canh.
    pub fn plain_ink(&self) -> Option<Bitmap> {
        let ink = self.ink(self.whole()).ok()?;
        let share = ink.px.iter().filter(|v| **v > 0.5).count() as f32 / ink.px.len() as f32;
        (share <= PLAIN).then_some(ink)
    }

    /// Xoay khung quanh tam anh roi lay khung thang bao ngoai, `to` la co anh dich.
    fn turn_region(&self, region: Region, to: (usize, usize), angle: f32) -> Region {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (w, h) = (region.w as f32, region.h as f32);
        let (x, y) = (region.x as f32 + (w - self.width as f32) / 2.0, region.y as f32 + (h - self.height as f32) / 2.0);
        let (x, y) = (x * cos - y * sin + to.0 as f32 / 2.0, x * sin + y * cos + to.1 as f32 / 2.0);
        let (w, h) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
        Region { x: (x - w / 2.0) as i32, y: (y - h / 2.0) as i32, w: w.ceil() as i32, h: h.ceil() as i32 }
    }

    fn row(&self, y: usize, x: usize, w: usize) -> &[u8] {
        &self.rgb[(y * self.width + x) * 3..][..w * 3]
    }

    /// Muc cua chu trong vung khoanh: 0 la nen, 1 la muc. Mau nen lay o vien vung, nen chu mau gi cung duoc.
    pub fn ink(&self, region: Region) -> Result<Bitmap> {
        let crop = self.crop(region);
        let (w, h) = (crop.width, crop.height);
        if w < 8 || h < 6 {
            bail!("Vùng khoanh quá nhỏ");
        }
        let pixels = crop.rgb.as_chunks::<3>().0;
        let edge = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1]));
        let paper = median(edge.map(|at| pixels[at]).collect());
        let far = |p: &[u8; 3]| (0..3).map(|c| (p[c] as f32 - paper[c]).powi(2)).sum::<f32>().sqrt();
        let distance: Vec<f32> = pixels.iter().map(far).collect();
        let cut = otsu(&distance);
        let mut inked: Vec<(f32, usize)> = distance.iter().enumerate().filter(|(_, d)| **d > cut).map(|(at, d)| (*d, at)).collect();
        if inked.len() < 12 || cut < 6.0 {
            bail!("Không thấy chữ nổi trên nền");
        }
        // Mau muc lay o nua dam nhat: ria chu bi nhoe pha mau nen.
        let half = inked.len() / 2;
        inked.select_nth_unstable_by(half, |a, b| a.0.total_cmp(&b.0));
        let ink = median(inked[half..].iter().map(|(_, at)| pixels[*at]).collect());
        let axis = [0, 1, 2].map(|c| ink[c] - paper[c]);
        let length = axis.iter().map(|v| v * v).sum::<f32>().max(1.0);
        let px = pixels.iter().map(|p| ((0..3).map(|c| (p[c] as f32 - paper[c]) * axis[c]).sum::<f32>() / length).clamp(0.0, 1.0)).collect();
        Ok(Bitmap { w, h, px })
    }
}

fn median(pixels: Vec<[u8; 3]>) -> [f32; 3] {
    [0, 1, 2].map(|c| {
        let mut one: Vec<u8> = pixels.iter().map(|p| p[c]).collect();
        let middle = one.len() / 2;
        *one.select_nth_unstable(middle).1 as f32
    })
}

/// Nguong chia hai nhom ro nhat.
fn otsu(values: &[f32]) -> f32 {
    const BINS: usize = 256;
    let top = values.iter().copied().fold(1.0, f32::max);
    let mut count = [0f64; BINS];
    for v in values {
        count[((v / top * (BINS - 1) as f32) as usize).min(BINS - 1)] += 1.0;
    }
    let total: f64 = values.len() as f64;
    let sum: f64 = count.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    // Hai mau phang thi ca khoang giua deu tot nhu nhau: lay giua khoang.
    let (mut below, mut below_sum, mut best, mut cut, mut last) = (0.0, 0.0, -1.0, 0, 0);
    for (i, c) in count.iter().enumerate() {
        below += c;
        below_sum += i as f64 * c;
        if below == 0.0 || below == total {
            continue;
        }
        let gap = below_sum / below - (sum - below_sum) / (total - below);
        let spread = below * (total - below) * gap * gap;
        if spread > best * 1.000001 {
            (best, cut, last) = (spread, i, i);
        } else if spread >= best * 0.999999 {
            last = i;
        }
    }
    ((cut + last) as f32 / 2.0 + 0.5) / (BINS - 1) as f32 * top
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(paper: [u8; 3], ink: [u8; 3]) -> Photo {
        let mut photo = Photo { width: 40, height: 20, rgb: paper.repeat(800) };
        for y in 5..15 {
            for x in 10..20 {
                photo.rgb[(y * 40 + x) * 3..][..3].copy_from_slice(&ink);
            }
        }
        photo
    }

    #[test]
    fn tach_muc_voi_moi_cap_mau() {
        // Do va xanh la cung do sang: chi nhin den trang thi khong tach duoc.
        for (paper, ink) in [([255, 255, 255], [0, 0, 0]), ([20, 70, 140], [255, 255, 255]), ([200, 60, 50], [50, 137, 50])] {
            let photo = card(paper, ink);
            let soft = photo.ink(photo.whole()).unwrap();
            assert!(soft.px[10 * 40 + 15] > 0.95 && soft.px[0] < 0.05, "{paper:?} {ink:?}");
        }
    }

    #[test]
    fn nen_tron_thi_bao_loi() {
        let photo = card([90, 90, 90], [91, 90, 90]);
        assert!(photo.ink(photo.whole()).is_err());
        assert!(photo.ink(Region { x: 0, y: 0, w: 3, h: 3 }).is_err());
    }

    #[test]
    fn vung_khoanh_luon_nam_trong_anh() {
        let photo = card([0; 3], [255; 3]);
        assert_eq!(Region { x: -5, y: 10, w: 100, h: 100 }.clip(&photo), Region { x: 0, y: 10, w: 40, h: 10 });
        assert_eq!(photo.crop(Region { x: 100, y: 0, w: 9, h: 9 }).rgb.len(), 0);
    }

    #[test]
    fn anh_lon_duoc_thu_nho() {
        let photo = Photo::from_bgra(6400, 10, &vec![0xFF11_2233; 64000]).unwrap();
        assert_eq!((photo.width, photo.height, photo.rgb[0]), (3200, 5, 0x11));
    }

    #[test]
    fn doi_co_anh_giu_mau_va_vi_tri() {
        // Nua trai do, nua phai xanh.
        let rgb: Vec<u8> = (0..60 * 40).flat_map(|i| if i % 60 < 30 { [200, 10, 0] } else { [0, 10, 200] }).collect();
        for to in [(20, 10), (150, 90), (60, 40), (1, 1), (7, 200)] {
            let out = resize_rgb(&rgb, (60, 40), to).unwrap();
            assert_eq!(out.len(), to.0 * to.1 * 3);
            assert!(out.as_chunks::<3>().0.iter().all(|p| p[1] == 10 && p[0].abs_diff(200 - p[2]) <= 1), "{to:?}");
            if to.0 > 2 {
                assert_eq!((&out[..3], &out[out.len() - 3..]), (&[200, 10, 0][..], &[0, 10, 200][..]));
            }
        }
        assert!(resize_rgb(&rgb, (60, 40), (0, 5)).is_err() && resize_rgb(&rgb, (61, 40), (5, 5)).is_err());
        let start = std::time::Instant::now();
        resize_rgb(&vec![90; 6000 * 4000 * 3], (6000, 4000), (3200, 2133)).unwrap();
        println!("24 MP: {:?}", start.elapsed());
    }
}
