// Release builds are GUI-only: no console window opens when RustBoard.exe is launched.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rustboard::app::RustBoardApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("RustBoard")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "RustBoard",
        options,
        Box::new(|cc| Ok(Box::new(RustBoardApp::new(cc)))),
    )
}
