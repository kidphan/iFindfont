//! Danh sach font giong nhat. La mot cua so con rieng de nut cua dong dang chon bi cat gon khi cuon.

use crate::canvas::{Area, Canvas, Ink, rounded, text_size};
use crate::sources::{Place, icon};
use crate::ui::{self, Button, Kind, Scale, Scroller, Tips, Window, color::*};
use crate::work::Row;
use anyhow::{Context, Result};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_VCENTER};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const COPY: u16 = 101;
pub const REVEAL: u16 = 102;
pub const INSTALL: u16 = 103;
pub const GET: u16 = 105;
/// Bam icon copy cua mot dong chua chon.
pub const COPY_ROW: u16 = 104;

/// Cho danh cho chu mau, tinh bang diem giao dien.
pub const SAMPLE_HEIGHT: f32 = 46.0;
const ROW: f32 = 96.0;
const OPENED: f32 = 136.0;
const GAP: f32 = 4.0;
const SIDE: f32 = 16.0;

pub struct Shown {
    pub row: Row,
    pub place: Place,
    /// Chu hien canh icon nguon.
    pub origin: String,
}

#[derive(Default)]
pub struct List {
    pub window: Cell<HWND>,
    s: Cell<Option<Scale>>,
    rows: RefCell<Vec<Shown>>,
    chosen: Cell<usize>,
    hover: Cell<Option<usize>>,
    /// Con tro dang nam tren icon copy cua dong `hover`.
    on_copy: Cell<bool>,
    scroll: Scroller,
    buttons: OnceCell<[Button; 4]>,
}

