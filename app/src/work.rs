//! Luong tim font: chi giu yeu cau moi nhat, yeu cau cu bi thay thi bo.

use crate::canvas::Small;
use crate::ocr;
use crate::ui::color::FOREGROUND;
use crate::window::{Main, on_ui};
use anyhow::{Context, Result};
use ifindfont_core::glyph::Bitmap;
use ifindfont_core::index::Index;
use ifindfont_core::photo::{Photo, Region};
use ifindfont_core::search::{self, Hit, Query};
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

const LIMIT: usize = 30;
/// Giong it hon muc nay thi hien ra chi lam roi.
const LEAST: u8 = 40;
/// Nguoi dung da tu go chu thi luon cho xem chung nay font gan nhat, du khong font nao that giong.
const ALWAYS: usize = 8;
/// Chu mau dai hon se bi cat, khoi ve phan khong ai thay.
const SAMPLE: usize = 48;

pub struct Job {
    pub turn: u64,
    pub photo: Arc<Photo>,
    pub region: Region,
    pub text: String,
    /// Nguoi dung tu go chu: khong doan lai nua.
    pub typed: bool,
    /// Vung nguoi dung tu khoanh, chua ai doc chu.
    pub look: bool,
    pub sources: Vec<(u32, Arc<Index>)>,
    /// Chi hien font cua cac nguon nay.
    pub only: Option<Vec<u32>>,
    /// Chieu cao chu hoa va cho danh cho chu mau, tinh bang diem anh.
    pub cap: f32,
    pub room: (usize, usize),
}

pub struct Row {
    pub source: u32,
    pub family: String,
    pub title: String,
    pub file: PathBuf,
    pub percent: u8,
    pub vietnamese: bool,
    pub sample: Option<Small>,
}

pub struct Answer {
    pub turn: u64,
    pub text: String,
    pub region: Region,
    /// Vung khoanh co chu nghieng: ca buc anh da xoay thang theo dong do.
    pub straight: Option<(Arc<Photo>, Vec<ocr::Line>)>,
    pub rows: Result<Vec<Row>>,
}

#[derive(Default)]
pub struct Desk {
    next: Mutex<Option<Job>>,
    bell: Condvar,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Viec cua thu vien ngoai co the sap vi du lieu la; chi viec do bao loi, app van song.
pub fn guarded<T>(job: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Err(anyhow::anyhow!("Ảnh này làm bộ xử lý gặp lỗi")))
}

impl Desk {
    pub fn ask(&self, job: Job) {
        *lock(&self.next) = Some(job);
        self.bell.notify_one();
    }

    pub fn work_forever(&self) {
        loop {
            let mut next = lock(&self.next);
            let job = loop {
                match next.take() {
                    Some(job) => break job,
                    None => next = self.bell.wait(next).unwrap_or_else(|e| e.into_inner()),
                }
            };
            drop(next);
            let answer = answer(job);
            on_ui(move |main: &Main| main.answered(answer));
        }
    }
}

fn answer(mut job: Job) -> Answer {
    let mut straight = None;
    let rows = guarded(|| {
        if job.look {
            straight = look_closer(&mut job);
        }
        find(&mut job)
    });
    Answer { turn: job.turn, text: job.text, region: job.region, straight, rows }
}

/// Doc chu trong vung vua khoanh. Khoanh trum nhieu dong thi lay dong to nhat.
fn look_closer(job: &mut Job) -> Option<(Arc<Photo>, Vec<ocr::Line>)> {
    let mut straight = None;
    let (mut lines, tilt) = ocr::look(&job.photo.crop(job.region)).unwrap_or_default();
    if let Some(angle) = tilt {
        let photo = Arc::new(job.photo.straighten(angle));
        job.region = job.photo.straight_region(job.region, angle).clip(&photo);
        // Goc cua ca buc anh co the khac goc cua dong nay: chi lay khung khi hai goc trung nhau.
        let around = ocr::look(&photo).ok().filter(|found| found.1.is_none()).map(|found| found.0);
        straight = Some((photo.clone(), around.unwrap_or_default()));
        job.photo = photo;
        lines = ocr::look(&job.photo.crop(job.region)).map(|found| found.0).unwrap_or_default();
    }
    let Some(best) = ocr::main_line(&lines) else { return straight };
    job.text = lines[best].text.clone();
    if lines.len() > 1 || straight.is_some() {
        let line = lines[best].region;
        job.region = Region { x: job.region.x + line.x, y: job.region.y + line.y, ..line };
    }
    straight
}

