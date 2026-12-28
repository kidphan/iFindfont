//! Khung ben trai: ca buc anh, cac dong chu tim thay va vung nguoi dung tu khoanh.

use crate::canvas::{Area, Canvas, Small, rounded};
use crate::ocr::Line;
use crate::ui::{Scale, color::*};
use ifindfont_core::photo::{Photo, Region, resize_rgb};
use std::sync::Arc;

pub struct View {
    pub photo: Arc<Photo>,
    pub lines: Vec<Line>,
    pub chosen: Option<usize>,
    /// Vung tu khoanh, dung thay cho dong chu.
    pub own: Option<Region>,
    pub hover: Option<usize>,
    drag: Option<((i32, i32), (i32, i32))>,
    pub place: Area,
    small: Option<Small>,
}

/// Viec can lam sau mot cu nha chuot.
pub enum Picked {
    Line(usize),
    Region(Region),
}

impl View {
    pub fn new(photo: Arc<Photo>) -> Self {
        Self { photo, lines: Vec::new(), chosen: None, own: None, hover: None, drag: None, place: Area::default(), small: None }
    }

    /// Thay bang ban da xoay thang cua cung buc anh.
    pub fn turn(&mut self, photo: Arc<Photo>, lines: Vec<Line>) {
        *self = Self { own: self.own, ..Self::new(photo) };
        self.lines = lines;
    }

    /// Dat anh vua khung. Anh nho chi phong toi da 2 lan, to hon nua chi thay nhoe.
    pub fn fit(&mut self, well: Area, s: Scale) {
        let inside = well.grow(-s.px(20.0));
        let (w, h) = (self.photo.width as f32, self.photo.height as f32);
        let scale = (inside.w as f32 / w).min(inside.h as f32 / h).min(2.0 * s.0).max(0.001);
        let (w, h) = (((w * scale) as i32).max(1), ((h * scale) as i32).max(1));
        let place = Area::new(well.x + (well.w - w) / 2, well.y + (well.h - h) / 2, w, h);
        if self.small.is_none() || (place.w, place.h) != (self.place.w, self.place.h) {
            let from = (self.photo.width, self.photo.height);
            self.small = resize_rgb(&self.photo.rgb, from, (w as usize, h as usize)).ok().map(|rgb| Small {
                width: w as u32,
                height: h as u32,
                pixels: rgb.as_chunks::<3>().0.iter().map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect(),
            });
        }
        self.place = place;
    }

    fn scale(&self) -> f32 {
        self.place.w as f32 / self.photo.width as f32
    }

    fn on_window(&self, r: Region) -> Area {
        let k = self.scale();
        let at = |v: i32| (v as f32 * k).round() as i32;
        Area::new(self.place.x + at(r.x), self.place.y + at(r.y), at(r.w).max(4), at(r.h).max(4))
    }

    fn on_photo(&self, a: Area) -> Region {
        let k = 1.0 / self.scale();
        let at = |v: i32| (v as f32 * k).round() as i32;
        Region { x: at(a.x - self.place.x), y: at(a.y - self.place.y), w: at(a.w), h: at(a.h) }.clip(&self.photo)
    }

    fn line_at(&self, x: i32, y: i32) -> Option<usize> {
        // Dong nho nam trong dong lon thi uu tien dong nho.
        (0..self.lines.len()).filter(|i| self.on_window(self.lines[*i].region).has(x, y)).min_by_key(|i| self.lines[*i].region.h)
    }

    pub fn press(&mut self, x: i32, y: i32) -> bool {
        let inside = self.place.has(x, y);
        self.drag = inside.then_some(((x, y), (x, y)));
        inside
    }

    /// True neu can ve lai.
    pub fn point(&mut self, x: i32, y: i32) -> bool {
        if let Some((_, now)) = &mut self.drag {
            let p = self.place;
            return std::mem::replace(now, (x.clamp(p.x, p.right()), y.clamp(p.y, p.bottom()))) != (x, y);
        }
        let hover = self.line_at(x, y);
        std::mem::replace(&mut self.hover, hover) != hover
    }

    fn dragged(&self) -> Option<Area> {
        let ((x0, y0), (x1, y1)) = self.drag?;
        Some(Area::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()))
    }

    pub fn release(&mut self, s: Scale) -> Option<Picked> {
        let area = self.dragged()?;
        let (start, _) = self.drag.take()?;
        if area.w < s.px(6.0) && area.h < s.px(6.0) {
            return self.line_at(start.0, start.1).map(Picked::Line);
        }
        let region = self.on_photo(area);
        (region.w >= 8 && region.h >= 6).then_some(Picked::Region(region))
    }

    pub fn cancel(&mut self) {
        self.drag = None;
    }

    pub fn paint(&self, canvas: &mut Canvas, s: Scale) {
        if let Some(small) = &self.small {
            let p = self.place;
            canvas.image(small, p, &rounded(p.x as f32, p.y as f32, p.w as f32, p.h as f32, 0.0));
        }
        let frame = |a: Area, grow: f32, radius: f32| {
            let g = grow * s.0;
            rounded(a.x as f32 - g, a.y as f32 - g, a.w as f32 + g * 2.0, a.h as f32 + g * 2.0, radius * s.0)
        };
        let solid = |canvas: &mut Canvas, a: Area| {
            canvas.stroke(&frame(a, 2.0, 6.0), SURFACE, 2.0 * s.0, None);
            canvas.stroke(&frame(a, 0.0, 4.0), PRIMARY, 2.0 * s.0, None);
        };
        for (i, line) in self.lines.iter().enumerate() {
            let area = self.on_window(line.region);
            if self.chosen == Some(i) && self.own.is_none() {
                solid(canvas, area);
            } else {
                let hot = self.hover == Some(i) && self.drag.is_none();
                // Hai lop sang toi: khung net dut van thay ro tren ca nen trang lan nen dam.
                let dash = Some((4.0 * s.0, 3.0 * s.0, 0.0));
                canvas.stroke(&frame(area, 0.0, 4.0), crate::canvas::Ink(SURFACE, 0.7), 1.5 * s.0, None);
                canvas.stroke(&frame(area, 0.0, 4.0), if hot { PRIMARY } else { 0x55555B }, 1.5 * s.0, dash);
            }
        }
        if let Some(area) = self.dragged().filter(|a| a.w > 2 || a.h > 2) {
            solid(canvas, area);
        } else if let Some(own) = self.own {
            solid(canvas, self.on_window(own));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khoanh_va_bam_ra_dung_vung_anh() {
        let photo = Arc::new(Photo { width: 1000, height: 500, rgb: vec![0; 1_500_000] });
        let mut view = View::new(photo);
        view.fit(Area::new(0, 56, 440, 400), Scale(1.0));
        assert_eq!(view.place, Area::new(20, 156, 400, 200));
        view.lines = vec![Line { text: "A".into(), region: Region { x: 100, y: 100, w: 500, h: 100 } }];
        assert!(view.press(100, 210));
        assert!(matches!(view.release(Scale(1.0)), Some(Picked::Line(0))));
        view.press(60, 176);
        view.point(9999, 236);
        match view.release(Scale(1.0)) {
            Some(Picked::Region(r)) => assert_eq!(r, Region { x: 100, y: 50, w: 900, h: 150 }),
            _ => panic!("phai ra vung khoanh"),
        }
        assert!(!view.press(5, 5));
        view.press(30, 340);
        assert!(view.release(Scale(1.0)).is_none(), "bam cho trong thi khong lam gi");
    }
}
