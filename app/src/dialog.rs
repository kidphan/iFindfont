//! Hop "Nguon font": bat tat tung nguon, them va bo thu muc rieng.

use crate::canvas::{Area, text_size};
use crate::sources::{Place, State};
use crate::ui::{self, Button, Entry, Kind, Scale, Window, color::*};
use crate::window::{Main, thousands};
use anyhow::{Context, Result};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_VCENTER};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

const ADD: u16 = 1;
const DONE: u16 = 2;
/// Cong tac cua dong thu n la SWITCH + n, nut ba cham la MORE + n.
const SWITCH: u16 = 100;
const MORE: u16 = 200;
/// So dong thay duoc cung luc; nhieu hon thi lan chuot.
const VISIBLE: usize = 8;

const WIDTH: f32 = 600.0;
const TOP: f32 = 44.0;
const ROW: f32 = 60.0;
const FOOT: f32 = 72.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);

pub struct Dialog {
    pub window: Cell<HWND>,
    main: Rc<Main>,
    fixed: OnceCell<[Button; 2]>,
    rows: RefCell<Vec<(u32, Button, Button)>>,
    first: Cell<usize>,
}

impl Dialog {
    pub fn open(main: Rc<Main>) -> Result<Rc<Self>> {
        let owner = main.window.get();
        let dialog = Rc::new(Self { window: Cell::default(), main, fixed: OnceCell::new(), rows: RefCell::default(), first: Cell::new(0) });
        let window = ui::open(dialog.clone(), "Nguồn font", STYLE, WS_EX_DLGMODALFRAME, Area::default(), Some(owner))?;
        dialog.window.set(window);
        let surface = ui::colorref(SURFACE);
        let _ = unsafe { DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const surface).cast(), 4) };
        let fixed = [Button::new(window, ADD, Kind::Plain, "plus", "Thêm thư mục", "")?, Button::new(window, DONE, Kind::Primary, "", "Xong", "")?];
        fixed.iter().for_each(|b| b.show(true));
        dialog.fixed.set(fixed).ok().context("mo hop thoai hai lan")?;
        dialog.rebuild();
        unsafe {
            let _ = EnableWindow(owner, false);
            let _ = ShowWindow(window, SW_SHOWNORMAL);
        }
        ui::focus(window);
        Ok(dialog)
    }

    /// Danh sach nguon doi: tao lai cac nut cua tung dong.
    pub fn rebuild(&self) {
        let window = self.window.get();
        let old = self.rows.take();
        for (_, switch, more) in old {
            for button in [switch, more] {
                let _ = unsafe { DestroyWindow(button.window) };
            }
        }
        let sources: Vec<(u32, Place, bool, String)> =
            self.main.store.borrow().list.iter().map(|s| (s.id, s.place, s.on, s.name())).collect();
        let mut rows = Vec::new();
        for (at, (id, place, on, name)) in sources.into_iter().enumerate() {
            let at = at as u16;
            let switch = Button::new(window, SWITCH + at, Kind::Switch, "", "", &format!("Tìm trong {name}"));
            let more = Button::new(window, MORE + at, Kind::Ghost, "more", "", &format!("Tuỳ chọn cho {name}"));
            let (Ok(switch), Ok(more)) = (switch, more) else { continue };
            switch.set_on(on);
            // Chi thu muc rieng moi bo hay doc lai bang tay duoc.
            more.set_enabled(place == Place::Own);
            rows.push((id, switch, more));
        }
        self.rows.replace(rows);
        self.resize();
        self.arrange();
    }

    fn resize(&self) {
        let (window, owner) = (self.window.get(), self.main.window.get());
        let s = Scale::of(window);
        let count = self.rows.borrow().len().min(VISIBLE);
        let mut rect = RECT { right: s.px(WIDTH), bottom: s.px(TOP + FOOT) + s.px(ROW) * count as i32, ..Default::default() };
        let _ = unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, false, WS_EX_DLGMODALFRAME, (s.0 * 96.0) as u32) };
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let (over, work) = (ui::screen_area(owner), crate::win::work_area(owner));
        let x = (over.x + (over.w - w) / 2).clamp(work.x, (work.right() - w).max(work.x));
        let y = (over.y + (over.h - h) / 2).clamp(work.y, (work.bottom() - h).max(work.y));
        ui::place(window, Area::new(x, y, w, h));
    }

    fn arrange(&self) {
        let s = Scale::of(self.window.get());
        let client = ui::client(self.window.get());
        let rows = self.rows.borrow();
        let first = self.first.get().min(rows.len().saturating_sub(VISIBLE));
        self.first.set(first);
        for (at, (_, switch, more)) in rows.iter().enumerate() {
            let shown = (first..first + VISIBLE).contains(&at);
            if shown {
                let y = s.px(TOP) + s.px(ROW) * (at - first) as i32;
                let height = s.px(ROW);
                switch.place(Area::new(client.w - s.px(24.0 + 40.0), y + (height - s.px(32.0)) / 2, s.px(40.0), s.px(32.0)));
                more.place(Area::new(client.w - s.px(24.0 + 40.0 + 8.0 + 32.0), y + (height - s.px(32.0)) / 2, s.px(32.0), s.px(32.0)));
            }
            switch.show(shown);
            more.show(shown && unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(more.window) }.as_bool());
        }
        if let Some([add, done]) = self.fixed.get() {
            let y = client.h - s.px(20.0 + 36.0);
            add.place(Area::new(s.px(24.0), y, add.fit(s, 12.0), s.px(36.0)));
            let width = done.fit(s, 20.0);
            done.place(Area::new(client.w - s.px(24.0) - width, y, width, s.px(36.0)));
        }
        ui::refresh(self.window.get(), None);
    }

    /// Tien do hay so font vua doi.
    pub fn update(&self) {
        ui::refresh(self.window.get(), None);
    }

    fn paint(&self) {
        let window = self.window.get();
        let (s, client, first) = (Scale::of(window), ui::client(window), self.first.get());
        let store = self.main.store.borrow();
        ui::paint(window, 256, |canvas| {
            canvas.clear(SURFACE);
            let intro = Area::new(s.px(24.0), s.px(8.0), client.w - s.px(48.0), s.px(20.0));
            ui::line(canvas, "iFindfont chỉ đọc font, không sửa hay chép file gốc.", intro, s.font(14.0, false), MUTED);
            for (at, source) in store.list.iter().enumerate().skip(first).take(VISIBLE) {
                let y = s.px(TOP) + s.px(ROW) * (at - first) as i32;
                canvas.fill_area(Area::new(s.px(24.0), y, client.w - s.px(48.0), s.px(1.0).max(1)), BORDER);
                let size = s.px(18.0);
                let missing = source.state == State::Missing;
                let ink = if missing { WARNING } else { MUTED };
                let sign = if missing { "warn" } else { source.icon() };
                ui::draw_icon(canvas, sign, Area::new(s.px(24.0), y + (s.px(ROW) - size) / 2, size, size), ink);
                let x = s.px(24.0 + 18.0 + 12.0);
                let room = client.w - x - s.px(24.0 + 40.0 + 8.0 + 32.0 + 12.0);
                let name = Area::new(x, y + s.px(10.0), room, s.px(20.0));
                let format = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_PATH_ELLIPSIS;
                canvas.text(&source.name(), name, s.font(14.0, true), FOREGROUND, format);
                let count = thousands(source.count());
                let note = match (source.state, source.place) {
                    (State::Missing, _) => "Không thấy thư mục này. Cắm lại ổ đĩa hoặc bỏ khỏi danh sách.".to_owned(),
                    (State::Reading(done, total), _) => format!("Đang đọc {} / {} file", thousands(done), thousands(total)),
                    (_, Place::Windows) => format!("{count} font đã cài"),
                    (_, Place::Own) => format!("{count} font, tính cả thư mục con"),
                    (_, Place::Google) => format!("{count} font, tìm được cả khi chưa cài"),
                };
                ui::line(canvas, &note, Area { y: y + s.px(30.0), ..name }, s.font(13.0, false), ink);
            }
            let foot = client.h - s.px(FOOT);
            canvas.fill_area(Area::new(s.px(24.0), foot, client.w - s.px(48.0), s.px(1.0).max(1)), BORDER);
            if store.list.len() > VISIBLE {
                let text = format!("{}–{} / {} nguồn, lăn chuột để xem thêm", first + 1, first + VISIBLE, store.list.len());
                let width = text_size(&text, s.font(13.0, false)).0 + 2;
                ui::line(canvas, &text, Area::new((client.w - width) / 2, foot + s.px(16.0), width, s.px(36.0)), s.font(13.0, false), MUTED);
            }
        });
    }

    fn options(&self, at: usize) {
        let Some((id, button)) = self.rows.borrow().get(at).map(|r| (r.0, r.2.clone())) else { return };
        let area = ui::screen_area(button.window);
        let entries = ["Đọc lại thư mục", "Mở thư mục", "", "Bỏ khỏi danh sách"].map(Entry::new);
        match ui::menu(self.window.get(), &entries, (area.right(), area.bottom()), true) {
            Some(0) => self.main.rescan(id),
            Some(1) => {
                let folder = self.main.store.borrow().get(id).map(|s| s.root().to_path_buf());
                if let Some(folder) = folder {
                    crate::win::show_in_explorer(&folder, None);
                }
            }
            Some(3) => self.main.remove_source(id),
            _ => {}
        }
    }

    pub fn close(&self) {
        // Bat lai cua so chinh truoc, khong thi Windows dua app khac len tren.
        let _ = unsafe { EnableWindow(self.main.window.get(), true) };
        let _ = unsafe { DestroyWindow(self.window.get()) };
    }

    /// Phim danh cho hop thoai; true la da xu ly.
    pub fn key(&self, message: &MSG) -> bool {
        if message.message != WM_KEYDOWN {
            return false;
        }
        match message.wParam.0 {
            0x1B => self.close(),
            0x09 => ui::move_focus(self.window.get(), ui::held(windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT)),
            0x0D if !ui::enter_clicks(message) => self.close(),
            0x0D => {}
            _ => return false,
        }
        true
    }
}

impl Window for Dialog {
    fn message(&self, _: HWND, message: u32, w: WPARAM, _: LPARAM) -> Option<isize> {
        match message {
            WM_PAINT => self.paint(),
            WM_DPICHANGED => {
                self.resize();
                self.arrange();
            }
            WM_MOUSEWHEEL => {
                let up = (w.0 >> 16) as i16 > 0;
                let first = self.first.get();
                self.first.set(if up { first.saturating_sub(1) } else { first + 1 });
                self.arrange();
            }
            WM_COMMAND => match w.0 as u16 {
                ADD => self.main.pick_source(self.window.get()),
                DONE => self.close(),
                id @ SWITCH..MORE => {
                    let row = self.rows.borrow().get((id - SWITCH) as usize).map(|r| (r.0, r.1.clone()));
                    if let Some((id, switch)) = row {
                        switch.set_on(self.main.toggle_source(id));
                    }
                }
                id @ MORE..300 => self.options((id - MORE) as usize),
                _ => return None,
            },
            WM_CLOSE => self.close(),
            WM_DESTROY => self.main.dialog_closed(),
            _ => return None,
        }
        Some(0)
    }
}
