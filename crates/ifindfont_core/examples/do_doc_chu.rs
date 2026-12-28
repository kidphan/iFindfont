//! Do kha nang tu doc chu: do_doc_chu <ds.tsv> <thu muc font;...> <thu muc luu chi muc>
use ifindfont_core::{glyph::base_char, index, photo::Photo, search};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::{Arc, atomic::AtomicBool}, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let roots: Vec<PathBuf> = args[2].split(';').map(PathBuf::from).collect();
    let old = index::load(Path::new(&args[3]), &roots);
    let fresh = index::scan(Path::new(&args[3]), &roots, old.as_ref(), &AtomicBool::new(false), &|_, _| {}).unwrap();
    let sources = [Arc::new(fresh.or(old).unwrap())];
    let mut table: BTreeMap<String, [f32; 5]> = BTreeMap::new();
    for line in std::fs::read_to_string(&args[1]).unwrap().lines() {
        let field: Vec<&str> = line.split('\t').collect();
        let photo = Photo::open(Path::new(field[0])).unwrap();
        let start = Instant::now();
        // DAU=1: do ca duong di trong app, khong co OCR giup, tinh ca dau.
        let full = std::env::var("DAU").is_ok();
        let ink = photo.ink(photo.whole()).unwrap();
        let found = if full {
            search::decide(&ink, "", &sources, 30).map(|(text, hits)| search::Reading { text, score: hits.first().map_or(9.0, |h| h.score) })
        } else {
            search::read(ink, &sources)
        };
        let took = start.elapsed().as_secs_f32() * 1000.0;
        let want: String = if full { field[1].into() } else { field[1].chars().map(base_char).collect() };
        let row = table.entry(field[4].into()).or_default();
        row[0] += 1.0;
        row[4] = row[4].max(took);
        if let Some(found) = found {
            row[1] += (found.text == want) as u8 as f32;
            row[2] += (found.text.to_lowercase() == want.to_lowercase()) as u8 as f32;
            row[3] += (found.text.replace(' ', "").to_lowercase() == want.replace(' ', "").to_lowercase()) as u8 as f32;
            if found.text.to_lowercase() != want.to_lowercase() && field[4] != "3_xau" {
                println!("[{}] {want} -> {} ({:.3})", field[4], found.text, found.score);
            }
        }
    }
    for (name, r) in table {
        println!("{name}: n={} dung het {:.0}% | dung, khac hoa thuong {:.0}% | dung, khac khoang trong {:.0}% | max {:.0} ms", r[0], r[1] / r[0] * 100.0, r[2] / r[0] * 100.0, r[3] / r[0] * 100.0, r[4]);
    }
}
