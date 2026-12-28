//! Khoanh chu ngay tren man hinh: phu mot tam anh chup len moi man hinh roi cho keo chuot.

use crate::canvas::Area;
use crate::ui::{self, Scale, Window, color::*};
use crate::win;
use anyhow::Result;
use ifindfont_core::photo::Photo;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

type Then = Box<dyn FnOnce(Option<Photo>)>;

struct Capture {
    area: Area,
    pixels: Vec<u32>,
    drag: Cell<Option<((i32, i32), (i32, i32))>>,
    hint: Cell<Area>,
    then: RefCell<Option<Then>>,
}

const HINT: &str = "Kéo chuột khoanh sát dòng chữ. Esc để huỷ.";

/// Goi khi cua so app da an. `then` nhan None neu nguoi dung huy.
pub fn open(then: impl FnOnce(Option<Photo>) + 'static) -> Result<()> {
    let area = win::all_screens();
    let pixels = win::grab(area)?;
    let capture = Rc::new(Capture { area, pixels, drag: Cell::default(), hint: Cell::default(), then: RefCell::new(Some(Box::new(then))) });
    let window = ui::open(capture.clone(), "Khoanh chữ trên màn hình", WS_POPUP, WS_EX_TOPMOST | WS_EX_TOOLWINDOW, area, None)?;
    // Loi nhac nam tren man hinh dang co con tro.
    let (s, screen) = (Scale::of(window), win::screen_at_pointer());
    let width = crate::canvas::text_size(HINT, s.font(14.0, false)).0 + s.px(32.0);
    capture.hint.set(Area::new(screen.x - area.x + (screen.w - width) / 2, screen.y - area.y + s.px(32.0), width, s.px(40.0)));
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
    }
    ui::focus(window);
    Ok(())
}

impl Capture {
    fn dragged(&self) -> Option<Area> {
        let ((x0, y0), (x1, y1)) = self.drag.get()?;
        Some(Area::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()))
    }

    fn finish(&self, window: HWND, area: Option<Area>) {
        let Some(then) = self.then.take() else { return };
        let photo = area.and_then(|a| {
            let rows = (a.y..a.bottom()).flat_map(|y| &self.pixels[(y * self.area.w + a.x) as usize..][..a.w as usize]);
            Photo::from_bgra(a.w as usize, a.h as usize, &rows.copied().collect::<Vec<_>>()).ok()
        });
        let _ = unsafe { DestroyWindow(window) };
        then(photo);
    }

    fn paint(&self, window: HWND, s: Scale) {
        let chosen = self.dragged();
        ui::paint(window, 256, |canvas| {
            let own = canvas.area;
            let pixels = canvas.pixels();
            for y in 0..own.h {
                let from = &self.pixels[((own.y + y) * self.area.w + own.x) as usize..][..own.w as usize];
                let to = &mut pixels[(y * own.w) as usize..][..own.w as usize];
                for (x, (to, from)) in to.iter_mut().zip(from).enumerate() {
                    let bright = chosen.is_some_and(|a| a.has(own.x + x as i32, own.y + y));
                    // Lam toi con mot nua cho phan ngoai vung khoanh.
                    *to = 0xFF00_0000 | if bright { *from & 0xFF_FFFF } else { from >> 1 & 0x7F_7F7F };
                }
            }
            if let Some(a) = chosen {
                let line = s.px(2.0);
                for edge in [
                    Area::new(a.x - line, a.y - line, a.w + line * 2, line),
                    Area::new(a.x - line, a.bottom(), a.w + line * 2, line),
                    Area::new(a.x - line, a.y, line, a.h),
                    Area::new(a.right(), a.y, line, a.h),
                ] {
                    canvas.fill_area(edge, PRIMARY);
                }
            } else {
                ui::draw_box(canvas, self.hint.get(), 12.0, s, TOAST, None);
                ui::centered(canvas, HINT, self.hint.get(), s.font(14.0, false), SURFACE);
            }
        });
    }
}

impl Window for Capture {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let s = Scale::of(window);
        match message {
            WM_PAINT => self.paint(window, s),
            WM_SETCURSOR => ui::set_pointer(IDC_CROSS),
            WM_LBUTTONDOWN => {
                let at = ui::mouse(l);
                self.drag.set(Some((at, at)));
                ui::capture(window);
                ui::refresh(window, Some(self.hint.get()));
            }
            WM_MOUSEMOVE => {
                if let Some((start, _)) = self.drag.get() {
                    let before = self.dragged();
                    let (x, y) = ui::mouse(l);
                    self.drag.set(Some((start, (x.clamp(0, self.area.w), y.clamp(0, self.area.h)))));
                    for area in [before, self.dragged()].into_iter().flatten() {
                        ui::refresh(window, Some(area.grow(s.px(3.0))));
                    }
                }
            }
            WM_LBUTTONUP => {
                let area = self.dragged();
                self.drag.set(None);
                ui::release();
                match area {
                    Some(a) if a.w >= 8 && a.h >= 6 => self.finish(window, Some(a)),
                    _ => ui::refresh(window, None),
                }
            }
            WM_RBUTTONUP => self.finish(window, None),
            WM_KEYDOWN if w.0 == 0x1B => self.finish(window, None),
            // Bi app khac cuop man hinh hoac bi dong thi cua so chinh van phai hien lai.
            WM_CLOSE => self.finish(window, None),
            WM_DESTROY => {
                if let Some(then) = self.then.take() {
                    then(None);
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
