#![windows_subsystem = "windows"]

mod canvas;
mod capture;
mod dialog;
mod list;
mod ocr;
mod sources;
mod ui;
mod view;
mod win;
mod window;
mod work;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    // Keo mot anh tha len bieu tuong app thi mo luon anh do.
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    match window::run(file) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            win::alert(&format!("Không mở được cửa sổ iFindfont.\n\n{error:#}"));
            ExitCode::FAILURE
        }
    }
}
