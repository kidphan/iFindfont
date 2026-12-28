//! Viec nho nho he thong: clipboard, hop thoai, tha file vao cua so, cai font, luu cai dat.

use crate::canvas::Area;
use anyhow::{Context, Result, bail, ensure};
use ifindfont_core::photo::{EXTENSIONS, Photo};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_DIB, CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    DragQueryFileW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, HDROP, IFileOpenDialog, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, MB_ICONERROR, MessageBoxW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNORMAL,
};
use windows::core::{HSTRING, PCWSTR, Ref, implement, w};

// ---- Clipboard ----

struct Clipboard;

impl Clipboard {
    fn open(owner: HWND) -> Result<Self> {
        // App khac co the dang giu clipboard; thu lai trong khoang nua giay.
        for _ in 0..25 {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        bail!("Clipboard đang bị ứng dụng khác giữ, thử lại sau giây lát")
    }

    fn read(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let source = GlobalLock(memory);
            if source.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(source.cast::<u8>(), GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn copy_text(owner: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _board = Clipboard::open(owner)?;
    unsafe {
        EmptyClipboard()?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).context("Không đủ bộ nhớ để copy")?;
        let target = GlobalLock(memory);
        ensure!(!target.is_null(), "Không đủ bộ nhớ để copy");
        std::ptr::copy_nonoverlapping(wide.as_ptr(), target.cast(), wide.len());
        let _ = GlobalUnlock(memory);
        // Thanh cong thi Windows giu vung nho nay, that bai thi phai tu giai phong.
        if let Err(error) = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(error.into());
        }
    }
    Ok(())
}

/// Thu lay duoc tu clipboard. Phan giai ma nang nen de luong nen lam.
pub enum Pasted {
    File(PathBuf),
    Picture(Vec<u8>),
    Bitmap(Vec<u8>),
}

pub fn has_picture() -> bool {
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    [CF_HDROP.0 as u32, png, CF_DIB.0 as u32].iter().any(|f| unsafe { IsClipboardFormatAvailable(*f) }.is_ok())
}

pub fn paste(owner: HWND) -> Result<Pasted> {
    let board = Clipboard::open(owner)?;
    if let Ok(data) = unsafe { GetClipboardData(CF_HDROP.0 as u32) }
        && let Some(file) = files_in(HDROP(data.0)).into_iter().find(|f| is_photo(f))
    {
        return Ok(Pasted::File(file));
    }
    if let Some(png) = board.read(unsafe { RegisterClipboardFormatW(w!("PNG")) }) {
        return Ok(Pasted::Picture(png));
    }
    board.read(CF_DIB.0 as u32).map(Pasted::Bitmap).context("Clipboard chưa có ảnh. Copy ảnh rồi dán lại.")
}

impl Pasted {
    pub fn decode(self) -> Result<Photo> {
        match self {
            Self::File(path) => Photo::open(&path),
            Self::Picture(bytes) => Photo::decode(bytes),
            Self::Bitmap(bytes) => decode_dib(&bytes),
        }
    }
}

/// CF_DIB la file BMP thieu 14 byte dau.
fn decode_dib(dib: &[u8]) -> Result<Photo> {
    let int = |at: usize| dib.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).context("Ảnh trong clipboard bị hỏng");
    let (header, width, height, format, colors) = (int(0)?, int(4)? as i32, int(8)? as i32, int(12)?, int(32)?);
    let (bits, compression) = (format >> 16, int(16)?);
    let masks = if compression == 3 && header == 40 { 12 } else { 0 };
    let palette = if colors > 0 { colors } else if bits <= 8 { 1 << bits } else { 0 };
    let start = header as u64 + masks + palette as u64 * 4;
    // Loai hay gap nhat. Nhieu app de kenh trong suot bang 0, nen bo qua kenh do.
    if bits == 32 && (compression == 0 || (compression == 3 && int(40)? == 0xFF_0000)) && width > 0 && height != 0 {
        let (w, h) = (width as usize, height.unsigned_abs() as usize);
        let bytes = dib.get(start as usize..).unwrap_or_default();
        let size = w.checked_mul(h).filter(|n| n.checked_mul(4).is_some_and(|n| bytes.len() >= n)).context("Ảnh trong clipboard bị hỏng")?;
        let mut pixels = Vec::with_capacity(size);
        for y in 0..h {
            let row = if height > 0 { h - 1 - y } else { y };
            pixels.extend(bytes[row * w * 4..][..w * 4].as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes(*p)));
        }
        return Photo::from_bgra(w, h, &pixels);
    }
    let mut file = Vec::with_capacity(dib.len() + 14);
    file.extend(b"BM");
    file.extend((dib.len() as u32 + 14).to_le_bytes());
    file.extend([0; 4]);
    file.extend((start as u32 + 14).to_le_bytes());
    file.extend(dib);
    Photo::decode(file)
}

