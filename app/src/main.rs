//! Weave — Sedge PDF Workbench for Windows, macOS, and Linux.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod a11y_ui;
mod app;
mod assistant;
mod assistant_tools;
mod backstage;
mod canvas;
mod check;
mod dialogs;
mod ocr_ui;
mod organizer;
mod render_cache;
mod ribbon;
mod settings;
mod sidebar;
mod sign_ui;
mod state;
mod statusbar;
mod tools_ui;

use std::path::PathBuf;

fn parse_cli() -> Result<(bool, Option<PathBuf>, Vec<PathBuf>), i32> {
    let mut args = std::env::args().skip(1);
    let mut self_check = false;
    let mut report: Option<PathBuf> = None;
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "Weave {}\nUsage: weave [OPTIONS] [FILE...]\n\nOptions:\n  --self-check [PATH]  Run built-in engine checks and exit\n  -V, --version        Print version and exit\n  -h, --help           Print help and exit",
                    env!("CARGO_PKG_VERSION")
                );
                return Err(0);
            }
            "--version" | "-V" => {
                println!("Weave {}", env!("CARGO_PKG_VERSION"));
                return Err(0);
            }
            "--self-check" => {
                self_check = true;
                if let Some(next) = args.next() {
                    if next.starts_with('-') {
                        files.push(PathBuf::from(next));
                    } else {
                        report = Some(PathBuf::from(next));
                    }
                }
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }
    Ok((self_check, report, files))
}

#[cfg(not(target_os = "linux"))]
fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/weave-256.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result {
    let (self_check, report, files) = match parse_cli() {
        Ok(parsed) => parsed,
        Err(code) => std::process::exit(code),
    };

    if self_check {
        match check::run_self_check(report.as_deref()) {
            Ok(()) => {
                println!("Weave self-check passed.");
                return Ok(());
            }
            Err(err) => {
                eprintln!("Weave self-check failed: {err}");
                std::process::exit(1);
            }
        }
    }

    let paths = settings::Paths::get();
    let initial = settings::Settings::load(&paths.config);
    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id(app::APP_ID)
        .with_inner_size([initial.width.max(760.0), initial.height.max(540.0)])
        .with_min_inner_size([720.0, 520.0]);

    #[cfg(not(target_os = "linux"))]
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Weave",
        options,
        Box::new(move |cc| Ok(Box::new(state::WeaveApp::new(cc, files)))),
    )
}