fn find(job: &mut Job) -> Result<Vec<Row>> {
    let mut ink = job.photo.ink(job.region)?;
    let score = |hits: &[Hit]| hits.first().map_or(f32::MAX, |h| h.score);
    // OCR hay chi khoanh duoc mot khuc cua dong chu viet tay: khop kem ma nen tron thi thu lai voi ca buc anh.
    let (photo, partial) = (job.photo.clone(), job.region != job.photo.whole());
    let wider = |hits: &[Hit]| (partial && score(hits) > search::DOUBT).then(|| photo.plain_ink()).flatten();
    let all: Vec<Arc<Index>> = job.sources.iter().map(|s| s.1.clone()).collect();
    let mut hits = Vec::new();
    if !job.typed {
        // Doc chu bang moi font dang co, du dang chi xem mot nguon: nhieu font thi doc dung hon.
        let found = search::decide(&ink, &job.text, &all, LIMIT);
        let near = found.as_ref().map_or(&[][..], |f| &f.1);
        let whole = wider(near).and_then(|ink| Some((search::decide(&ink, "", &all, LIMIT)?, ink)));
        let better = whole.filter(|w| score(&w.0.1) + 0.04 < score(near));
        let found = match better {
            Some((found, whole)) => {
                (ink, job.region) = (whole, job.photo.whole());
                Some(found)
            }
            None => found,
        };
        (job.text, hits) = found.context("Không đọc được chữ trong vùng này")?;
    }
    let shown: Vec<(u32, Arc<Index>)> = match &job.only {
        Some(only) => job.sources.iter().filter(|s| only.contains(&s.0)).cloned().collect(),
        None => job.sources.clone(),
    };
    if job.typed || job.only.is_some() {
        let some: Vec<Arc<Index>> = shown.iter().map(|s| s.1.clone()).collect();
        hits = search::search(&Query::new(ink, &job.text)?, &some, LIMIT);
        if job.typed
            && let Some(whole) = wider(&hits)
        {
            let found = search::search(&Query::new(whole, &job.text)?, &some, LIMIT);
            if score(&found) + 0.04 < score(&hits) {
                (hits, job.region) = (found, job.photo.whole());
            }
        }
    }
    let enough = hits.iter().filter(|h| h.percent >= LEAST).count();
    hits.truncate(if job.typed { enough.max(ALWAYS) } else { enough });
    let sample: String = job.text.chars().take(SAMPLE).collect();
    let mut rows: Vec<Row> = hits.par_iter().map(|hit| row(hit, &shown, &sample, job.cap, job.room)).collect();
    // Hai ban cua cung mot font trong mot nguon: nguoi dung chi can ten, giu ban giong hon.
    let mut seen = HashSet::new();
    rows.retain(|r| seen.insert((r.source, r.title.clone())));
    Ok(rows)
}

fn row(hit: &Hit, sources: &[(u32, Arc<Index>)], text: &str, cap: f32, room: (usize, usize)) -> Row {
    let (source, index) = &sources[hit.source];
    let info = &index.faces[hit.face];
    let mut sample = search::preview(index, hit.face, text, cap);
    if let Some(big) = sample.as_ref().filter(|b| b.h > room.1) {
        // Font co net vuon rat cao: thu nho cho vua hang, thay vi cat mat dau.
        sample = search::preview(index, hit.face, text, cap * room.1 as f32 / big.h as f32 * 0.97);
    }
    Row {
        source: *source,
        family: info.family.clone(),
        title: info.title(),
        file: index.path(hit.face),
        percent: hit.percent,
        vietnamese: info.vietnamese,
        sample: sample.map(|b| tint(&b, room)),
    }
}