// ---- Man hinh ----

/// Khung bao tat ca man hinh.
pub fn all_screens() -> Area {
    let get = |what| unsafe { GetSystemMetrics(what) };
    Area::new(get(SM_XVIRTUALSCREEN), get(SM_YVIRTUALSCREEN), get(SM_CXVIRTUALSCREEN), get(SM_CYVIRTUALSCREEN))
}

/// Man hinh dang co con tro.
pub fn screen_at_pointer() -> Area {
    unsafe {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcMonitor.into()
    }
}

/// Diem anh 0x00RRGGBB cua ca vung.
pub fn grab(area: Area) -> Result<Vec<u32>> {
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.w, area.h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, area.w, area.h, Some(screen), area.x, area.y, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: area.w,
                biHeight: -area.h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u32; (area.w * area.h) as usize];
        let rows = GetDIBits(memory, bitmap, 0, area.h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.context("Windows không cho chụp màn hình lúc này")?;
        ensure!(rows == area.h, "Không đủ bộ nhớ để chụp màn hình");
        Ok(pixels)
    }
}

/// Vung khong bi thanh tac vu che cua man hinh dang chua cua so.
pub fn work_area(window: HWND) -> Area {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) };
    info.rcWork.into()
}

// ---- Hop thoai ----

pub fn is_photo(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Bam Huy thi tra ve None.
fn pick(owner: HWND, title: &str, folder: bool) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetTitle(&HSTRING::from(title))?;
        if folder {
            dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        } else {
            dialog.SetOptions(FOS_FORCEFILESYSTEM)?;
            let pattern = HSTRING::from(EXTENSIONS.map(|e| format!("*.{e}")).join(";"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Ảnh"), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
        }
        if dialog.Show(Some(owner)).is_err() {
            return Ok(None);
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(HSTRING::from_wide(name.as_wide()).to_os_string());
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(path))
    }
}

pub fn pick_photo(owner: HWND) -> Result<Option<PathBuf>> {
    pick(owner, "Chọn ảnh có chữ", false)
}

pub fn pick_folder(owner: HWND) -> Result<Option<PathBuf>> {
    pick(owner, "Chọn thư mục chứa font", true)
}

/// Mo thu muc trong Explorer, danh dau san `file` neu co.
pub fn show_in_explorer(folder: &Path, file: Option<&Path>) {
    let mut command = std::process::Command::new("explorer.exe");
    match file {
        // Explorer doc nguyen dong lenh, nen phai tu dat dau nhay quanh duong dan.
        Some(file) => command.raw_arg(format!("/select,\"{}\"", file.display())),
        None => command.arg(folder),
    };
    let _ = command.spawn();
}

/// Nho chinh Windows cai font: dung lenh "Install" cua menu chuot phai, nen co hop hoi khi trung ten.
pub fn install_font(owner: HWND, file: &Path) -> Result<()> {
    let file = HSTRING::from(file.as_os_str());
    let done = unsafe { ShellExecuteW(Some(owner), w!("install"), &file, None, None, SW_SHOWNORMAL) };
    ensure!(done.0 as usize > 32, "Windows không cài được font này");
    Ok(())
}

/// Trang cua mot ho font. Chi ten font di ra ngoai, va chi khi nguoi dung bam nut.
fn google_page(family: &str) -> String {
    let name: String = family
        .bytes()
        .map(|b| match b {
            b' ' => "+".to_owned(),
            b if b.is_ascii_alphanumeric() || b"-_.".contains(&b) => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    format!("https://fonts.google.com/specimen/{name}")
}

pub fn open_google_font(owner: HWND, family: &str) -> Result<()> {
    let page = HSTRING::from(google_page(family));
    let done = unsafe { ShellExecuteW(Some(owner), w!("open"), &page, None, None, SW_SHOWNORMAL) };
    ensure!(done.0 as usize > 32, "Không mở được trình duyệt");
    Ok(())
}

pub fn alert(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("iFindfont"), MB_ICONERROR) };
}

// ---- Tha file vao cua so ----

#[implement(IDropTarget)]
pub struct DropZone {
    /// Dang keo file hop le tren cua so hay khong.
    pub hovering: Box<dyn Fn(bool)>,
    pub dropped: Box<dyn Fn(Vec<PathBuf>)>,
    pub accepts: std::cell::Cell<bool>,
}

fn files_in(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let length = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(HSTRING::from_wide(&name[..length]).to_os_string())
            })
            .collect()
    }
}