impl List {
    pub fn open(parent: HWND, tips: &Tips) -> Result<Rc<Self>> {
        let list = Rc::new(Self::default());
        let window = ui::open(list.clone(), "Font giống nhất", WS_CHILD | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0), Area::default(), Some(parent))?;
        list.window.set(window);
        let button = |id, kind, icon, label| Button::new(window, id, kind, icon, label, "").map(Button::small);
        let buttons = [
            button(COPY, Kind::Primary, "copy", "Copy tên")?,
            button(REVEAL, Kind::Plain, "folder", "Mở nơi chứa")?,
            button(INSTALL, Kind::Plain, "download", "Cài vào Windows")?,
            button(GET, Kind::Plain, "download", "Tải font")?,
        ];
        tips.add(&buttons[0], "Copy tên font để dán vào Corel, Photoshop, Word (Ctrl+C)");
        tips.add(&buttons[2], "Nhờ Windows cài font này, sau đó dùng được trong mọi phần mềm");
        tips.add(&buttons[3], "Mở trang của font này trên Google Fonts để tải bản đầy đủ, miễn phí");
        buttons.iter().for_each(|b| b.set_behind(SELECTED));
        list.buttons.set(buttons).ok().context("tao danh sach hai lan")?;
        Ok(list)
    }

    fn s(&self) -> Scale {
        self.s.get().unwrap_or(Scale(1.0))
    }

    pub fn set_rows(&self, rows: Vec<Shown>, keep: bool) {
        // Ket qua bo sung khi doc xong them nguon: giu dong dang chon neu font do van con.
        let old = keep.then(|| self.current()).flatten().map(|c| c.1);
        let chosen = old.and_then(|file| rows.iter().position(|r| r.row.file == file)).unwrap_or(0);
        self.rows.replace(rows);
        self.chosen.set(chosen);
        self.hover.set(None);
        self.scroll.set(0);
        self.arrange();
        // Lan dau danh sach chua duoc dat cho, cuon luc nay se lech.
        if self.scroll.view.get().h > 0 {
            self.reveal();
        }
    }

    pub fn best(&self) -> Option<u8> {
        self.rows.borrow().first().map(|r| r.row.percent)
    }

    /// Ten font va file cua dong dang chon.
    pub fn current(&self) -> Option<(String, PathBuf)> {
        self.at(self.chosen.get())
    }

    pub fn family(&self) -> Option<String> {
        self.rows.borrow().get(self.chosen.get()).map(|r| r.row.family.clone())
    }

    fn at(&self, index: usize) -> Option<(String, PathBuf)> {
        self.rows.borrow().get(index).map(|r| (r.row.title.clone(), r.row.file.clone()))
    }

    pub fn arrange(&self) {
        let window = self.window.get();
        self.s.set(Some(Scale::of(window)));
        let s = self.s();
        self.scroll.view.set(ui::client(window));
        let count = self.rows.borrow().len();
        let total = if count == 0 { 0 } else { self.row_area(count - 1).bottom() + self.scroll.at.get() + s.px(16.0) };
        self.scroll.total.set(total);
        self.scroll.by(0);
        self.place_buttons();
        ui::refresh(window, None);
    }

    /// Vi tri cua dong trong cua so, da tru phan cuon.
    fn row_area(&self, index: usize) -> Area {
        let s = self.s();
        let extra = if index > self.chosen.get() { s.px(OPENED - ROW) } else { 0 };
        let height = s.px(if index == self.chosen.get() { OPENED } else { ROW });
        let top = s.px(4.0) + index as i32 * s.px(ROW + GAP) + extra - self.scroll.at.get();
        Area::new(s.px(SIDE), top, self.scroll.view.get().w - s.px(SIDE * 2.0), height)
    }

    fn copy_icon(&self, index: usize) -> Area {
        let (s, row) = (self.s(), self.row_area(index));
        Area::new(row.right() - s.px(12.0 + 26.0), row.y + s.px(58.0), s.px(32.0), s.px(32.0))
    }

    fn place_buttons(&self) {
        let Some(buttons) = self.buttons.get() else { return };
        let (s, chosen) = (self.s(), self.chosen.get());
        let Some(place) = self.rows.borrow().get(chosen).map(|r| r.place) else {
            buttons.iter().for_each(|b| b.show(false));
            return;
        };
        let row = self.row_area(chosen);
        let mut x = row.x + s.px(12.0);
        for (index, button) in buttons.iter().enumerate() {
            // Font Google chi co ban rut gon trong may: mo noi chua hay cai vao Windows deu vo ich.
            let shown = match index {
                0 => true,
                1 => place != Place::Google,
                2 => place == Place::Own,
                _ => place == Place::Google,
            };
            if shown {
                let width = button.fit(s, 10.0);
                button.place(Area::new(x, row.y + s.px(92.0), width, s.px(32.0)));
                x += width + s.px(8.0);
            }
            button.show(shown);
        }
    }

    fn reveal(&self) {
        let (row, at) = (self.row_area(self.chosen.get()), self.scroll.at.get());
        let edge = self.s().px(4.0);
        if self.scroll.reveal(row.y + at - edge, row.bottom() + at + edge) {
            self.scrolled();
        }
    }

    fn scrolled(&self) {
        self.place_buttons();
        ui::refresh(self.window.get(), None);
    }

    pub fn choose(&self, index: usize) {
        if index < self.rows.borrow().len() && self.chosen.replace(index) != index {
            self.arrange();
        }
        self.reveal();
    }

    pub fn step(&self, by: isize) {
        let last = self.rows.borrow().len().saturating_sub(1);
        self.choose(self.chosen.get().saturating_add_signed(by).min(last));
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        (0..self.rows.borrow().len()).find(|i| {
            let area = self.row_area(*i);
            y >= area.y && y < area.bottom()
        })
    }

    pub fn wheel(&self, delta: i32) {
        if self.scroll.by(-delta * self.s().px(96.0) / 120) {
            self.scrolled();
        }
    }

    fn paint(&self) {
        let s = self.s();
        let rows = self.rows.borrow();
        ui::paint(self.window.get(), 256, |canvas| {
            canvas.clear(SURFACE);
            for (index, shown) in rows.iter().enumerate() {
                let area = self.row_area(index);
                if area.clip(&canvas.area).is_some() {
                    self.paint_row(canvas, s, index, shown, area);
                }
            }
            self.scroll.draw(canvas, s);
        });
    }

    fn paint_row(&self, canvas: &mut Canvas, s: Scale, index: usize, shown: &Shown, area: Area) {
        let (chosen, hot) = (self.chosen.get() == index, self.hover.get() == Some(index));
        if chosen || hot {
            ui::draw_box(canvas, area, 12.0, s, if chosen { SELECTED } else { HOVER }, None);
        }
        let row = &shown.row;
        let inside = Area::new(area.x + s.px(12.0), area.y, area.w - s.px(24.0), area.h);

        // Do giong
        let score = if chosen { format!("Giống {}%", row.percent) } else { format!("{}%", row.percent) };
        let font = s.font(14.0, true);
        let width = text_size(&score, font).0 + 2;
        let ink = if row.percent >= 90 { OK } else if chosen { FOREGROUND } else { MUTED };
        ui::line(canvas, &score, Area::new(inside.right() - width, area.y + s.px(12.0), width, s.px(SAMPLE_HEIGHT)), font, ink);

        // Chu mau
        let top = area.y + s.px(12.0);
        if let Some(sample) = &row.sample {
            let (w, h) = (sample.width as i32, sample.height as i32);
            let at = Area::new(inside.x, top + (s.px(SAMPLE_HEIGHT) - h) / 2, w, h);
            canvas.image(sample, at, &rounded(at.x as f32, at.y as f32, w as f32, h as f32, 0.0));
        } else {
            ui::line(canvas, "Không vẽ được chữ mẫu", Area::new(inside.x, top, inside.w, s.px(SAMPLE_HEIGHT)), s.font(14.0, false), MUTED);
        }

        // Ten, nguon
        let line = Area::new(inside.x, area.y + s.px(62.0), inside.w, s.px(24.0));
        let limit = if chosen { inside.right() } else { self.copy_icon(index).x - s.px(4.0) };
        let (name_font, small) = (s.font(13.0, true), s.font(13.0, false));
        let warning = (!row.vietnamese).then(|| (WARN, text_size(WARN, s.font(12.0, false)).0 + s.px(12.0)));
        let name = (text_size(&row.title, name_font).0 + 2).min((limit - line.x) * 6 / 10);
        ui::line(canvas, &row.title, Area { w: name, ..line }, name_font, FOREGROUND);
        let mut x = line.x + name + s.px(8.0);
        let size = s.px(14.0);
        ui::draw_icon(canvas, icon(shown.place), Area::new(x, line.y + (line.h - size) / 2, size, size), MUTED);
        x += size + s.px(4.0);
        let room = (limit - x - warning.map_or(0, |w| w.1 + s.px(8.0))).max(0);
        let width = (text_size(&shown.origin, small).0 + 2).min(room);
        let format = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_PATH_ELLIPSIS;
        canvas.text(&shown.origin, Area { x, w: width, ..line }, small, MUTED, format);
        let after = x + width;
        if let Some((text, width)) = warning {
            let tag = Area::new(after + s.px(8.0), line.y + s.px(2.0), width, s.px(20.0));
            ui::draw_box(canvas, tag, 6.0, s, WARNING_BG, None);
            ui::centered(canvas, text, tag, s.font(12.0, false), WARNING);
        }

        if !chosen {
            let button = self.copy_icon(index);
            if hot && self.on_copy.get() {
                ui::draw_box(canvas, button, 8.0, s, BORDER_STRONG, None);
            }
            let ink = Ink(if hot { FOREGROUND } else { MUTED }, 1.0);
            ui::draw_icon(canvas, "copy", button.center(s.px(16.0)), ink);
        }
    }

    fn tell(&self, id: u16, index: usize) {
        let parent = unsafe { GetParent(self.window.get()) }.ok();
        let _ = unsafe { PostMessageW(parent, WM_COMMAND, WPARAM(id as usize), LPARAM(index as isize)) };
    }

    pub fn title_at(&self, index: usize) -> Option<String> {
        self.at(index).map(|r| r.0)
    }

    fn point(&self, x: i32, y: i32) {
        let hover = self.row_at(y);
        let on_copy = hover.is_some_and(|i| i != self.chosen.get() && self.copy_icon(i).has(x, y));
        let before = (self.hover.replace(hover), self.on_copy.replace(on_copy));
        if before != (hover, on_copy) {
            for index in [before.0, hover].into_iter().flatten() {
                ui::refresh(self.window.get(), Some(self.row_area(index)));
            }
        }
    }
}

