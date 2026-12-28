//! Cac nguon font: font Windows, tung thu muc rieng, bo Google Fonts kem theo app. Moi nguon mot chi muc.

use crate::win::{Prefs, home};
use crate::window::{Main, on_ui};
use anyhow::Result;
use ifindfont_core::index::{self, Index};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Windows,
    Own,
    Google,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Ready,
    /// Da xong bao nhieu tren tong so file phai doc.
    Reading(usize, usize),
    Missing,
}

pub struct Source {
    pub id: u32,
    pub place: Place,
    pub roots: Vec<PathBuf>,
    pub on: bool,
    pub index: Option<Arc<Index>>,
    pub state: State,
    stop: Arc<AtomicBool>,
}

impl Source {
    fn new(id: u32, place: Place, roots: Vec<PathBuf>, on: bool) -> Self {
        // Chi muc lan truoc mo ra trong chua toi mot mili giay, nen co ket qua ngay khong phai cho quet.
        let exists = roots.iter().any(|r| r.is_dir());
        let index = exists.then(|| index::load(&cache(), &roots)).flatten().map(Arc::new);
        let state = if exists { State::Ready } else { State::Missing };
        Self { id, place, roots, on, index, state, stop: Arc::default() }
    }

    pub fn count(&self) -> usize {
        if self.state == State::Missing { 0 } else { self.index.as_ref().map_or(0, |i| i.faces.len()) }
    }

    pub fn name(&self) -> String {
        match self.place {
            Place::Windows => "Font Windows".into(),
            Place::Google => "Google Fonts".into(),
            Place::Own => self.root().display().to_string(),
        }
    }

    /// Ten thu muc rieng, bo phan duong dan phia truoc.
    pub fn short_name(&self) -> String {
        match self.root().file_name() {
            Some(name) if self.place == Place::Own => name.to_string_lossy().into_owned(),
            _ => self.name(),
        }
    }

    pub fn root(&self) -> &Path {
        self.roots.first().map_or(Path::new(""), |r| r)
    }

    /// Noi chua mot font trong thu muc rieng, viet gon tu ten thu muc do: "Kho font\\UTM".
    pub fn inside(&self, file: &Path) -> String {
        let root = self.root();
        let base = root.parent().filter(|_| root.file_name().is_some()).unwrap_or(root);
        let folder = file.parent().unwrap_or(file);
        let short = folder.strip_prefix(base).unwrap_or(folder);
        if short.as_os_str().is_empty() { folder.display().to_string() } else { short.display().to_string() }
    }

    pub fn icon(&self) -> &'static str {
        icon(self.place)
    }

    /// Dung duoc de tim luc nay.
    pub fn usable(&self) -> Option<(u32, Arc<Index>)> {
        let index = self.index.as_ref().filter(|i| self.on && self.state != State::Missing && !i.faces.is_empty())?;
        Some((self.id, index.clone()))
    }
}

pub fn icon(place: Place) -> &'static str {
    match place {
        Place::Windows => "screen",
        Place::Own => "folder",
        Place::Google => "globe",
    }
}

fn cache() -> PathBuf {
    home().join("chi_muc")
}

fn windows_folders() -> Vec<PathBuf> {
    let folder = |name: &str, rest: &str| Some(PathBuf::from(std::env::var_os(name)?).join(rest));
    [folder("SystemRoot", "Fonts"), folder("LOCALAPPDATA", "Microsoft/Windows/Fonts")]
        .into_iter()
        .flatten()
        // Dau gach cheo nguoc, de duong dan hien ra dung kieu Windows.
        .map(|p| p.components().collect())
        .collect()
}

/// Bo font Google nam canh file exe; khong co thi app chi bo qua nguon nay. Luc thu thi chi bang IFINDFONT_GOOGLE.
fn google_folder() -> Option<PathBuf> {
    let folder = match std::env::var_os("IFINDFONT_GOOGLE") {
        Some(folder) => PathBuf::from(folder),
        None => std::env::current_exe().ok()?.parent()?.join("google_fonts"),
    };
    folder.is_dir().then_some(folder)
}

struct Task {
    id: u32,
    roots: Vec<PathBuf>,
    old: Option<Arc<Index>>,
    stop: Arc<AtomicBool>,
}

pub struct Store {
    pub list: Vec<Source>,
    next: u32,
    tasks: Sender<Task>,
}

impl Store {
    pub fn open(prefs: &Prefs) -> Self {
        let (tasks, queue) = channel();
        std::thread::spawn(move || scan_forever(queue));
        let mut store = Self { list: Vec::new(), next: 0, tasks };
        store.push(Place::Windows, windows_folders(), prefs.windows);
        for (folder, on) in &prefs.folders {
            store.push(Place::Own, vec![folder.clone()], *on);
        }
        if let Some(folder) = google_folder() {
            store.push(Place::Google, vec![folder], prefs.google);
        }
        store
    }