fn dropped_files(source: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let Ok(mut medium) = source.GetData(&format) else { return Vec::new() };
        let files = files_in(HDROP(medium.u.hGlobal.0));
        ReleaseStgMedium(&mut medium);
        files
    }
}

impl DropZone_Impl {
    fn answer(&self, effect: *mut DROPEFFECT) {
        if !effect.is_null() {
            unsafe { *effect = if self.accepts.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        }
    }
}

impl IDropTarget_Impl for DropZone_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.accepts.set(data.as_ref().is_some_and(|d| dropped_files(d).iter().any(|f| f.is_dir() || is_photo(f))));
        (self.hovering)(self.accepts.get());
        self.answer(effect);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.answer(effect);
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        (self.hovering)(false);
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        (self.hovering)(false);
        self.answer(effect);
        if let Some(data) = data.as_ref() {
            (self.dropped)(dropped_files(data));
        }
        Ok(())
    }
}

// ---- Cai dat ----

/// Noi luu cai dat va chi muc font.
pub fn home() -> PathBuf {
    std::env::var_os("IFINDFONT_HOME").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("iFindfont")
    })
}

/// Nho giua cac lan mo app. Moi dong mot muc `ten=gia tri`, sai dong nao thi bo dong do.
#[derive(Clone, PartialEq, Debug)]
pub struct Prefs {
    pub windows: bool,
    pub google: bool,
    /// Thu muc rieng va dang bat hay tat.
    pub folders: Vec<(PathBuf, bool)>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { windows: true, google: true, folders: Vec::new() }
    }
}

