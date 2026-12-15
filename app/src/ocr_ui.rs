//! Recognize Text (OCR) modal and verified on-device ONNX model downloader.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::{CornerRadius, Margin, RichText, Stroke, Ui, Vec2};
use weave_engine::ocr::{EngineChoice, Ocr, OcrSettings, OutputMode, recognizers};
use weave_ocr::{DETECTION_MODEL, Models, RECOGNITION_MODEL};

use crate::state::{JobKind, ModalState, OcrRangeMode, WeaveApp};

const DETECTION_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx";
const RECOGNITION_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx";
const LICENCE_URL: &str = "https://creativecommons.org/licenses/by-sa/4.0/legalcode.txt";
const MAX_MODEL_BYTES: u64 = 50 * 1024 * 1024;
const MAX_LICENCE_BYTES: u64 = 256 * 1024;

pub fn show_ocr_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(ModalState::Ocr {
        range_mode,
        custom_range,
        output_editable,
        engine,
        dpi,
        skip_text,
        auto_rotate,
        deskew,
        denoise,
        binarize,
    }) = app.modal.take()
    else {
        return;
    };

    let mut range_mode = range_mode;
    let mut custom_range = custom_range;
    let mut output_editable = output_editable;
    let mut engine = engine;
    let mut dpi = dpi;
    let mut skip_text = skip_text;
    let mut auto_rotate = auto_rotate;
    let mut deskew = deskew;
    let mut denoise = denoise;
    let mut binarize = binarize;

    let mut close = false;
    let mut run_ocr = false;
    let mut download_models = false;

    let models_ready = Models::find().is_some();
    let page_count = app.active_doc().map_or(1, |d| d.info.pages.len());
    let cur_page = app.active_tab.and_then(|i| app.tabs.get(i)).map_or(0, |t| t.current_page);

    egui::Window::new("Recognize Text (OCR)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(440.0)
        .show(ctx, |ui| {
            sedge_kit::section_card(ui, "Page Range", |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut range_mode, OcrRangeMode::All, format!("All pages (1–{page_count})"));
                    ui.radio_value(&mut range_mode, OcrRangeMode::Current, format!("Current (p.{})", cur_page + 1));
                    ui.radio_value(&mut range_mode, OcrRangeMode::Custom, "Custom:");
                });
                if range_mode == OcrRangeMode::Custom {
                    ui.add(egui::TextEdit::singleline(&mut custom_range).hint_text("e.g. 1-3, 5"));
                }
            });
            ui.add_space(8.0);

            sedge_kit::section_card(ui, "Output & Engine", |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut output_editable, false, "Searchable text layer");
                    ui.radio_value(&mut output_editable, true, "New editable text PDF");
                });
                ui.horizontal(|ui| {
                    ui.label("Engine:");
                    ui.radio_value(&mut engine, 0, "Built-in (ocrs)");
                    ui.radio_value(&mut engine, 1, "Tesseract");
                    ui.radio_value(&mut engine, 2, "Auto");
                });
                ui.horizontal(|ui| {
                    ui.label("Resolution:");
                    egui::ComboBox::from_id_salt("weave_ocr_dpi")
                        .selected_text(format!("{dpi:.0} DPI"))
                        .show_ui(ui, |ui| {
                            for d in [150.0f32, 200.0, 300.0, 400.0, 600.0] {
                                ui.selectable_value(&mut dpi, d, format!("{d:.0} DPI"));
                            }
                        });
                });
            });
            ui.add_space(8.0);

            sedge_kit::section_card(ui, "Preprocessing", |ui| {
                ui.checkbox(&mut skip_text, "Skip pages that already contain text");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut auto_rotate, "Auto-rotate");
                    ui.checkbox(&mut deskew, "Deskew");
                    ui.checkbox(&mut denoise, "Denoise");
                    ui.checkbox(&mut binarize, "Binarize");
                });
            });
            ui.add_space(8.0);

            let downloading = app.jobs.iter().any(|j| j.label.contains("OCR models"));
            show_model_status(ui, &app.palette, models_ready, downloading, &mut download_models);
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                let can_run = app.active_doc().is_some_and(|d| d.allows_modification()) && (engine == 1 || models_ready);
                if ui
                    .add_enabled(can_run, egui::Button::new("Recognize Text").fill(app.palette.accent_bg))
                    .clicked()
                {
                    run_ocr = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });

    if download_models {
        start_model_download(app);
    }

    if run_ocr {
        launch_ocr_job(
            app,
            range_mode,
            &custom_range,
            output_editable,
            engine,
            dpi,
            skip_text,
            auto_rotate,
            deskew,
            denoise,
            binarize,
        );
        return;
    }

    if !close {
        app.modal = Some(ModalState::Ocr {
            range_mode,
            custom_range,
            output_editable,
            engine,
            dpi,
            skip_text,
            auto_rotate,
            deskew,
            denoise,
            binarize,
        });
    }
}

