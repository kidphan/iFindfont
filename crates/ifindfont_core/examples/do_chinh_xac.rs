//! Do do chinh xac tren bo anh da biet font. Chay:
//! cargo run --profile thu --example do_chinh_xac -- <ds.tsv> <thu muc font;thu muc font> <thu muc luu chi muc>
//! Moi dong cua ds.tsv: anh, chu, file font dung, so thu tu kieu chu, ten muc.

use ifindfont_core::{glyph, index, photo::Photo, search};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let roots: Vec<PathBuf> = args[2].split(';').map(PathBuf::from).collect();
    let cache = Path::new(&args[3]);
    let start = Instant::now();
    let old = index::load(cache, &roots);
    let loaded = start.elapsed();
    let fresh = index::scan(cache, &roots, old.as_ref(), &AtomicBool::new(false), &|_, _| {})?;
    println!("mo chi muc cu {loaded:?}, quet xong {:?}, {}", start.elapsed(), if fresh.is_some() { "ghi moi" } else { "khong doi" });
    let index = Arc::new(fresh.or(old).expect("co chi muc"));
    println!("{} file, {} kieu chu", index.files.len(), index.faces.len());
    let list = std::fs::read_to_string(&args[1])?;
    let mut table: BTreeMap<String, Vec<(usize, bool, f32, f32, f32)>> = BTreeMap::new();
    for line in list.lines() {
        let field: Vec<&str> = line.split('\t').collect();
        let photo = Photo::open(Path::new(field[0]))?;
        let start = Instant::now();
        let query = photo.ink(photo.whole()).and_then(|ink| search::Query::new(ink, field[1]))?;
        let hits = search::search(&query, &[index.clone()], 64);
        let took = start.elapsed().as_secs_f32() * 1000.0;
        // Anh mau ve bang kieu mac dinh, voi font bien thien la do dam 400.
        let is_truth = |f: &usize| index.path(*f) == Path::new(field[2]) && index.faces[*f].index.to_string() == field[3];
        let truth = (0..index.faces.len()).filter(is_truth).min_by_key(|f| index.faces[*f].weight.abs_diff(400) % 400);
        let Some(truth) = truth else { println!("khong thay font {}", field[2]); continue };
        // Font co cac chu trong anh giong het nhau thi khong ai phan biet duoc, tinh la dung.
        let used: Vec<usize> = field[1].chars().filter_map(|c| glyph::slot(glyph::base_char(c))).collect();
        let same = |f: usize| {
            f == truth || index.faces[f].title() == index.faces[truth].title() || used.iter().all(|slot| {
                let (a, b) = (&index.descs(f)[*slot], &index.descs(truth)[*slot]);
                (a.aspect() - b.aspect()).abs() < 0.02 && a.distance(b) < 0.012
            })
        };
        let rank = hits.iter().position(|h| same(h.face)).map_or(999, |r| r + 1);
        let score = hits.get(rank.wrapping_sub(1)).map_or(9.0, |h| h.score);
        if std::env::var("XEM").is_ok() && rank != 1 {
            println!("[{}] {} | tach {} | hang {rank} | dung {} {:.3} | doan {} {:.3}", field[4], field[1], query.is_split(),
                index.faces[truth].title(), score, hits.first().map_or(String::new(), |h| index.faces[h.face].title()), hits.first().map_or(9.0, |h| h.score));
        }
        table.entry(field[4].into()).or_default().push((rank, query.is_split(), took, score, hits.get(9).map_or(9.0, |h| h.score)));
    }
    for (name, rows) in &table {
        let share = |test: &dyn Fn(&(usize, bool, f32, f32, f32)) -> bool| rows.iter().filter(|r| test(r)).count() as f32 / rows.len() as f32 * 100.0;
        let mut times: Vec<f32> = rows.iter().map(|r| r.2).collect();
        times.sort_by(f32::total_cmp);
        let mut scores: Vec<f32> = rows.iter().map(|r| r.3).filter(|s| *s < 9.0).collect();
        scores.sort_by(f32::total_cmp);
        println!("{name:8} n={} tach {:.0}% | top1 {:.1}% top5 {:.1}% top20 {:.1}% | giua {:.1} ms, max {:.1} ms | diem font dung: giua {:.3}, 90% {:.3}",
            rows.len(), share(&|r| r.1), share(&|r| r.0 == 1), share(&|r| r.0 <= 5), share(&|r| r.0 <= 20),
            times[times.len() / 2], times[times.len() - 1], scores[scores.len() / 2], scores[scores.len() * 9 / 10]);
    }
    Ok(())
}