const WARN: &str = "Thiếu chữ Việt";

impl Window for List {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let s = self.s();
        match message {
            WM_PAINT => self.paint(),
            WM_SIZE => self.arrange(),
            // Nut cua danh sach do cua so chinh xu ly.
            WM_COMMAND => self.tell(w.0 as u16, self.chosen.get()),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                ui::by_mouse();
                ui::focus(unsafe { GetParent(window) }.unwrap_or_default());
                let (x, y) = ui::mouse(l);
                if self.scroll.press(x, y, s) {
                    ui::capture(window);
                    self.scrolled();
                } else if let Some(index) = self.row_at(y) {
                    if index != self.chosen.get() && self.copy_icon(index).has(x, y) {
                        self.tell(COPY_ROW, index);
                    } else {
                        self.choose(index);
                        self.point(x, y);
                    }
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = ui::mouse(l);
                match self.scroll.drag(y, s) {
                    Some(true) => self.scrolled(),
                    Some(false) => {}
                    None => {
                        ui::track_leave(window);
                        self.point(x, y);
                    }
                }
            }
            WM_LBUTTONUP => {
                if self.scroll.release() {
                    ui::release();
                }
            }
            WM_CAPTURECHANGED => drop(self.scroll.release()),
            WM_MOUSELEAVE => self.point(-1, -1),
            _ => return None,
        }
        Some(0)
    }
}
