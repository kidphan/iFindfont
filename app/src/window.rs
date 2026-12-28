//! Cua so chinh: anh ben trai, font giong nhat ben phai. Moi viec nang lam o luong nen, xong thi nhan ve qua `on_ui`.

use crate::canvas::{Area, Canvas, circle, draw_logo, rounded, text_size};
use crate::capture;
use crate::dialog::Dialog;
use crate::list::{self, List, SAMPLE_HEIGHT, Shown};
use crate::ocr::{self, Line};
use crate::sources::{Place, Scanned, State, Store};
use crate::ui::{self, Button, Entry, Kind, Scale, Tips, Window, color::*};
use crate::view::{Picked, View};
use crate::win::{self, DropZone, Prefs};
use crate::work::{Answer, Desk, Job, guarded, lock};
use anyhow::{Context, Result};
use ifindfont_core::photo::{Photo, Region};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_NOPREFIX, DT_WORDBREAK, RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::UI::Controls::{EM_GETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const TASK: u32 = WM_APP + 1;
const TOAST_TIMER: usize = 1;
const TYPE_TIMER: usize = 2;
const SHOOT_TIMER: usize = 3;
const INSTALL_TIMER: usize = 4;
const TITLE: &str = "iFindfont";
/// Font tot nhat ma kem hon muc nay thi noi ro la chi gan giong.
const UNSURE: u8 = 60;

mod id {
    pub const SHOOT: u16 = 1;
    pub const OPEN: u16 = 2;
    pub const PASTE: u16 = 3;
    pub const SOURCES: u16 = 4;
    pub const ALL: u16 = 5;
    pub const WINDOWS: u16 = 6;
    pub const OWN: u16 = 7;
    pub const ADD: u16 = 8;
    pub const GOOGLE: u16 = 9;
    pub const EMPTY_SHOOT: u16 = 10;
    pub const EMPTY_OPEN: u16 = 11;
    pub const EMPTY_PASTE: u16 = 12;
    /// Hai nut duoi loi nhan o ben phai; viec cua chung tuy trang thai.
    pub const FIRST: u16 = 13;
    pub const SECOND: u16 = 14;
    pub const EDIT: u16 = 50;
}

type Task = Box<dyn FnOnce(&Main) + Send>;
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Nho luong giao dien lam viec nay; goi duoc tu moi luong.
pub fn on_ui(task: impl FnOnce(&Main) + Send + 'static) {
    lock(&TASKS).push(Box::new(task));
    let _ = unsafe { PostMessageW(Some(HWND(WINDOW.load(Ordering::Relaxed) as _)), TASK, WPARAM(0), LPARAM(0)) };
}

/// 5395 -> "5.395"
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push('.');
        }
        out.push(digit);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Filter {
    All,
    Place(Place),
    One(u32),
}

#[derive(Clone, PartialEq)]
enum Stage {
    /// Chua co anh.
    Empty,
    /// Dang doc anh hoac tim lan dau.
    Busy,
    Found,
    Nothing,
    Failed(String),
}