impl Prefs {
    pub fn load() -> Self {
        std::fs::read_to_string(home().join("cai_dat.txt")).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    /// Ghi ra file tam roi doi ten: mat dien giua chung cung khong mat danh sach thu muc.
    pub fn save(&self) -> Result<()> {
        let (folder, file) = (home(), home().join("cai_dat.txt"));
        std::fs::create_dir_all(&folder)?;
        std::fs::write(file.with_extension("tam"), self.text())?;
        std::fs::rename(file.with_extension("tam"), file).context("Không lưu được cài đặt")
    }

    fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.trim().split_once('=')) {
            match name {
                "font_windows" => prefs.windows = value != "0",
                "google_fonts" => prefs.google = value != "0",
                "thu_muc" | "thu_muc_tat" => {
                    let path = PathBuf::from(value);
                    if path.is_absolute() && prefs.folders.iter().all(|f| f.0 != path) {
                        prefs.folders.push((path, name == "thu_muc"));
                    }
                }
                _ => {}
            }
        }
        prefs
    }

    fn text(&self) -> String {
        let mut text = format!("font_windows={}\ngoogle_fonts={}\n", self.windows as u8, self.google as u8);
        for (path, on) in &self.folders {
            text += &format!("{}={}\n", if *on { "thu_muc" } else { "thu_muc_tat" }, path.display());
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dia_chi_trang_font_google() {
        assert_eq!(google_page("Great Vibes"), "https://fonts.google.com/specimen/Great+Vibes");
        assert_eq!(google_page("A&S 1/2"), "https://fonts.google.com/specimen/A%26S+1%2F2");
    }

    #[test]
    fn keo_tha_nhan_anh_va_thu_muc_khong_nhan_file_khac() {
        use std::{cell::RefCell, rc::Rc};
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let folder = std::env::temp_dir().join(format!("ifindfont_tha_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (photo, note) = (folder.join("Ảnh mẫu.jpg"), folder.join("ghi chu.txt"));
        std::fs::write(&photo, "x").unwrap();
        std::fs::write(&note, "x").unwrap();
        for (path, good) in [(&photo, true), (&folder, true), (&note, false)] {
            let (hover, got) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
            let (h, g) = (hover.clone(), got.clone());
            let zone: IDropTarget = DropZone {
                hovering: Box::new(move |on| h.borrow_mut().push(on)),
                dropped: Box::new(move |files| g.borrow_mut().extend(files)),
                accepts: Default::default(),
            }
            .into();
            let mut effect = DROPEFFECT_COPY;
            unsafe {
                let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).unwrap();
                let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).unwrap();
                zone.DragEnter(&data, MODIFIERKEYS_FLAGS(1), POINTL::default(), &mut effect).unwrap();
                assert_eq!((effect == DROPEFFECT_COPY, hover.borrow()[0]), (good, good), "{path:?}");
                zone.Drop(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect).unwrap();
            }
            assert_eq!((hover.borrow().last(), got.borrow().as_slice()), (Some(&false), std::slice::from_ref(path)));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn cai_dat_luu_roi_doc_lai_nhu_cu() {
        let prefs = Prefs { windows: false, google: true, folders: vec![(PathBuf::from(r"D:\Kho font=mới\Việt hoá"), true), (PathBuf::from(r"E:\UTM"), false)] };
        assert_eq!(Prefs::parse(&prefs.text()), prefs);
        assert_eq!(Prefs::parse("rac\n=\nthu_muc=khong_du\nla=1\n"), Prefs::default());
        assert_eq!(Prefs::parse("thu_muc=E:\\A\nthu_muc=E:\\A\n").folders.len(), 1);
    }

    #[test]
    fn doc_anh_dib_cac_loai() {
        // 2 x 2: hang tren do, xanh la; hang duoi xanh duong, trang.
        let want = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let head = |height: i32, bits: u16, compression: u32| {
            let mut dib = Vec::new();
            for v in [40u32, 2, height as u32, 1 | (bits as u32) << 16, compression, 0, 0, 0, 0, 0] {
                dib.extend(v.to_le_bytes());
            }
            dib
        };
        let (top, bottom) = ([0u8, 0, 255, 0, 0, 255, 0, 0], [255u8, 0, 0, 0, 255, 255, 255, 0]);
        let up = [head(2, 32, 0), bottom.to_vec(), top.to_vec()].concat();
        let down = [head(-2, 32, 0), top.to_vec(), bottom.to_vec()].concat();
        let masks = [0xFF_0000u32, 0xFF00, 0xFF].map(u32::to_le_bytes).concat();
        let masked = [head(2, 32, 3), masks, bottom.to_vec(), top.to_vec()].concat();
        let narrow = [head(2, 24, 0), vec![255, 0, 0, 255, 255, 255, 0, 0], vec![0, 0, 255, 0, 255, 0, 0, 0]].concat();
        for (name, dib) in [("32 bit", up), ("tren xuong", down), ("mat na", masked), ("24 bit", narrow)] {
            let photo = decode_dib(&dib).unwrap();
            assert_eq!((photo.width, photo.height, photo.rgb.as_slice()), (2, 2, &want[..]), "{name}");
        }
        assert!(decode_dib(&[1, 2, 3]).is_err());
        assert!(decode_dib(&head(2000, 32, 0)).is_err());
    }
}
