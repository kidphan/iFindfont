//! Chi muc font tren dia: moi nguon mot file, doc bang anh xa bo nho nen khong ton RAM rieng.
//! Quet lai chi doc nhung file font moi hoac da doi.

use crate::glyph::{self, Brush, CHARS, DESC_SIZE, Desc};
use anyhow::{Context, Result, bail};
use memmap2::Mmap;
use rayon::prelude::*;
use rustybuzz::ttf_parser::{self, Tag, name_id};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

/// Doi so nay moi khi doi cach mo ta chu hoac cach ghi file.
const MAGIC: &[u8; 8] = b"IFFONT01";
const FACE_BYTES: usize = CHARS.len() * DESC_SIZE;
const MAX_DEPTH: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct FontFile {
    /// Thu tu thu muc goc trong `Index::roots`.
    pub root: u8,
    /// Duong dan tinh tu thu muc goc.
    pub path: String,
    pub size: u64,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontFace {
    pub file: u32,
    pub index: u32,
    /// Do dam cua font bien thien, 0 la font thuong.
    pub weight: u16,
    pub family: String,
    pub style: String,
    pub vietnamese: bool,
}

impl FontFace {
    /// Ten hien tren danh sach. Kieu thuong thi chi can ten ho.
    pub fn title(&self) -> String {
        let plain = ["", "regular", "normal", "roman", "book"].contains(&self.style.to_lowercase().as_str());
        if plain || self.family.to_lowercase().ends_with(&self.style.to_lowercase()) {
            self.family.clone()
        } else {
            format!("{} {}", self.family, self.style)
        }
    }
}

#[derive(Debug)]
pub struct Index {
    pub roots: Vec<PathBuf>,
    pub files: Vec<FontFile>,
    pub faces: Vec<FontFace>,
    map: Mmap,
    start: usize,
}

/// Tien do quet: (da xong, tong so file phai doc).
pub type Progress<'a> = &'a (dyn Fn(usize, usize) + Sync);

impl Index {
    pub fn descs(&self, face: usize) -> &[Desc; CHARS.len()] {
        let bytes = &self.map[self.start + face * FACE_BYTES..][..FACE_BYTES];
        // Vi tri bat dau chia het cho 8 (kiem luc mo) va moi mau bit cua Desc deu hop le.
        unsafe { &*bytes.as_ptr().cast() }
    }

    pub fn path(&self, face: usize) -> PathBuf {
        let file = &self.files[self.faces[face].file as usize];
        self.roots.get(file.root as usize).map_or_else(PathBuf::new, |root| root.join(&file.path))
    }

    pub fn relative(&self, face: usize) -> &str {
        &self.files[self.faces[face].file as usize].path
    }

    /// Mo file chi muc. File hong hoac phien ban cu thi tra ve loi, cho goi se quet lai.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        // Chi app nay ghi file chi muc, va luon ghi ra ten moi roi moi doi ten.
        let map = unsafe { Mmap::map(&file) }?;
        let mut read = Reader { bytes: &map, at: 0 };
        if read.take(8)? != MAGIC {
            bail!("Chỉ mục thuộc phiên bản khác");
        }
        let start = read.number()? as usize;
        let roots = (0..read.number()?).map(|_| Ok(PathBuf::from(read.text()?))).collect::<Result<Vec<_>>>()?;
        let files = (0..read.number()?)
            .map(|_| Ok(FontFile { root: read.number()? as u8, path: read.text()?, size: read.number()?, time: read.number()? }))
            .collect::<Result<Vec<_>>>()?;
        let faces = (0..read.number()?)
            .map(|_| {
                Ok(FontFace {
                    file: read.number()? as u32,
                    index: read.number()? as u32,
                    weight: read.number()? as u16,
                    family: read.text()?,
                    style: read.text()?,
                    vietnamese: read.number()? == 1,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let fits = faces.len().checked_mul(FACE_BYTES).and_then(|n| n.checked_add(start)) == Some(map.len());
        if !fits || start % 8 != 0 || start < read.at || faces.iter().any(|f| f.file as usize >= files.len()) {
            bail!("Chỉ mục bị hỏng");
        }
        Ok(Self { roots, files, faces, map, start })
    }

    fn write(path: &Path, roots: &[PathBuf], files: &[FontFile], faces: &[(FontFace, Box<[u8]>)]) -> Result<()> {
        let mut head = Vec::new();
        let number = |out: &mut Vec<u8>, n: u64| out.extend(n.to_le_bytes());
        let text = |out: &mut Vec<u8>, t: &str| {
            out.extend((t.len() as u64).to_le_bytes());
            out.extend(t.as_bytes());
        };
        number(&mut head, roots.len() as u64);
        roots.iter().for_each(|r| text(&mut head, &r.to_string_lossy()));
        number(&mut head, files.len() as u64);
        for f in files {
            number(&mut head, f.root as u64);
            text(&mut head, &f.path);
            number(&mut head, f.size);
            number(&mut head, f.time);
        }
        number(&mut head, faces.len() as u64);
        for (f, _) in faces {
            number(&mut head, f.file as u64);
            number(&mut head, f.index as u64);
            number(&mut head, f.weight as u64);
            text(&mut head, &f.family);
            text(&mut head, &f.style);
            number(&mut head, f.vietnamese as u64);
        }
        head.resize(head.len().next_multiple_of(8), 0);
        let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
        out.write_all(MAGIC)?;
        out.write_all(&(head.len() as u64 + 16).to_le_bytes())?;
        out.write_all(&head)?;
        for (_, bytes) in faces {
            out.write_all(bytes)?;
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(size).context("Chỉ mục bị hỏng")?;
        let part = self.bytes.get(self.at..end).context("Chỉ mục bị hỏng")?;
        self.at = end;
        Ok(part)
    }
    fn number(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into()?))
    }
    fn text(&mut self) -> Result<String> {
        let size = self.number()? as usize;
        Ok(String::from_utf8(self.take(size)?.to_vec())?)
    }
}

// ---- Quet ----

fn is_font(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["ttf", "otf", "ttc", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Moi file font trong cac thu muc goc, tinh ca thu muc con. Khong di theo lien ket nen khong lap vo tan.
fn list(roots: &[PathBuf], stop: &AtomicBool) -> Vec<FontFile> {
    let mut found = Vec::new();
    for (number, root) in roots.iter().enumerate() {
        let mut folders = vec![(root.clone(), 0)];
        while let Some((folder, depth)) = folders.pop() {
            let Ok(entries) = fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                if stop.load(Ordering::Relaxed) {
                    return found;
                }
                let Ok(kind) = entry.file_type() else { continue };
                let path = entry.path();
                if kind.is_dir() && depth < MAX_DEPTH {
                    folders.push((path, depth + 1));
                } else if kind.is_file() && is_font(&path) {
                    let (Ok(info), Ok(relative)) = (entry.metadata(), path.strip_prefix(root)) else { continue };
                    let time = info.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
                    found.push(FontFile { root: number as u8, path: relative.to_string_lossy().into_owned(), size: info.len(), time });
                }
            }
        }
    }
    found.sort_by(|a, b| (a.root, &a.path).cmp(&(b.root, &b.path)));
    found
}

/// Doc het kieu chu trong mot file font.
fn read_font(path: &Path, brush: &mut Brush) -> Vec<(FontFace, Box<[u8]>)> {
    let Ok(file) = File::open(path) else { return Vec::new() };
    let Ok(data) = (unsafe { Mmap::map(&file) }) else { return Vec::new() };
    let mut out = Vec::new();
    for index in 0..ttf_parser::fonts_in_collection(&data).unwrap_or(1) {
        let Ok(plain) = ttf_parser::Face::parse(&data, index) else { continue };
        let axis = plain.variation_axes().into_iter().find(|a| a.tag == Tag::from_bytes(b"wght"));
        let weights: Vec<u16> = match axis {
            Some(a) if a.max_value > a.min_value => {
                (1..=9).map(|n| n * 100).filter(|w| (a.min_value..=a.max_value).contains(&(*w as f32))).collect()
            }
            _ => vec![0],
        };
        let (family, style) = names(&plain, path);
        for weight in weights {
            let Some(face) = glyph::open_face(&data, index, weight) else { continue };
            let Some(descs) = glyph::describe_face(&face, brush) else { continue };
            let bytes = unsafe { std::slice::from_raw_parts(descs.as_ptr().cast::<u8>(), FACE_BYTES) };
            let style = if weight == 0 { style.clone() } else { weight_name(weight, plain.is_italic()) };
            let info = FontFace { file: 0, index, weight, family: family.clone(), style, vietnamese: glyph::has_vietnamese(&face) };
            out.push((info, bytes.into()));
        }
    }
    out
}

fn weight_name(weight: u16, italic: bool) -> String {
    let name = ["Thin", "ExtraLight", "Light", "Regular", "Medium", "SemiBold", "Bold", "ExtraBold", "Black"][(weight / 100).clamp(1, 9) as usize - 1];
    match (name, italic) {
        ("Regular", true) => "Italic".into(),
        (_, true) => format!("{name} Italic"),
        _ => name.into(),
    }
}

/// Ten ho va kieu dung nhu danh sach font cua Corel, Word: uu tien ban tieng Anh.
fn names(face: &ttf_parser::Face, path: &Path) -> (String, String) {
    let get = |id: u16| {
        face.names()
            .into_iter()
            .filter(|n| n.name_id == id)
            .filter_map(|n| {
                let windows = n.platform_id == ttf_parser::PlatformId::Windows;
                let rank = match (windows, n.language_id) {
                    (true, 0x409) => 0,
                    (true, 0x42A) => 1,
                    (true, id) if id & 0x3FF == 9 => 2,
                    (true, _) => 3,
                    _ if n.is_unicode() => 4,
                    _ => 5,
                };
                // Bang ten cu cua Mac la chu mot byte.
                let text = n.to_string().unwrap_or_else(|| n.name.iter().map(|b| *b as char).collect());
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                let text = text.trim().to_owned();
                (!text.is_empty()).then_some((rank, text))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, text)| text)
    };
    let family = get(name_id::FAMILY).or_else(|| get(name_id::TYPOGRAPHIC_FAMILY)).or_else(|| get(name_id::FULL_NAME));
    let family = family.unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let family = get(name_id::DESCRIPTION).and_then(|note| original(&family, &note)).unwrap_or(family);
    (family, get(name_id::SUBFAMILY).unwrap_or_default())
}

/// Bo Google Fonts rut gon khong duoc mang ten goc cua font, nen ten goc nam o phan mo ta (scripts/tai_google_fonts.py).
fn original(family: &str, note: &str) -> Option<String> {
    family.strip_prefix("iFindfont ")?;
    note.strip_prefix("Subset of ").map(str::to_owned)
}

/// Ten file chi muc cua mot nguon, suy tu cac thu muc goc.
fn stem(roots: &[PathBuf]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in roots.iter().flat_map(|r| r.to_string_lossy().to_lowercase().into_bytes().into_iter().chain([0])) {
        hash = (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn saved(cache: &Path, stem: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(cache) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ifi") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(stem)))
        .collect();
    found.sort();
    found
}

/// Chi muc da luu lan truoc, dung ngay duoc trong luc quet lai.
pub fn load(cache: &Path, roots: &[PathBuf]) -> Option<Index> {
    let mut index = saved(cache, &stem(roots)).into_iter().rev().find_map(|p| Index::open(&p).ok())?;
    index.roots = roots.to_vec();
    Some(index)
}

/// Quet thu muc va tra ve chi muc moi nhat. `old` la ban dang dung, chi de lay lai phan khong doi.
pub fn scan(cache: &Path, roots: &[PathBuf], old: Option<&Index>, stop: &AtomicBool, progress: Progress) -> Result<Option<Index>> {
    let files = list(roots, stop);
    if stop.load(Ordering::Relaxed) || old.is_some_and(|o| o.files == files) {
        return Ok(None);
    }
    let mut known: HashMap<(u8, &str), Vec<usize>> = HashMap::new();
    if let Some(old) = old {
        for (at, face) in old.faces.iter().enumerate() {
            let f = &old.files[face.file as usize];
            known.entry((f.root, &f.path)).or_default().push(at);
        }
    }
    let unchanged: HashMap<(u8, &str), &FontFile> = old.map(|o| o.files.iter().map(|f| ((f.root, f.path.as_str()), f)).collect()).unwrap_or_default();
    let is_same = |f: &FontFile| unchanged.get(&(f.root, f.path.as_str())).is_some_and(|o| *o == f);
    let total = files.iter().filter(|f| !is_same(f)).count();
    let done = AtomicUsize::new(0);
    progress(0, total);
    let faces: Vec<(FontFace, Box<[u8]>)> = files
        .par_iter()
        .enumerate()
        .map_init(Brush::default, |brush, (number, file)| {
            if stop.load(Ordering::Relaxed) {
                return Vec::new();
            }
            let mut found: Vec<(FontFace, Box<[u8]>)> = match old {
                Some(old) if is_same(file) => known
                    .get(&(file.root, file.path.as_str()))
                    .into_iter()
                    .flatten()
                    .map(|at| (old.faces[*at].clone(), old.map[old.start + at * FACE_BYTES..][..FACE_BYTES].into()))
                    .collect(),
                _ => {
                    // Mot file font hong khong duoc lam dung ca lan quet.
                    let path = roots[file.root as usize].join(&file.path);
                    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_font(&path, brush)));
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
                    read.unwrap_or_else(|_| {
                        *brush = Brush::default();
                        Vec::new()
                    })
                }
            };
            found.iter_mut().for_each(|(f, _)| f.file = number as u32);
            found
        })
        .flatten_iter()
        .collect();
    if stop.load(Ordering::Relaxed) {
        return Ok(None);
    }
    fs::create_dir_all(cache).context("Không tạo được thư mục lưu chỉ mục")?;
    let stem = stem(roots);
    let before = saved(cache, &stem);
    let turn = before.last().and_then(|p| p.file_stem()?.to_str()?.rsplit('_').next()?.parse::<u64>().ok()).unwrap_or(0) + 1;
    let path = cache.join(format!("{stem}_{turn:06}.ifi"));
    let draft = path.with_extension("tam");
    Index::write(&draft, roots, &files, &faces).context("Không ghi được chỉ mục font")?;
    drop(faces);
    fs::rename(&draft, &path)?;
    let index = Index::open(&path)?;
    // Ban cu dang mo thi Windows khong cho xoa; lan quet sau se don.
    before.iter().for_each(|p| drop(fs::remove_file(p)));
    Ok(Some(index))
}

/// Bo chi muc cua nguon da go khoi danh sach.
pub fn forget(cache: &Path, roots: &[PathBuf]) {
    saved(cache, &stem(roots)).iter().for_each(|p| drop(fs::remove_file(p)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_hien_thi_khong_lap_kieu() {
        let face = |family: &str, style: &str| {
            FontFace { file: 0, index: 0, weight: 0, family: family.into(), style: style.into(), vietnamese: true }.title()
        };
        assert_eq!(face("UTM Avo", "Bold"), "UTM Avo Bold");
        assert_eq!(face("UTM Avo", "Regular"), "UTM Avo");
        assert_eq!(face("Segoe UI Black", "Black"), "Segoe UI Black");
        assert_eq!(weight_name(400, true), "Italic");
        assert_eq!(weight_name(700, false), "Bold");
    }

    #[test]
    fn ten_goc_cua_bo_google_rut_gon() {
        assert_eq!(original("iFindfont 0042", "Subset of Great Vibes").as_deref(), Some("Great Vibes"));
        assert_eq!(original("iFindfont 0042", ""), None);
        assert_eq!(original("Arial", "Subset of Great Vibes"), None);
    }

    #[test]
    fn file_hong_thi_bao_loi_khong_sap() {
        let folder = std::env::temp_dir().join(format!("ifindfont_hong_{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, bytes) in [("a", &b"IFFONT01"[..]), ("b", b"rac"), ("c", b"IFFONT01\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x7f")] {
            let path = folder.join(name);
            fs::write(&path, bytes).unwrap();
            assert!(Index::open(&path).is_err());
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
