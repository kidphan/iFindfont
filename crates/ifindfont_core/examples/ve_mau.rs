//! Ve mot dong chu bang mot file font, de xem bang mat: ve_mau <font> <chu> <anh ra.png>
use ifindfont_core::glyph;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&args[1]).unwrap();
    let face = glyph::open_face(&data, 0, 0).unwrap();
    println!("chu Viet: {}, xep duoc: {}", glyph::has_vietnamese(&face), glyph::lay_out(&face, &args[2]).is_some());
    let b = glyph::preview(&face, &args[2], 40.0).unwrap();
    let px = b.px.iter().map(|v| 255 - (v * 255.0) as u8).collect();
    image::GrayImage::from_raw(b.w as u32, b.h as u32, px).unwrap().save(&args[3]).unwrap();
}