    fn push(&mut self, place: Place, roots: Vec<PathBuf>, on: bool) -> u32 {
        self.next += 1;
        self.list.push(Source::new(self.next, place, roots, on));
        self.next
    }

    pub fn prefs(&self) -> Prefs {
        let on = |place| self.list.iter().find(|s| s.place == place).is_none_or(|s| s.on);
        let folders = self.list.iter().filter(|s| s.place == Place::Own).map(|s| (s.root().to_path_buf(), s.on)).collect();
        Prefs { windows: on(Place::Windows), google: on(Place::Google), folders }
    }

    pub fn get(&self, id: u32) -> Option<&Source> {
        self.list.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Source> {
        self.list.iter_mut().find(|s| s.id == id)
    }

    pub fn own(&self) -> impl Iterator<Item = &Source> {
        self.list.iter().filter(|s| s.place == Place::Own)
    }

    /// Them thu muc rieng. Err la cau noi cho nguoi dung vi sao khong them.
    pub fn add(&mut self, folder: PathBuf) -> Result<u32, String> {
        let same = |a: &Path, b: &Path| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase();
        if let Some(old) = self.list.iter().find(|s| s.roots.iter().any(|r| same(r, &folder))) {
            return Err(if old.place == Place::Own { "Thư mục này đã có trong danh sách".into() } else { format!("{} đã là một nguồn sẵn có", old.name()) });
        }
        // Google Fonts luon dung cuoi.
        let id = self.push(Place::Own, vec![folder], true);
        self.list.sort_by_key(|s| s.place == Place::Google);
        self.scan(id);
        Ok(id)
    }

    pub fn remove(&mut self, id: u32) {
        if let Some(at) = self.list.iter().position(|s| s.id == id && s.place == Place::Own) {
            let source = self.list.remove(at);
            source.stop.store(true, Ordering::Relaxed);
            let roots = source.roots.clone();
            // Dong ban do bo nho truoc thi Windows moi cho xoa file chi muc.
            drop(source);
            index::forget(&cache(), &roots);
        }
    }

    pub fn scan(&mut self, id: u32) {
        let Some(source) = self.list.iter_mut().find(|s| s.id == id) else { return };
        let task = Task { id, roots: source.roots.clone(), old: source.index.clone(), stop: source.stop.clone() };
        let _ = self.tasks.send(task);
    }

    pub fn scan_all(&mut self) {
        let ids: Vec<u32> = self.list.iter().map(|s| s.id).collect();
        ids.into_iter().for_each(|id| self.scan(id));
    }

    /// Nguon dang doc do, de hien tien do.
    pub fn reading(&self) -> Option<(&Source, usize, usize)> {
        self.list.iter().find_map(|s| match s.state {
            State::Reading(done, total) => Some((s, done, total)),
            _ => None,
        })
    }
}

pub enum Scanned {
    Missing,
    /// None: khong co gi doi so voi chi muc dang dung.
    Done(Result<Option<Index>>),
}

/// Doc font bang nhom luong rieng, chi nua so nhan: trong luc doc kho lon van tim duoc ngay.
fn apart<T: Send>(job: impl FnOnce() -> T + Send) -> T {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2);
    match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        Ok(pool) => pool.install(job),
        Err(_) => job(),
    }
}

fn scan_forever(queue: Receiver<Task>) {
    for task in queue {
        let id = task.id;
        if task.stop.load(Ordering::Relaxed) {
            continue;
        }
        if !task.roots.iter().any(|r| r.is_dir()) {
            on_ui(move |main: &Main| main.scanned(id, Scanned::Missing));
            continue;
        }
        let last = Mutex::new(Instant::now());
        let progress = |done: usize, total: usize| {
            let Ok(mut last) = last.try_lock() else { return };
            if total > 20 && (done == 0 || last.elapsed() > Duration::from_millis(80)) {
                *last = Instant::now();
                on_ui(move |main: &Main| main.scanning(id, done, total));
            }
        };
        let found = apart(|| index::scan(&cache(), &task.roots, task.old.as_deref(), &task.stop, &progress));
        drop(task.old);
        on_ui(move |main: &Main| main.scanned(id, Scanned::Done(found)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duong_dan_gon_theo_thu_muc_rieng() {
        let source = |root: &str| Source::new(1, Place::Own, vec![PathBuf::from(root)], true);
        let kho = source(r"Q:\Thiet ke\Kho font");
        assert_eq!((kho.state, kho.short_name().as_str()), (State::Missing, "Kho font"));
        assert_eq!(kho.inside(Path::new(r"Q:\Thiet ke\Kho font\UTM\a.ttf")), r"Kho font\UTM");
        assert_eq!(kho.inside(Path::new(r"Q:\Thiet ke\Kho font\a.ttf")), "Kho font");
        assert_eq!(source(r"Q:\").inside(Path::new(r"Q:\UTM\a.ttf")), "UTM");
        assert_eq!(source(r"Q:\").inside(Path::new(r"Q:\a.ttf")), r"Q:\");
    }
}