fn show_model_status(ui: &mut Ui, p: &sedge_kit::Palette, models_ready: bool, downloading: bool, download_models: &mut bool) {
    let frame = egui::Frame::new()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8));
    frame.show(ui, |ui| {
        if models_ready {
            ui.label(RichText::new("Built-in ONNX OCR models ready (runs 100% offline).").size(12.0).color(p.accent));
        } else if downloading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Downloading verified OCR models…").size(12.0).color(p.accent));
            });
        } else {
            ui.label(RichText::new("Built-in ONNX models are not yet downloaded (~11 MB).").size(12.0).color(p.muted));
            if sedge_kit::suggested_button(ui, "Download Verified OCR Models").clicked() {
                *download_models = true;
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn launch_ocr_job(
    app: &mut WeaveApp,
    range_mode: OcrRangeMode,
    custom_range: &str,
    output_editable: bool,
    engine_idx: usize,
    dpi: f32,
    skip_text: bool,
    auto_rotate: bool,
    deskew: bool,
    denoise: bool,
    binarize: bool,
) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let cur_page = app.tabs[tab_idx].current_page;
    let Some(doc) = app.session.get(doc_id) else { return };
    let generation = doc.edit_generation();
    let total_pages = doc.info.pages.len();

    let pages: Vec<usize> = match range_mode {
        OcrRangeMode::All => Vec::new(),
        OcrRangeMode::Current => vec![cur_page],
        OcrRangeMode::Custom => weave_print::select_pages(total_pages, Some(custom_range), &[], weave_print::Subset::All, false)
            .unwrap_or_else(|_| vec![cur_page]),
    };

    let engine = match engine_idx {
        1 => EngineChoice::Tesseract,
        2 => EngineChoice::Auto,
        _ => EngineChoice::Ocrs,
    };
    let output_mode = if output_editable {
        OutputMode::EditableText
    } else {
        OutputMode::Searchable
    };

    app.settings.ocr.dpi = dpi;
    app.settings.ocr.engine = engine.name().to_string();
    app.settings.ocr.output_mode = output_mode.name().to_string();
    app.settings.ocr.skip_text_pages = skip_text;
    app.settings.ocr.auto_rotate = auto_rotate;
    app.settings.ocr.deskew = deskew;
    app.settings.ocr.denoise = denoise;
    app.settings.ocr.binarize = binarize;
    app.settings.save(&app.paths.config);

    let settings = OcrSettings {
        dpi,
        language: app.settings.ocr.language.clone(),
        skip_text_pages: skip_text,
        force_ocr: !skip_text,
        engine,
        strategy: engine.default_strategy(),
        auto_rotate,
        deskew,
        denoise,
        binarize,
        output_mode,
        ..OcrSettings::default()
    };

    let Some(job) = app.session.ocr_job(doc_id, &pages, settings.clone()) else {
        app.toast("Could not prepare OCR job", true);
        return;
    };

    app.start_job("Recognizing text (OCR)…", move || {
        let recs = recognizers(&settings)?;
        let ocr_pages = job.run(&recs, |_, _| true);
        Ok(JobKind::Ocr {
            doc_id,
            generation,
            pages: ocr_pages,
            editable: output_editable,
        })
    });
}

fn start_model_download(app: &mut WeaveApp) {
    app.start_job("Downloading OCR models…", || {
        let target_dir = Models::user_data_dir().ok_or_else(|| "Could not locate user data directory for OCR models".to_string())?;
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(4)
            .timeout_global(Some(Duration::from_secs(180)))
            .http_status_as_error(false)
            .user_agent("Weave")
            .build()
            .new_agent();

        let det = fetch_bytes(&agent, DETECTION_URL, MAX_MODEL_BYTES)?;
        let rec = fetch_bytes(&agent, RECOGNITION_URL, MAX_MODEL_BYTES)?;
        let ocr = Ocr::from_bytes(det.clone(), rec.clone()).map_err(|e| e.to_string())?;
        let licence = fetch_bytes(&agent, LICENCE_URL, MAX_LICENCE_BYTES).ok();

        write_atomic(&target_dir, DETECTION_MODEL, &det)?;
        write_atomic(&target_dir, RECOGNITION_MODEL, &rec)?;
        if let Some(lic) = licence {
            let _ = write_atomic(&target_dir, &format!("{DETECTION_MODEL}.LICENCE.txt"), &lic);
            let _ = write_atomic(&target_dir, &format!("{RECOGNITION_MODEL}.LICENCE.txt"), &lic);
        }
        weave_engine::ocr::install(ocr);
        Ok(JobKind::OcrModelDownload)
    });
}

fn fetch_bytes(agent: &ureq::Agent, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status} fetching {url}"));
    }
    response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

fn write_atomic(dir: &Path, file_name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    let dest = dir.join(file_name);
    let tmp = dir.join(format!(".{file_name}.{}.part", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("writing {}: {e}", tmp.display())
    })?;
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("saving {}: {e}", dest.display())
    })?;
    Ok(dest)
}