/// Doi do phu muc thanh anh mau chu, da nhan do duc.
fn tint(ink: &Bitmap, room: (usize, usize)) -> Small {
    let (w, h) = (ink.w.min(room.0).max(1), ink.h.min(room.1).max(1));
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for v in &ink.px[y * ink.w..][..w] {
            let a = (v.clamp(0.0, 1.0) * 255.0) as u32;
            let part = |shift: u32| ((FOREGROUND >> shift & 0xFF) * a / 255) << shift;
            pixels.push(a << 24 | part(16) | part(8) | part(0));
        }
    }
    Small { width: w as u32, height: h as u32, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ifindfont_core::{glyph, index};
    use std::path::Path;
    use std::time::Instant;

    /// Do ca duong di nhu nguoi dung tha anh vao: OCR cua Windows, tu doc lai chu, tim font.
    /// DS=<ds.tsv> FONT=<thu muc;...> CHI_MUC=<thu muc> cargo test --profile thu -p ifindfont ca_duong_di -- --ignored --nocapture
    #[test]
    #[ignore = "can bo anh mau"]
    fn ca_duong_di() {
        let env = |name| std::env::var(name).unwrap();
        let roots: Vec<PathBuf> = env("FONT").split(';').map(PathBuf::from).collect();
        let sources = vec![(1, Arc::new(index::load(Path::new(&env("CHI_MUC")), &roots).unwrap()))];
        let index = sources[0].1.clone();
        let mut table = std::collections::BTreeMap::<String, [f32; 6]>::new();
        for line in std::fs::read_to_string(env("DS")).unwrap().lines() {
            let field: Vec<&str> = line.split('\t').collect();
            let photo = Arc::new(Photo::open(Path::new(field[0])).unwrap());
            let start = Instant::now();
            let (lines, straight) = ocr::read(&photo).unwrap();
            let photo = straight.map_or(photo, Arc::new);
            let best = ocr::main_line(&lines);
            let (region, text) = best.map_or((photo.whole(), String::new()), |i| (lines[i].region, lines[i].text.clone()));
            let answer = answer(Job {
                turn: 0, photo, region, text, typed: false, look: false, sources: sources.clone(), only: None, cap: 24.0, room: (560, 46),
            });
            let row = table.entry(field[4].into()).or_default();
            row[0] += 1.0;
            row[5] = row[5].max(start.elapsed().as_secs_f32() * 1000.0);
            row[1] += best.is_some() as u8 as f32;
            row[2] += (answer.text.to_lowercase() == field[1].to_lowercase()) as u8 as f32;
            let truth = (0..index.faces.len()).find(|f| index.path(*f) == Path::new(field[2]) && index.faces[*f].index.to_string() == field[3]).unwrap();
            let used: Vec<usize> = field[1].chars().filter_map(|c| glyph::slot(glyph::base_char(c))).collect();
            let same = |r: &Row| {
                let face = (0..index.faces.len()).find(|f| index.path(*f) == r.file && index.faces[*f].title() == r.title).unwrap();
                r.title == index.faces[truth].title() || used.iter().all(|slot| {
                    let (a, b) = (&index.descs(face)[*slot], &index.descs(truth)[*slot]);
                    (a.aspect() - b.aspect()).abs() < 0.02 && a.distance(b) < 0.012
                })
            };
            let rows = answer.rows.unwrap_or_default();
            let rank = rows.iter().position(same);
            println!("DIEM\t{}\t{}\t{}\t{:?}\t{}\t{:.0}", field[4], field[1], answer.text, rank, rows.first().map_or(0, |r| r.percent), start.elapsed().as_secs_f32() * 1000.0);
            row[3] += (rank == Some(0)) as u8 as f32;
            row[4] += rank.is_some_and(|r| r < 5) as u8 as f32;
            if rank != Some(0) && field[4] != "3_xau" {
                println!("[{}] {} | ocr {:?} | doc {:?} | {} hang {rank:?}", field[4], field[1], best.map(|i| &lines[i].text), answer.text, index.faces[truth].title());
            }
        }
        for (name, r) in table {
            let share = |v: f32| v / r[0] * 100.0;
            println!("{name}: n={} OCR thay chu {:.0}% | chu dung {:.0}% | font dung dau {:.0}% top5 {:.0}% | max {:.0} ms", r[0], share(r[1]), share(r[2]), share(r[3]), share(r[4]), r[5]);
        }
    }
}