/// Loi nhan giua khung ben phai va toi da hai nut.
struct Notice {
    title: String,
    text: String,
    buttons: [Option<(&'static str, Next)>; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Next {
    OpenPhoto,
    Everywhere,
    AddFolder,
    Sources,
    Reread(u32),
}

/// Lan tim gan nhat, giu lai de tim lai khi doi nguon hoac doc xong them font.
#[derive(Clone, Default)]
struct Ask {
    region: Region,
    text: String,
    typed: bool,
    look: bool,
}

#[derive(Clone, Copy, Default)]
struct Layout {
    toolbar: Area,
    /// Nen xam quanh anh.
    well: Area,
    /// Khung chua o nhap chu, duoi anh.
    words: Area,
    field: Area,
    right: Area,
    /// Dai tien do doc font.
    progress: Area,
    /// Cau nhac "chua co font nao that giong".
    remark: Area,
    list: Area,
}

pub struct Main {
    me: Weak<Main>,
    desk: Arc<Desk>,
    pub window: Cell<HWND>,
    overlay: Cell<HWND>,
    toast: Rc<Toast>,
    s: Cell<Scale>,
    buttons: OnceCell<Vec<Button>>,
    tips: OnceCell<Tips>,
    list: OnceCell<Rc<List>>,
    edit: Cell<HWND>,
    /// App tu dat chu vao o nhap, khong phai nguoi dung go.
    quiet: Cell<bool>,
    layout: Cell<Layout>,
    pub store: RefCell<Store>,
    view: RefCell<Option<View>>,
    filter: Cell<Filter>,
    stage: RefCell<Stage>,
    next: Cell<[Option<Next>; 2]>,
    ask: RefCell<Option<Ask>>,
    /// Danh so de bo ket qua den muon.
    search: Cell<u64>,
    photo: Cell<u64>,
    /// Lan tim nay chi bo sung font moi doc xong, nen giu nguyen dong dang chon.
    more: Cell<bool>,
    dialog: RefCell<Option<Rc<Dialog>>>,
    scanned_at: Cell<Instant>,
}

pub fn run(file: Option<PathBuf>) -> Result<()> {
    unsafe { OleInitialize(None) }.context("Windows không khởi động được phần kéo thả")?;
    let desk = Arc::new(Desk::default());
    let store = Store::open(&Prefs::load());
    let main = Rc::new_cyclic(|me| Main {
        me: me.clone(),
        desk: desk.clone(),
        window: Cell::default(),
        overlay: Cell::default(),
        toast: Rc::default(),
        s: Cell::new(Scale(1.0)),
        buttons: OnceCell::new(),
        tips: OnceCell::new(),
        list: OnceCell::new(),
        edit: Cell::default(),
        quiet: Cell::new(false),
        layout: Cell::default(),
        store: RefCell::new(store),
        view: RefCell::default(),
        filter: Cell::new(Filter::All),
        stage: RefCell::new(Stage::Empty),
        next: Cell::default(),
        ask: RefCell::default(),
        search: Cell::new(0),
        photo: Cell::new(0),
        more: Cell::new(false),
        dialog: RefCell::default(),
        scanned_at: Cell::new(Instant::now()),
    });
    main.open()?;
    std::thread::spawn(move || desk.work_forever());
    main.store.borrow_mut().scan_all();
    if let Some(file) = file {
        main.take_files(vec![file]);
    }

    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if !main.before(&message) {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

/// Tam phu khi dang keo file tren cua so.
struct Overlay;

impl Window for Overlay {
    fn message(&self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<isize> {
        if message != WM_PAINT {
            return None;
        }
        let (s, area) = (Scale::of(window), ui::client(window));
        ui::paint(window, 256, |canvas| {
            canvas.clear(SURFACE);
            let edge = 9.0 * s.0;
            let frame = rounded(edge, edge, area.w as f32 - edge * 2.0, area.h as f32 - edge * 2.0, 12.0 * s.0);
            canvas.stroke(&frame, PRIMARY, 2.0 * s.0, Some((8.0 * s.0, 6.0 * s.0, 0.0)));
            ui::centered(canvas, "Thả ảnh để tìm font, thả thư mục để thêm nguồn font", area, s.font(20.0, true), FOREGROUND);
        });
        Some(0)
    }
}

/// Thong bao ngan noi tren cua so, tu tat.
#[derive(Default)]
struct Toast {
    window: Cell<HWND>,
    text: RefCell<String>,
}

impl Window for Toast {
    fn message(&self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<isize> {
        if message != WM_PAINT {
            return None;
        }
        let (s, area) = (Scale::of(window), ui::client(window));
        let text = self.text.borrow().clone();
        ui::paint(window, 256, |canvas| {
            canvas.clear(TOAST);
            ui::centered(canvas, &text, area.grow(-s.px(8.0)), s.font(14.0, false), SURFACE);
        });
        Some(0)
    }
}

impl Main {
    fn open(self: &Rc<Self>) -> Result<()> {
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let start = Area::new(CW_USEDEFAULT, CW_USEDEFAULT, 800, 600);
        let window = ui::open(self.clone(), TITLE, style, WINDOW_EX_STYLE(0), start, None)?;
        self.window.set(window);
        WINDOW.store(window.0 as isize, Ordering::Relaxed);
        let s = Scale::of(window);
        self.s.set(s);
        for (what, value) in [(DWMWA_CAPTION_COLOR, SURFACE), (DWMWA_TEXT_COLOR, FOREGROUND)] {
            let value = ui::colorref(value);
            let _ = unsafe { DwmSetWindowAttribute(window, what, (&raw const value).cast(), 4) };
        }
        let tips = Tips::new(window, s)?;
        self.buttons.set(self.create_buttons(&tips)?).ok().context("mo cua so hai lan")?;
        self.edit.set(ui::edit(window, id::EDIT, "Chữ trong ảnh", s.font(14.0, false))?);
        self.list.set(List::open(window, &tips)?).ok().context("mo cua so hai lan")?;
        self.tips.set(tips).ok().context("mo cua so hai lan")?;
        self.overlay.set(ui::open(Rc::new(Overlay), "", WS_CHILD, WINDOW_EX_STYLE(0), Area::default(), Some(window))?);

        let extended = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
        let toast = ui::open(self.toast.clone(), "", WS_POPUP, extended, Area::default(), Some(window))?;
        let round = DWMWCP_ROUND;
        let _ = unsafe { DwmSetWindowAttribute(toast, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4) };
        self.toast.window.set(toast);

        let (hovering, dropped) = (self.clone(), self.clone());
        let zone: IDropTarget = DropZone {
            hovering: Box::new(move |on| hovering.show_overlay(on)),
            dropped: Box::new(move |files| dropped.take_files(files)),
            accepts: Cell::new(false),
        }
        .into();
        unsafe { RegisterDragDrop(window, &zone) }?;

        // Co cua so tinh theo diem giao dien nen phai cho biet ti le man hinh truoc.
        let (work, frame) = (win::work_area(window), self.outer(1120.0, 684.0));
        let (w, h) = (frame.0.min(work.w), frame.1.min(work.h));
        ui::place(window, Area::new(work.x + (work.w - w) / 2, work.y + (work.h - h) / 2, w, h));
        self.arrange();
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(window);
        }
        Ok(())
    }

    /// Kich thuoc ca vien de phan ben trong dung bang (w, h) diem giao dien.
    fn outer(&self, w: f32, h: f32) -> (i32, i32) {
        let s = self.s.get();
        let mut rect = RECT { right: s.px(w), bottom: s.px(h), ..Default::default() };
        let _ = unsafe { AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0), (s.0 * 96.0) as u32) };
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    fn create_buttons(&self, tips: &Tips) -> Result<Vec<Button>> {
        use Kind::*;
        // (loai, icon, chu, chu thich). Thu tu la thu tu phim Tab va cung la ma lenh trong `id`.
        let list: [(Kind, &'static str, &str, &str); 14] = [
            (Plain, "scan", "Chụp màn hình", "Khoanh dòng chữ ngay trên màn hình"),
            (Plain, "image", "Mở ảnh", "Chọn file ảnh (Ctrl+O)"),
            (Plain, "paste", "Dán", "Dán ảnh vừa copy (Ctrl+V)"),
            (Plain, "folder", "Nguồn font", "Bật tắt nguồn, thêm thư mục font riêng"),
            (Chip, "", "Tất cả", ""),
            (Chip, "", "Windows", "Font đã cài trong máy"),
            (ChipMenu, "", "Thư mục riêng", ""),
            (Chip, "plus", "Thêm thư mục", "Tìm cả trong thư mục font riêng, không cần cài"),
            (Chip, "", "Google Fonts", ""),
            (Primary, "scan", "Chụp màn hình", ""),
            (Plain, "image", "Mở ảnh", ""),
            (Plain, "paste", "Dán ảnh", ""),
            (Plain, "", "", ""),
            (Plain, "", "", ""),
        ];
        list.iter()
            .enumerate()
            .map(|(index, &(kind, icon, label, note))| {
                let button = Button::new(self.window.get(), index as u16 + 1, kind, icon, label, "")?;
                if !note.is_empty() {
                    tips.add(&button, note);
                }
                Ok(button)
            })
            .collect()
    }

    fn button(&self, id: u16) -> &Button {
        &self.buttons.get().expect("nut tao cung luc voi cua so")[id as usize - 1]
    }

    fn list(&self) -> &Rc<List> {
        self.list.get().expect("danh sach tao cung luc voi cua so")
    }

    // ---- Bo cuc ----

    fn arrange(&self) {
        let (window, s) = (self.window.get(), self.s.get());
        if self.buttons.get().is_none() || self.list.get().is_none() {
            return;
        }
        let client = ui::client(window);
        let empty = self.view.borrow().is_none();
        let mut at: Vec<(u16, Area)> = Vec::new();
        let toolbar = Area::new(0, 0, client.w, s.px(56.0));
        let row = |id: u16, x: i32| Area::new(x, s.px(10.0), self.button(id).fit(s, 12.0), s.px(36.0));
        let sources = row(id::SOURCES, 0);
        at.push((id::SOURCES, Area { x: client.w - s.px(24.0) - sources.w, ..sources }));

        let mut layout = Layout { toolbar, ..Default::default() };
        if empty {
            layout.right = Area::new(0, toolbar.bottom(), client.w, client.h - toolbar.h);
            let ids = [id::EMPTY_SHOOT, id::EMPTY_OPEN, id::EMPTY_PASTE];
            let y = layout.right.y + layout.right.h / 2 + s.px(48.0);
            self.row_of(&ids, layout.right, y, &mut at);
        } else {
            let mut x = s.px(24.0);
            for id in [id::SHOOT, id::OPEN, id::PASTE] {
                let area = row(id, x);
                x = area.right() + s.px(8.0);
                at.push((id, area));
            }
            let left = s.px(if client.w < s.px(1000.0) { 304.0 } else { 400.0 });
            let words = s.px(124.0);
            layout.well = Area::new(0, toolbar.bottom(), left, client.h - toolbar.h - words);
            layout.words = Area::new(0, client.h - words, left, words);
            layout.field = Area::new(s.px(20.0), layout.words.y + s.px(40.0), left - s.px(40.0), s.px(40.0));
            layout.right = Area::new(left + s.px(1.0).max(1), toolbar.bottom(), client.w - left, client.h - toolbar.h);
            self.arrange_right(&mut layout, &mut at);
        }
        self.layout.set(layout);

        // Khong giu borrow trong luc dat cua so con: Windows gui tin nhan nguoc lai ngay.
        for id in 1..=id::SECOND {
            match at.iter().find(|a| a.0 == id) {
                Some((_, area)) => {
                    self.button(id).place(*area);
                    self.button(id).show(true);
                }
                None => self.button(id).show(false),
            }
        }
        let edit = self.edit.get();
        if !empty {
            ui::place_edit(edit, layout.field, s.px(12.0), s.font(14.0, false));
        }
        ui::show(edit, !empty);
        let list = self.list().window.get();
        let listed = !empty && layout.list.h > 0;
        if listed {
            ui::place(list, layout.list);
        }
        ui::show(list, listed);
        ui::place(self.overlay.get(), client);
        if let Some(view) = self.view.borrow_mut().as_mut() {
            view.fit(layout.well, s);
        }
        ui::refresh(window, None);
    }

    /// Mot hang nut nam giua `inside`.
    fn row_of(&self, ids: &[u16], inside: Area, y: i32, at: &mut Vec<(u16, Area)>) {
        let s = self.s.get();
        let widths: Vec<i32> = ids.iter().map(|id| self.button(*id).fit(s, 14.0)).collect();
        let total = widths.iter().sum::<i32>() + s.px(8.0) * (ids.len() as i32 - 1).max(0);
        let mut x = inside.x + (inside.w - total) / 2;
        for (id, w) in ids.iter().zip(widths) {
            at.push((*id, Area::new(x, y, w, s.px(36.0))));
            x += w + s.px(8.0);
        }
    }

    fn arrange_right(&self, layout: &mut Layout, at: &mut Vec<(u16, Area)>) {
        let s = self.s.get();
        let right = layout.right;
        let chips = self.update_chips();
        let room = right.w - s.px(28.0 + 24.0);
        let width = |id: &u16| self.button(*id).fit(s, 12.0);
        let gaps = s.px(8.0) * (chips.len() as i32 - 1);
        if chips.iter().map(width).sum::<i32>() + gaps > room {
            // Cua so hep: bo so dem truoc, chu van con du.
            chips.iter().for_each(|id| self.button(*id).set_note(String::new()));
        }
        let mut x = right.x + s.px(28.0);
        for id in &chips {
            at.push((*id, Area::new(x, right.y + s.px(16.0), width(id), s.px(32.0))));
            x += width(id) + s.px(8.0);
        }
        let mut top = right.y + s.px(16.0 + 32.0 + 8.0);
        if self.store.borrow().reading().is_some() {
            layout.progress = Area::new(right.x + s.px(28.0), top, right.w - s.px(28.0 + 28.0), s.px(52.0));
            top = layout.progress.bottom() + s.px(8.0);
        }
        let found = *self.stage.borrow() == Stage::Found;
        if found && self.list().best().is_some_and(|b| b < UNSURE) {
            layout.remark = Area::new(right.x + s.px(28.0), top, right.w - s.px(56.0), s.px(28.0));
            top = layout.remark.bottom();
        }
        let body = Area::new(right.x, top, right.w, right.bottom() - top);
        if found {
            layout.list = body;
            return;
        }
        layout.right = body;
        let Some(notice) = self.notice() else { return };
        self.next.set(notice.buttons.map(|b| b.map(|b| b.1)));
        let mut ids = Vec::new();
        for (id, button) in [id::FIRST, id::SECOND].into_iter().zip(notice.buttons) {
            if let Some((label, _)) = button {
                self.button(id).set_label(label);
                ids.push(id);
            }
        }
        if !ids.is_empty() {
            self.row_of(&ids, body, body.y + body.h / 2 + s.px(36.0), at);
        }
    }

    /// Chu, so dem, trang thai cua cac o loc nguon. Tra ve o nao duoc hien.
    fn update_chips(&self) -> Vec<u16> {
        let store = self.store.borrow();
        let count = |place: Option<Place>| store.list.iter().filter(|x| x.on && place.is_none_or(|p| x.place == p)).map(|x| x.count()).sum::<usize>();
        let on = |place| store.list.iter().any(|x| x.on && x.place == place);
        let filter = self.filter.get();
        let one = match filter {
            Filter::One(id) => store.get(id),
            _ => None,
        };
        let own = one.map_or("Thư mục riêng".to_owned(), |x| x.short_name());
        self.button(id::OWN).set_label(&own);
        let own_on = one.is_some() || filter == Filter::Place(Place::Own);
        let own_count = one.map_or_else(|| count(Some(Place::Own)), |x| x.count());
        let mut shown = vec![id::ALL];
        let mut chip = |id: u16, visible: bool, on: bool, count: usize| {
            self.button(id).set_on(on);
            self.button(id).set_note(thousands(count));
            if visible && id != id::ALL {
                shown.push(id);
            }
        };
        chip(id::ALL, true, filter == Filter::All, count(None));
        chip(id::WINDOWS, on(Place::Windows), filter == Filter::Place(Place::Windows), count(Some(Place::Windows)));
        chip(id::OWN, store.own().next().is_some(), own_on, own_count);
        if store.own().next().is_none() {
            shown.push(id::ADD);
        }
        let google = count(Some(Place::Google));
        self.button(id::GOOGLE).set_on(filter == Filter::Place(Place::Google));
        self.button(id::GOOGLE).set_note(thousands(google));
        if on(Place::Google) {
            shown.push(id::GOOGLE);
        }
        shown
    }

    fn notice(&self) -> Option<Notice> {
        let say = |title: &str, text: &str, buttons| Some(Notice { title: title.into(), text: text.into(), buttons });
        let store = self.store.borrow();
        if let Filter::One(id) = self.filter.get()
            && let Some(source) = store.get(id).filter(|x| x.state == State::Missing)
        {
            let text = format!("{} không còn ở chỗ cũ. Cắm lại ổ đĩa rồi đọc lại.", source.name());
            return say("Không thấy thư mục này", &text, [Some(("Đọc lại", Next::Reread(id))), Some(("Mở Nguồn font", Next::Sources))]);
        }
        let usable = store.list.iter().any(|x| x.usable().is_some());
        match &*self.stage.borrow() {
            Stage::Empty | Stage::Found => None,
            _ if !usable && store.reading().is_some() => say("Đang đọc font lần đầu", "Những lần sau app mở ra là tìm được ngay.", [None, None]),
            _ if !usable => say("Chưa có font để tìm", "Bật ít nhất một nguồn font, hoặc thêm thư mục font riêng.", [Some(("Mở Nguồn font", Next::Sources)), None]),
            Stage::Busy => say("Đang đọc chữ trong ảnh…", "", [None, None]),
            Stage::Nothing if self.filter.get() != Filter::All => say(
                "Không có font giống trong nguồn này",
                "Dòng chữ này không khớp font nào ở nguồn đang chọn.",
                [Some(("Tìm trong tất cả nguồn", Next::Everywhere)), None],
            ),
            Stage::Nothing => say(
                "Chưa có font nào giống",
                "Sửa lại chữ trong ảnh cho đúng rồi tìm lại, hoặc thêm thư mục font riêng.",
                [Some(("Thêm thư mục", Next::AddFolder)), None],
            ),
            Stage::Failed(why) => say(why, "Gõ dòng chữ đó vào ô “Chữ trong ảnh” để tìm, hoặc kéo chuột khoanh sát một dòng khác.", [Some(("Mở ảnh khác", Next::OpenPhoto)), None]),
        }
    }

    // ---- Ve ----

    fn paint(&self) {
        let (window, s, layout) = (self.window.get(), self.s.get(), self.layout.get());
        let view = self.view.borrow();
        let hair = s.px(1.0).max(1);
        let focused = ui::has_focus(self.edit.get());
        let notice = self.notice();
        ui::paint(window, 256, |canvas| {
            canvas.clear(SURFACE);
            canvas.fill_area(Area::new(0, layout.toolbar.bottom() - hair, layout.toolbar.w, hair), BORDER);
            let Some(view) = view.as_ref() else {
                self.paint_empty(canvas, layout.right);
                return;
            };
            canvas.fill_area(layout.well, BACKGROUND);
            view.paint(canvas, s);
            let words = layout.words;
            canvas.fill_area(words, SURFACE);
            canvas.fill_area(Area { h: hair, ..words }, BORDER);
            canvas.fill_area(Area::new(words.right(), layout.toolbar.bottom(), hair, words.bottom() - layout.toolbar.bottom()), BORDER);
            let label = Area::new(layout.field.x, words.y + s.px(14.0), layout.field.w, s.px(20.0));
            ui::line(canvas, "Chữ trong ảnh", label, s.font(13.0, true), FOREGROUND);
            ui::draw_field(canvas, layout.field, focused, s);
            let hint = Area::new(layout.field.x, layout.field.bottom() + s.px(8.0), layout.field.w, s.px(18.0));
            ui::line(canvas, "Sửa nếu app đọc sai, chữ đúng thì tìm chuẩn hơn.", hint, s.font(12.0, false), MUTED);
            self.paint_progress(canvas, layout.progress);
            if layout.remark.h > 0 {
                ui::line(canvas, "Chưa có font nào thật giống. Đây là các font gần nhất.", layout.remark, s.font(13.0, false), MUTED);
            }
            if let Some(notice) = &notice {
                self.paint_notice(canvas, layout.right, notice);
            }
        });
    }

    fn paint_progress(&self, canvas: &mut Canvas, area: Area) {
        let store = self.store.borrow();
        let Some((source, done, total)) = store.reading().filter(|_| area.h > 0) else { return };
        let s = self.s.get();
        ui::draw_box(canvas, area, 12.0, s, BACKGROUND, None);
        let place = source.short_name();
        let text = format!("Đang đọc font trong {place}: {} / {}. Kết quả sẽ tự bổ sung.", thousands(done), thousands(total));
        let inside = Area::new(area.x + s.px(12.0), area.y + s.px(10.0), area.w - s.px(24.0), s.px(20.0));
        ui::line(canvas, &text, inside, s.font(13.0, false), FOREGROUND);
        let bar = Area::new(inside.x, area.bottom() - s.px(14.0), inside.w, s.px(4.0));
        ui::draw_box(canvas, bar, 2.0, s, BORDER_STRONG, None);
        let part = (bar.w as i64 * done as i64 / total.max(1) as i64) as i32;
        if part > 0 {
            ui::draw_box(canvas, Area { w: part.max(bar.h), ..bar }, 2.0, s, PRIMARY, None);
        }
    }

    fn paint_notice(&self, canvas: &mut Canvas, area: Area, notice: &Notice) {
        let s = self.s.get();
        let middle = area.y + area.h / 2;
        let title = Area::new(area.x + s.px(24.0), middle - s.px(52.0), area.w - s.px(48.0), s.px(24.0));
        ui::centered(canvas, &notice.title, title, s.font(16.0, true), FOREGROUND);
        let width = s.px(400.0).min(title.w);
        let text = Area::new(area.x + (area.w - width) / 2, title.bottom() + s.px(6.0), width, s.px(42.0));
        canvas.text(&notice.text, text, s.font(14.0, false), MUTED, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    }

    fn paint_empty(&self, canvas: &mut Canvas, content: Area) {
        let s = self.s.get();
        let pad = 24.0 * s.0;
        let (x, y) = (content.x as f32 + pad, content.y as f32 + pad);
        let frame = rounded(x, y, content.w as f32 - pad * 2.0, content.h as f32 - pad * 2.0, 12.0 * s.0);
        canvas.stroke(&frame, BORDER_STRONG, 1.5 * s.0, Some((6.0 * s.0, 5.0 * s.0, 0.0)));
        let middle = content.y + content.h / 2;
        let logo = Area::new(content.x + (content.w - s.px(56.0)) / 2, middle - s.px(108.0), s.px(56.0), s.px(56.0));
        canvas.fill(&circle((logo.x + logo.w / 2) as f32, (logo.y + logo.h / 2) as f32, 28.0 * s.0), SELECTED);
        draw_logo(canvas, logo.grow(-s.px(14.0)), PRIMARY);
        let row = |top: f32, height: f32| Area::new(content.x + s.px(32.0), middle + s.px(top), content.w - s.px(64.0), s.px(height));
        ui::centered(canvas, "Thả ảnh có chữ vào đây", row(-32.0, 28.0), s.font(20.0, true), FOREGROUND);
        ui::centered(canvas, "JPG, PNG, WebP, BMP, TIFF. Ảnh chỉ xử lý trên máy này.", row(2.0, 20.0), s.font(14.0, false), MUTED);
    }

    fn show_overlay(&self, on: bool) {
        let (overlay, window) = (self.overlay.get(), self.window.get());
        ui::show(overlay, on);
        let _ = unsafe {
            if on {
                SetWindowPos(overlay, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok()
            } else {
                // Nut nam duoi tam phu phai tu ve lai.
                RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN).as_bool()
            }
        };
    }

    // ---- Thong bao ----

    pub fn say(&self, text: impl Into<String>) {
        let (text, toast, s) = (text.into(), self.toast.window.get(), self.s.get());
        let over = ui::screen_area(self.window.get());
        let width = (text_size(&text, s.font(14.0, false)).0 + s.px(40.0)).min(over.w - s.px(48.0));
        self.toast.text.replace(text);
        ui::place(toast, Area::new(over.x + (over.w - width) / 2, over.bottom() - s.px(32.0 + 44.0), width, s.px(44.0)));
        ui::show(toast, true);
        ui::refresh(toast, None);
        unsafe { SetTimer(Some(self.window.get()), TOAST_TIMER, 4000, None) };
    }

    fn hush(&self) {
        let _ = unsafe { KillTimer(Some(self.window.get()), TOAST_TIMER) };
        ui::show(self.toast.window.get(), false);
    }

    fn complain(&self, result: Result<()>) {
        if let Err(error) = result {
            self.say(format!("{error:#}"));
        }
    }

    // ---- Anh ----

    fn take_files(&self, files: Vec<PathBuf>) {
        let folders: Vec<PathBuf> = files.iter().filter(|f| f.is_dir()).cloned().collect();
        if !folders.is_empty() {
            folders.into_iter().for_each(|f| self.add_source(f));
        } else if let Some(photo) = files.into_iter().find(|f| win::is_photo(f)) {
            self.load(move || Photo::open(&photo));
        } else {
            self.say("File này không phải ảnh. App đọc được JPG, PNG, WebP, BMP, TIFF.");
        }
    }

    /// Doc anh roi tim cac dong chu, deu o luong nen.
    fn load(&self, job: impl FnOnce() -> Result<Photo> + Send + 'static) {
        let turn = self.photo.get() + 1;
        self.photo.set(turn);
        std::thread::spawn(move || match guarded(job) {
            Ok(photo) => {
                let photo = Arc::new(photo);
                let shown = photo.clone();
                on_ui(move |main| main.photo_ready(turn, shown));
                let (lines, straight) = guarded(|| ocr::read(&photo)).unwrap_or_default();
                on_ui(move |main| main.lines_ready(turn, lines, straight));
            }
            Err(error) => on_ui(move |main| {
                if main.photo.get() == turn {
                    main.say(format!("{error:#}"));
                }
            }),
        });
    }

    fn photo_ready(&self, turn: u64, photo: Arc<Photo>) {
        if self.photo.get() != turn {
            return;
        }
        self.view.replace(Some(View::new(photo)));
        self.ask.replace(None);
        self.search.set(self.search.get() + 1);
        self.stage.replace(Stage::Busy);
        self.put_text("");
        self.arrange();
    }

    fn lines_ready(&self, turn: u64, lines: Vec<Line>, straight: Option<Photo>) {
        if self.photo.get() != turn {
            return;
        }
        let chosen = ocr::main_line(&lines);
        let ask = {
            let mut view = self.view.borrow_mut();
            let Some(view) = view.as_mut() else { return };
            if view.own.is_some() {
                // Nguoi dung da tu khoanh trong luc cho doc chu: giu nguyen buc anh ho dang nhin.
                if straight.is_none() {
                    view.lines = lines;
                }
                None
            } else {
                match straight {
                    Some(photo) => view.turn(Arc::new(photo), lines),
                    None => view.lines = lines,
                }
                view.chosen = chosen;
                let line = chosen.map(|i| view.lines[i].clone());
                let whole = Line { text: String::new(), region: view.photo.whole() };
                line.or(Some(whole))
            }
        };
        self.arrange();
        if let Some(line) = ask {
            self.start(Ask { region: line.region, text: line.text, typed: false, look: false });
        }
    }

    fn choose_line(&self, index: usize) {
        let line = {
            let mut view = self.view.borrow_mut();
            let Some(view) = view.as_mut() else { return };
            view.chosen = Some(index);
            view.own = None;
            view.lines.get(index).cloned()
        };
        ui::refresh(self.window.get(), Some(self.layout.get().well));
        if let Some(line) = line {
            self.start(Ask { region: line.region, text: line.text, typed: false, look: false });
        }
    }

    fn choose_region(&self, region: Region) {
        if let Some(view) = self.view.borrow_mut().as_mut() {
            view.own = Some(region);
        }
        ui::refresh(self.window.get(), Some(self.layout.get().well));
        self.start(Ask { region, text: String::new(), typed: false, look: true });
    }

    fn put_text(&self, text: &str) {
        if ui::text_of(self.edit.get()) != text {
            self.quiet.set(true);
            ui::set_text(self.edit.get(), text);
            self.quiet.set(false);
        }
    }

    // ---- Tim ----

    fn start(&self, ask: Ask) {
        self.ask.replace(Some(ask));
        self.search_again();
    }

    fn only(&self) -> Option<Vec<u32>> {
        let store = self.store.borrow();
        let ids = |place| store.list.iter().filter(|x| x.place == place).map(|x| x.id).collect();
        match self.filter.get() {
            Filter::All => None,
            Filter::Place(place) => Some(ids(place)),
            Filter::One(id) => Some(vec![id]),
        }
    }

    /// Font hoac nguon vua doi: tim lai ma khong lam mat dong nguoi dung dang chon.
    fn search_more(&self) {
        self.search_again();
        self.more.set(true);
    }

    fn search_again(&self) {
        self.more.set(false);
        let Some(ask) = self.ask.borrow().clone() else { return };
        let Some(photo) = self.view.borrow().as_ref().map(|v| v.photo.clone()) else { return };
        let turn = self.search.get() + 1;
        self.search.set(turn);
        let sources: Vec<_> = self.store.borrow().list.iter().filter_map(|x| x.usable()).collect();
        let only = self.only();
        let nothing = sources.is_empty() || only.as_ref().is_some_and(|ids| sources.iter().all(|x| !ids.contains(&x.0)));
        if nothing {
            self.enter(Stage::Nothing);
            return;
        }
        let s = self.s.get();
        let room = (self.layout.get().right.w.max(s.px(400.0)) - s.px(16.0 * 2.0 + 12.0 * 2.0 + 88.0)).max(s.px(200.0));
        self.desk.ask(Job {
            turn,
            photo,
            region: ask.region,
            text: ask.text,
            typed: ask.typed,
            look: ask.look,
            sources,
            only,
            cap: 24.0 * s.0,
            room: (room as usize, s.px(SAMPLE_HEIGHT) as usize),
        });
        // Dang co ket qua thi giu nguyen toi khi co ket qua moi, khong nhay man hinh.
        if *self.stage.borrow() != Stage::Found {
            self.enter(Stage::Busy);
        }
    }

    fn enter(&self, stage: Stage) {
        if stage != Stage::Found {
            self.list().set_rows(Vec::new(), false);
        }
        self.stage.replace(stage);
        self.arrange();
    }

    pub fn answered(&self, answer: Answer) {
        if self.search.get() != answer.turn {
            return;
        }
        let typed = self.ask.borrow().as_ref().is_some_and(|a| a.typed);
        if let Some(ask) = self.ask.borrow_mut().as_mut().filter(|a| a.look) {
            // Da doc chu trong vung khoanh, lan sau khong doc lai.
            (ask.look, ask.region, ask.text) = (false, answer.region, answer.text.clone());
        }
        // Khung OCR chi trum mot khuc chu, app da mo rong ra ca dong.
        let grown = self.ask.borrow_mut().as_mut().is_some_and(|a| std::mem::replace(&mut a.region, answer.region) != answer.region);
        if let Some(view) = self.view.borrow_mut().as_mut()
            && (grown || view.own.is_some())
        {
            view.own = Some(answer.region);
            if let Some((photo, lines)) = answer.straight {
                view.turn(photo, lines);
            }
        }
        if !typed {
            self.put_text(&answer.text);
        }
        match answer.rows {
            Err(error) => self.enter(Stage::Failed(format!("{error:#}"))),
            Ok(rows) if rows.is_empty() => self.enter(Stage::Nothing),
            Ok(rows) => {
                let shown = {
                    let store = self.store.borrow();
                    rows.into_iter()
                        .filter_map(|row| {
                            let source = store.get(row.source)?;
                            let origin = match source.place {
                                Place::Own => source.inside(&row.file),
                                _ => source.name(),
                            };
                            Some(Shown { place: source.place, origin, row })
                        })
                        .collect()
                };
                self.list().set_rows(shown, self.more.get());
                self.enter(Stage::Found);
            }
        }
    }

    fn typed(&self) {
        if self.quiet.get() {
            return;
        }
        if let Some(ask) = self.ask.borrow_mut().as_mut() {
            ask.text = ui::text_of(self.edit.get());
            // Xoa het chu thi de app tu doc lai.
            ask.typed = !ask.text.trim().is_empty();
        }
        // Cho go xong mot nhip roi moi tim.
        unsafe { SetTimer(Some(self.window.get()), TYPE_TIMER, 220, None) };
    }

    fn set_filter(&self, filter: Filter) {
        if self.filter.replace(filter) != filter {
            self.arrange();
            self.search_again();
        }
    }

    // ---- Nguon font ----

    pub fn scanning(&self, id: u32, done: usize, total: usize) {
        let started = {
            let mut store = self.store.borrow_mut();
            let Some(source) = store.get_mut(id) else { return };
            let before = std::mem::replace(&mut source.state, State::Reading(done, total));
            !matches!(before, State::Reading(..))
        };
        if started {
            self.arrange();
        }
        ui::refresh(self.window.get(), Some(self.layout.get().progress));
        self.dialog_changed(false);
    }

    pub fn scanned(&self, id: u32, found: Scanned) {
        let (changed, trouble) = {
            let mut store = self.store.borrow_mut();
            let Some(source) = store.get_mut(id) else { return };
            let before = source.usable().is_some();
            let mut trouble = None;
            let mut fresh = false;
            match found {
                Scanned::Missing => source.state = State::Missing,
                Scanned::Done(result) => {
                    source.state = State::Ready;
                    match result {
                        Ok(Some(index)) => (source.index, fresh) = (Some(Arc::new(index)), true),
                        Ok(None) => {}
                        Err(error) => trouble = Some(format!("Không đọc được {}: {error:#}", source.name())),
                    }
                }
            }
            (fresh || before != source.usable().is_some(), trouble)
        };
        if let Some(text) = trouble {
            self.say(text);
        }
        self.dialog_changed(false);
        self.arrange();
        if changed {
            self.search_more();
        }
    }

    fn save_prefs(&self) {
        let prefs = self.store.borrow().prefs();
        self.complain(prefs.save());
    }

    fn dialog_changed(&self, rebuild: bool) {
        let dialog = self.dialog.borrow().clone();
        if let Some(dialog) = dialog {
            if rebuild { dialog.rebuild() } else { dialog.update() }
        }
    }

    fn add_source(&self, folder: PathBuf) {
        let added = self.store.borrow_mut().add(folder);
        match added {
            Ok(_) => {
                self.save_prefs();
                self.dialog_changed(true);
                self.arrange();
                self.search_more();
            }
            Err(why) => self.say(why),
        }
    }

    pub fn pick_source(&self, owner: HWND) {
        match win::pick_folder(owner) {
            Ok(Some(folder)) => self.add_source(folder),
            Ok(None) => {}
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    pub fn remove_source(&self, id: u32) {
        self.store.borrow_mut().remove(id);
        self.save_prefs();
        self.sources_changed();
        self.dialog_changed(true);
    }

    /// Tra ve trang thai moi cua cong tac.
    pub fn toggle_source(&self, id: u32) -> bool {
        let on = {
            let mut store = self.store.borrow_mut();
            let Some(source) = store.get_mut(id) else { return false };
            source.on = !source.on;
            source.on
        };
        self.save_prefs();
        self.sources_changed();
        on
    }

    fn sources_changed(&self) {
        // Nguon dang loc vua bi tat hoac bo thi quay ve tat ca.
        let alive = {
            let store = self.store.borrow();
            match self.filter.get() {
                Filter::All => true,
                Filter::Place(place) => store.list.iter().any(|x| x.on && x.place == place),
                Filter::One(id) => store.get(id).is_some_and(|x| x.on),
            }
        };
        if !alive {
            self.filter.set(Filter::All);
        }
        self.arrange();
        self.search_more();
    }

    pub fn rescan(&self, id: u32) {
        self.store.borrow_mut().scan(id);
    }

    fn open_dialog(&self) {
        let Some(me) = self.me.upgrade() else { return };
        match Dialog::open(me) {
            Ok(dialog) => drop(self.dialog.replace(Some(dialog))),
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    pub fn dialog_closed(&self) {
        self.dialog.replace(None);
    }

    fn own_menu(&self) {
        let (entries, ids) = {
            let store = self.store.borrow();
            let filter = self.filter.get();
            let total: usize = store.own().filter(|x| x.on).map(|x| x.count()).sum();
            let mut entries = vec![Entry { text: "Tất cả thư mục riêng".into(), note: thousands(total), checked: filter == Filter::Place(Place::Own) }];
            let mut ids = Vec::new();
            for source in store.own().filter(|x| x.on) {
                let note = if source.state == State::Missing { "Không thấy".into() } else { thousands(source.count()) };
                entries.push(Entry { text: source.name(), note, checked: filter == Filter::One(source.id) });
                ids.push(source.id);
            }
            entries.extend([Entry::new(""), Entry::new("Thêm thư mục…")]);
            (entries, ids)
        };
        let chip = ui::screen_area(self.button(id::OWN).window);
        let at = (chip.x, chip.bottom() + self.s.get().px(4.0));
        match ui::menu(self.window.get(), &entries, at, false) {
            Some(0) => self.set_filter(Filter::Place(Place::Own)),
            Some(n) if n <= ids.len() => self.set_filter(Filter::One(ids[n - 1])),
            Some(_) => self.pick_source(self.window.get()),
            None => {}
        }
    }

    // ---- Lenh ----

    fn copy_name(&self, name: Option<String>) {
        let Some(name) = name else { return };
        match win::copy_text(self.window.get(), &name) {
            Ok(()) => self.say(format!("Đã copy: {name}")),
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    fn paste(&self) {
        match win::paste(self.window.get()) {
            Ok(pasted) => self.load(move || pasted.decode()),
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    fn open_photo(&self) {
        match win::pick_photo(self.window.get()) {
            Ok(Some(file)) => self.take_files(vec![file]),
            Ok(None) => {}
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    /// An cua so truoc, cho Windows ve lai phan bi che roi moi chup.
    fn shoot(&self) {
        self.hush();
        let _ = unsafe { ShowWindow(self.window.get(), SW_HIDE) };
        unsafe { SetTimer(Some(self.window.get()), SHOOT_TIMER, 220, None) };
    }

    fn shoot_now(&self) {
        let Some(me) = self.me.upgrade() else { return };
        let opened = capture::open(move |photo| {
            me.come_back();
            if let Some(photo) = photo {
                me.load(move || Ok(photo));
            }
        });
        if let Err(error) = opened {
            self.come_back();
            self.say(format!("{error:#}"));
        }
    }

    fn come_back(&self) {
        unsafe {
            let _ = ShowWindow(self.window.get(), SW_SHOW);
            let _ = SetForegroundWindow(self.window.get());
        }
    }

    fn install(&self) {
        let Some((name, file)) = self.list().current() else { return };
        match win::install_font(self.window.get(), &file) {
            Ok(()) => {
                self.say(format!("Đã nhờ Windows cài {name}"));
                unsafe { SetTimer(Some(self.window.get()), INSTALL_TIMER, 2000, None) };
            }
            Err(error) => self.say(format!("{error:#}")),
        }
    }

    fn follow(&self, next: Option<Next>) {
        match next {
            Some(Next::OpenPhoto) => self.open_photo(),
            Some(Next::Everywhere) => self.set_filter(Filter::All),
            Some(Next::AddFolder) => self.pick_source(self.window.get()),
            Some(Next::Sources) => self.open_dialog(),
            Some(Next::Reread(id)) => self.rescan(id),
            None => {}
        }
    }

    fn command(&self, id: u16, l: LPARAM) {
        match id {
            id::SHOOT | id::EMPTY_SHOOT => self.shoot(),
            id::OPEN | id::EMPTY_OPEN => self.open_photo(),
            id::PASTE | id::EMPTY_PASTE => self.paste(),
            id::SOURCES => self.open_dialog(),
            id::ALL => self.set_filter(Filter::All),
            id::WINDOWS => self.set_filter(Filter::Place(Place::Windows)),
            id::GOOGLE => self.set_filter(Filter::Place(Place::Google)),
            id::OWN => self.own_menu(),
            id::ADD => self.pick_source(self.window.get()),
            id::FIRST => self.follow(self.next.get()[0]),
            id::SECOND => self.follow(self.next.get()[1]),
            list::COPY => self.copy_name(self.list().current().map(|c| c.0)),
            list::COPY_ROW => self.copy_name(self.list().title_at(l.0 as usize)),
            list::REVEAL => {
                if let Some((_, file)) = self.list().current() {
                    win::show_in_explorer(file.parent().unwrap_or(&file), Some(&file));
                }
            }
            list::INSTALL => self.install(),
            list::GET => {
                if let Some(family) = self.list().family() {
                    self.complain(win::open_google_font(self.window.get(), &family));
                }
            }
            _ => {}
        }
    }

    fn picked(&self, picked: Option<Picked>) {
        ui::refresh(self.window.get(), Some(self.layout.get().well));
        match picked {
            Some(Picked::Line(index)) => self.choose_line(index),
            Some(Picked::Region(region)) => self.choose_region(region),
            None => {}
        }
    }

    /// Phim tat cua cua so chinh, xem truoc khi tin nhan toi control dang co tieu diem.
    fn before(&self, message: &MSG) -> bool {
        let root = unsafe { GetAncestor(message.hwnd, GA_ROOT) };
        let dialog = self.dialog.borrow().clone();
        if let Some(dialog) = dialog.filter(|d| d.window.get() == root) {
            return dialog.key(message);
        }
        let window = self.window.get();
        if message.message != WM_KEYDOWN || root != window || !unsafe { IsWindowEnabled(window) }.as_bool() {
            return false;
        }
        let key = VIRTUAL_KEY(message.wParam.0 as u16);
        let edit = self.edit.get();
        let typing = message.hwnd == edit;
        if ui::held(VK_CONTROL) {
            match key.0 as u8 {
                b'O' => self.open_photo(),
                b'V' if !typing || win::has_picture() => self.paste(),
                b'C' if !typing || !has_selection(edit) => self.copy_name(self.list().current().map(|c| c.0)),
                b'A' if typing => ui::select_all(edit),
                _ => return false,
            }
            return true;
        }
        match key {
            VK_TAB => ui::move_focus(window, ui::held(VK_SHIFT)),
            VK_UP => self.list().step(-1),
            VK_DOWN => self.list().step(1),
            VK_PRIOR => self.list().step(-4),
            VK_NEXT => self.list().step(4),
            VK_ESCAPE => {
                self.hush();
                if let Some(view) = self.view.borrow_mut().as_mut() {
                    view.cancel();
                }
                ui::release();
                ui::refresh(window, Some(self.layout.get().well));
            }
            VK_RETURN if ui::enter_clicks(message) => {}
            VK_RETURN if typing => self.search_again(),
            VK_RETURN => self.copy_name(self.list().current().map(|c| c.0)),
            _ => return false,
        }
        true
    }
}

fn has_selection(edit: HWND) -> bool {
    let (mut start, mut end) = (0u32, 0u32);
    unsafe { SendMessageW(edit, EM_GETSEL, Some(WPARAM(&raw mut start as usize)), Some(LPARAM(&raw mut end as isize))) };
    start != end
}

impl Window for Main {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        if self.window.get().is_invalid() {
            return None;
        }
        let s = self.s.get();
        match message {
            TASK => {
                let tasks = std::mem::take(&mut *lock(&TASKS));
                tasks.into_iter().for_each(|task| task(self));
            }
            WM_PAINT => self.paint(),
            WM_SIZE => {
                self.hush();
                self.arrange();
            }
            WM_MOVE => self.hush(),
            WM_GETMINMAXINFO => {
                let least = self.outer(844.0, 561.0);
                unsafe { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: least.0, y: least.1 } };
            }
            WM_DPICHANGED => {
                self.s.set(Scale::of(window));
                ui::set_edit_font(self.edit.get(), self.s.get().font(14.0, false));
                ui::place(window, Area::from(unsafe { *(l.0 as *const RECT) }));
                self.arrange();
                // Chu mau phai ve lai cho net voi ti le moi.
                self.search_more();
            }
            WM_COMMAND if w.0 as u16 == id::EDIT => match (w.0 >> 16) as u32 {
                EN_CHANGE => self.typed(),
                EN_SETFOCUS | EN_KILLFOCUS => ui::refresh(window, Some(self.layout.get().field.grow(s.px(3.0)))),
                _ => {}
            },
            WM_COMMAND => self.command(w.0 as u16, l),
            WM_TIMER => {
                if w.0 == TOAST_TIMER {
                    self.hush();
                    return Some(0);
                }
                let _ = unsafe { KillTimer(Some(window), w.0) };
                match w.0 {
                    TYPE_TIMER => self.search_again(),
                    SHOOT_TIMER => self.shoot_now(),
                    INSTALL_TIMER => self.rescan_windows(),
                    _ => {}
                }
            }
            WM_FONTCHANGE => {
                unsafe { SetTimer(Some(window), INSTALL_TIMER, 1500, None) };
            }
            WM_ACTIVATE if w.0 & 0xFFFF != 0 && self.scanned_at.get().elapsed() > Duration::from_secs(60) => {
                // Quay lai app sau mot luc: co the vua chep them font. Khong co gi doi thi chi mat vai mili giay.
                self.scanned_at.set(Instant::now());
                self.store.borrow_mut().scan_all();
                return None;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                ui::by_mouse();
                let (x, y) = ui::mouse(l);
                if self.layout.get().field.has(x, y) {
                    ui::focus(self.edit.get());
                    return Some(0);
                }
                ui::focus(window);
                if self.view.borrow_mut().as_mut().is_some_and(|v| v.press(x, y)) {
                    ui::capture(window);
                }
            }
            WM_MOUSEMOVE => {
                ui::track_leave(window);
                let (x, y) = ui::mouse(l);
                if self.view.borrow_mut().as_mut().is_some_and(|v| v.point(x, y)) {
                    ui::refresh(window, Some(self.layout.get().well));
                }
            }
            WM_MOUSELEAVE => {
                if self.view.borrow_mut().as_mut().is_some_and(|v| v.hover.take().is_some()) {
                    ui::refresh(window, Some(self.layout.get().well));
                }
            }
            WM_LBUTTONUP => {
                let picked = self.view.borrow_mut().as_mut().and_then(|v| v.release(s));
                ui::release();
                self.picked(picked);
            }
            WM_CAPTURECHANGED => {
                if let Some(view) = self.view.borrow_mut().as_mut() {
                    view.cancel();
                }
            }
            WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT && w.0 == window.0 as usize => {
                let (x, y) = ui::pointer(window);
                let shape = {
                    let view = self.view.borrow();
                    match view.as_ref() {
                        Some(v) if v.hover.is_some() => IDC_HAND,
                        Some(v) if v.place.has(x, y) => IDC_CROSS,
                        _ if self.layout.get().field.has(x, y) => IDC_IBEAM,
                        _ => IDC_ARROW,
                    }
                };
                ui::set_pointer(shape);
                return Some(1);
            }
            WM_MOUSEWHEEL => {
                let (x, _) = ui::mouse(l);
                if x >= ui::on_screen(window, self.layout.get().right.x, 0).0 {
                    self.list().wheel((w.0 >> 16) as i16 as i32);
                }
            }
            WM_DESTROY => unsafe {
                let _ = RevokeDragDrop(window);
                PostQuitMessage(0);
            },
            _ => return None,
        }
        Some(0)
    }
}

impl Main {
    fn rescan_windows(&self) {
        let id = self.store.borrow().list.iter().find(|x| x.place == Place::Windows).map(|x| x.id);
        if let Some(id) = id {
            self.rescan(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_dem_kieu_viet_nam() {
        assert_eq!([0, 12, 818, 5395, 1_234_567].map(thousands), ["0", "12", "818", "5.395", "1.234.567"]);
    }
}
