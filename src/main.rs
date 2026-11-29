// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use drone_box::{icon, ui};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Drone Box")
            .with_app_id("drone-box")
            .with_inner_size(ui::app::DESIGN * 0.8)
            .with_min_inner_size(ui::app::DESIGN * 0.4)
            .with_icon(icon::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Drone Box",
        options,
        Box::new(|cc| Ok(Box::new(ui::app::DroneApp::new(cc)))),
    )
}
