//! Modal dialogs: Password, New Blank, Combine, Export, Split, Watermark, Header/Footer,
//! Background, Crop, Optimize, Security, Audit, Compare, Preflight, Print, Properties, and Quick Prompts.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Color32, RichText, Vec2};
use weave_engine::export::{Exporter, ImageFormat};
use weave_engine::{
    AddedText, Background, BoxSpec, Edit, HeaderFooter, Hidden, LinkAction, LinkStyle, LinkZoom, MarkKind, NewAnnotation, PageBox, Shape, Standard,
    Style, Watermark,
    a11y::{Report as A11yReport, Status as A11yStatus},
    compare::OfficeFormat,
    optimize,
    pdfa::Level as PdfaLevel,
    print::{self, spool},
};

use crate::state::{
    CombineEntry, ExportKind, JobKind, ModalState, SplitMode, WeaveApp, make_protection, write_atomic_file,
};

pub fn show(app: &mut WeaveApp, ctx: &egui::Context) {
    match app.modal.as_ref() {
        None => {}
        Some(ModalState::Ocr { .. }) => crate::ocr_ui::show_ocr_modal(app, ctx),
        Some(ModalState::QuickSignManager { .. }) => crate::sign_ui::show_quicksign_modal(app, ctx),
        Some(ModalState::DigitalSign { .. }) => crate::sign_ui::show_digital_sign_modal(app, ctx),
        Some(ModalState::MakeAccessible { .. }) => crate::a11y_ui::show_make_accessible_modal(app, ctx),
        Some(ModalState::AltTextEditor { .. }) => crate::a11y_ui::show_alt_text_modal(app, ctx),
        Some(
            ModalState::StampPalette
            | ModalState::RemoveHidden { .. }
            | ModalState::FindRedact { .. }
            | ModalState::PrintProduction { .. }
            | ModalState::MeasureScale { .. }
            | ModalState::GuidedActions { .. }
            | ModalState::SearchIndex { .. },
        ) => crate::tools_ui::show_modals(app, ctx),
        _ => show_other_modal(app, ctx),
    }
}

fn show_other_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(modal) = app.modal.take() else { return };
    match modal {
        ModalState::PasswordPrompt { path, name, bytes, password, error } => {
            show_password_prompt(app, ctx, path, name, bytes, password, error);
        }
        ModalState::NewBlank { preset, width_pt, height_pt, pages } => {
            show_new_blank(app, ctx, preset, width_pt, height_pt, pages);
        }
        ModalState::Combine { items, output_name } => show_combine(app, ctx, items, output_name),
        ModalState::Export { kind, dpi, image_format, page_range } => show_export(app, ctx, kind, dpi, image_format, page_range),
        ModalState::Split { mode, every_n, parts_n, custom_ranges } => show_split(app, ctx, mode, every_n, parts_n, custom_ranges),
        ModalState::Security { open_pw, owner_pw, require_open, require_perms, printing, changes, copy, accessibility, error } => {
            show_security(app, ctx, open_pw, owner_pw, require_open, require_perms, printing, changes, copy, accessibility, error);
        }
        ModalState::UnlockOwner { password, error } => show_unlock_owner(app, ctx, password, error),
        ModalState::Watermark { text, opacity, rotation, font_size, color, behind, range } => {
            show_watermark(app, ctx, text, opacity, rotation, font_size, color, behind, range);
        }
        ModalState::HeaderFooter { text, font_size, color, shrink, start_number, range } => {
            show_header_footer(app, ctx, text, font_size, color, shrink, start_number, range);
        }
        ModalState::Background { color, opacity, range } => show_background(app, ctx, color, opacity, range),
        ModalState::Crop { top, bottom, left, right, all_pages } => show_crop(app, ctx, top, bottom, left, right, all_pages),
        ModalState::Optimize { target_dpi, drop_metadata, drop_bookmarks, drop_attachments, last_report } => {
            show_optimize(app, ctx, target_dpi, drop_metadata, drop_bookmarks, drop_attachments, last_report);
        }
        ModalState::RedactAudit { findings, error } => show_redact_audit(app, ctx, findings, error),
        ModalState::Compare { other_path, result, error } => show_compare(app, ctx, other_path, result, error),
        ModalState::Preflight { level, issues, a11y_report } => show_preflight(app, ctx, level, issues, a11y_report),
        ModalState::Print { range, copies, grayscale, raster, dpi, status } => {
            show_print(app, ctx, range, copies, grayscale, raster, dpi, status);
        }
        ModalState::Properties => show_properties(app, ctx),
        ModalState::StickyNoteInput { page, at_user, text } => show_sticky_note(app, ctx, page, at_user, text),
        ModalState::TypeTextInput { page, at_user, is_box, text, font_size } => {
            show_type_text(app, ctx, page, at_user, is_box, text, font_size);
        }
        ModalState::LinkInput { page, rect_user, url, dest_page, is_url } => {
            show_link_input(app, ctx, page, rect_user, url, dest_page, is_url);
        }
        ModalState::BookmarkAdd { page, title } => show_bookmark_add(app, ctx, page, title),
        ModalState::CloseConfirm { tab_index } => show_close_confirm(app, ctx, tab_index),
        other => app.modal = Some(other),
    }
}

fn show_password_prompt(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    path: Option<PathBuf>,
    name: String,
    bytes: Arc<Vec<u8>>,
    mut password: String,
    error: Option<String>,
) {
    let mut submit = false;
    let mut cancel = false;
    egui::Window::new(format!("Password Required — {name}"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("This PDF is protected. Enter its password to open it:");
            let te = ui.add(egui::TextEdit::singleline(&mut password).password(true));
            te.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Open").clicked() {
                    submit = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
    if submit {
        let p_str = path.as_ref().map(|p| p.to_string_lossy().into_owned());
        app.open_pdf_bytes(name, p_str, bytes, Some(&password));
    } else if !cancel {
        app.modal = Some(ModalState::PasswordPrompt {
            path,
            name,
            bytes,
            password,
            error,
        });
    }
}

fn show_new_blank(app: &mut WeaveApp, ctx: &egui::Context, mut preset: usize, mut width_pt: f64, mut height_pt: f64, mut pages: usize) {
    let mut create = false;
    let mut cancel = false;
    let presets = [
        ("US Letter (8.5 × 11 in)", 612.0, 792.0),
        ("A4 (210 × 297 mm)", 595.28, 841.89),
        ("Legal (8.5 × 14 in)", 612.0, 1008.0),
        ("Tabloid (11 × 17 in)", 792.0, 1224.0),
    ];
    egui::Window::new("New Blank PDF")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Size:");
                egui::ComboBox::from_id_salt("weave_blank_preset")
                    .selected_text(presets.get(preset).map_or("Custom", |p| p.0))
                    .show_ui(ui, |ui| {
                        for (i, (lbl, w, h)) in presets.iter().enumerate() {
                            if ui.selectable_value(&mut preset, i, *lbl).clicked() {
                                width_pt = *w;
                                height_pt = *h;
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.add(egui::DragValue::new(&mut pages).range(1..=500));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Create").clicked() {
                    create = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
    if create {
        app.create_blank_pdf(width_pt, height_pt, pages);
    } else if !cancel {
        app.modal = Some(ModalState::NewBlank {
            preset,
            width_pt,
            height_pt,
            pages,
        });
    }
}

fn show_combine(app: &mut WeaveApp, ctx: &egui::Context, mut items: Vec<CombineEntry>, mut output_name: String) {
    let mut close = false;
    let mut run = false;
    egui::Window::new("Merge / Combine Files into One PDF")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(520.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("+ Add Files…").clicked()
                    && let Some(files) = rfd::FileDialog::new()
                        .add_filter("PDF, Images & Text", &["pdf", "png", "jpg", "jpeg", "txt"])
                        .pick_files()
                {
                    for f in files {
                        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        items.push(CombineEntry {
                            path: f,
                            name,
                            range: String::new(),
                            pages: None,
                            in_memory: None,
                        });
                    }
                }
                if let Some(doc) = app.active_doc()
                    && ui.button("+ Add Active Tab").clicked()
                {
                    items.push(CombineEntry {
                        path: doc.path.as_deref().map(PathBuf::from).unwrap_or_default(),
                        name: doc.name.clone(),
                        range: String::new(),
                        pages: Some(doc.info.pages.len()),
                        in_memory: Some(doc.bytes.clone()),
                    });
                }
                if ui.add_enabled(items.len() >= 2, egui::Button::new("Reverse")).clicked() {
                    items.reverse();
                }
                if ui.add_enabled(!items.is_empty(), egui::Button::new("Clear")).clicked() {
                    items.clear();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Output file name:");
                ui.text_edit_singleline(&mut output_name);
            });
            ui.add_space(6.0);
            let mut move_up = None;
            let mut move_down = None;
            let mut remove = None;
            let count = items.len();
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for (i, item) in items.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let pg_info = item.pages.map_or_else(String::new, |n| format!(" ({n}p)"));
                        ui.label(RichText::new(format!("{}{pg_info}", item.name)).strong());
                        ui.add(egui::TextEdit::singleline(&mut item.range).hint_text("All pages (e.g. 1-3)").desired_width(120.0));
                        if i > 0 && ui.small_button("↑").clicked() {
                            move_up = Some(i);
                        }
                        if i + 1 < count && ui.small_button("↓").clicked() {
                            move_down = Some(i);
                        }
                        if ui.small_button("×").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
            if let Some(i) = move_up {
                items.swap(i, i - 1);
            }
            if let Some(i) = move_down {
                items.swap(i, i + 1);
            }
            if let Some(i) = remove {
                items.remove(i);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Merge PDFs").clicked() && !items.is_empty() {
                    run = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if run {
        let name = if output_name.trim().is_empty() {
            "Combined.pdf".to_string()
        } else {
            output_name.trim().to_string()
        };
        app.start_job("Merging files…", move || {
            let sess = weave_engine::Session::new();
            let mut sources = Vec::new();
            for entry in items {
                let raw = match entry.in_memory {
                    Some(b) => b,
                    None => Arc::new(std::fs::read(&entry.path).map_err(|e| format!("{}: {e}", entry.name))?),
                };
                let pdf = sess.as_pdf(&entry.name, &raw).map_err(|e| e.to_string())?;
                let range = (!entry.range.trim().is_empty()).then(|| entry.range.trim().to_string());
                sources.push((entry.name, pdf, range));
            }
            let bytes = sess.combine_ranges(&sources).map_err(|e| e.to_string())?;
            Ok(JobKind::Combine { name, bytes })
        });
    } else if !close {
        app.modal = Some(ModalState::Combine { items, output_name });
    }
}

fn show_export(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut kind: ExportKind,
    mut dpi: f64,
    mut image_format: ImageFormat,
    mut page_range: String,
) {
    let mut close = false;
    let mut run = false;
    egui::Window::new("Export PDF")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Format:");
                egui::ComboBox::from_id_salt("weave_export_kind")
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for k in [
                            ExportKind::Docx,
                            ExportKind::Pptx,
                            ExportKind::Html,
                            ExportKind::Rtf,
                            ExportKind::Markdown,
                            ExportKind::PlainText,
                            ExportKind::Images,
                            ExportKind::ExtractImages,
                        ] {
                            ui.selectable_value(&mut kind, k, k.label());
                        }
                    });
            });
            if kind == ExportKind::Images {
                ui.horizontal(|ui| {
                    ui.label("Image type:");
                    ui.radio_value(&mut image_format, ImageFormat::Png, "PNG");
                    ui.radio_value(&mut image_format, ImageFormat::Jpeg { quality: 90 }, "JPEG");
                    ui.radio_value(&mut image_format, ImageFormat::Tiff, "TIFF");
                });
                ui.horizontal(|ui| {
                    ui.label("DPI:");
                    ui.add(egui::DragValue::new(&mut dpi).range(72.0..=600.0).speed(5.0));
                });
            }
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.add(egui::TextEdit::singleline(&mut page_range).hint_text("All pages (or 1-3, 5)"));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Export…").clicked() {
                    run = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if run {
        launch_export(app, kind, dpi, image_format, &page_range);
        return;
    }
    if !close {
        app.modal = Some(ModalState::Export {
            kind,
            dpi,
            image_format,
            page_range,
        });
    }
}

fn launch_export(app: &mut WeaveApp, kind: ExportKind, dpi: f64, image_format: ImageFormat, page_range: &str) {
    let Some(doc) = app.active_doc() else { return };
    let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
    let total = doc.info.pages.len();
    let pages = if page_range.trim().is_empty() {
        (0..total).collect::<Vec<_>>()
    } else {
        weave_print::select_pages(total, Some(page_range), &[], weave_print::Subset::All, false).unwrap_or_else(|_| (0..total).collect())
    };
    let src = doc.export_source();

    match kind {
        ExportKind::Docx | ExportKind::Pptx | ExportKind::Html | ExportKind::Rtf | ExportKind::Markdown | ExportKind::PlainText => {
            let ext = match kind {
                ExportKind::Docx => "docx",
                ExportKind::Pptx => "pptx",
                ExportKind::Html => "html",
                ExportKind::Rtf => "rtf",
                ExportKind::Markdown => "md",
                _ => "txt",
            };
            let Some(dest) = rfd::FileDialog::new()
                .set_file_name(format!("{stem}.{ext}"))
                .add_filter(kind.label(), &[ext])
                .save_file()
            else {
                return;
            };
            if kind == ExportKind::PlainText {
                app.start_job("Exporting text…", move || {
                    let mut exp = Exporter::from_source(src);
                    let txt = exp.text_of(&pages)?;
                    Ok(JobKind::ExportOffice {
                        path: dest,
                        bytes: txt.into_bytes(),
                    })
                });
            } else {
                let fmt = match kind {
                    ExportKind::Docx => OfficeFormat::Docx,
                    ExportKind::Pptx => OfficeFormat::Pptx,
                    ExportKind::Html => OfficeFormat::Html,
                    ExportKind::Rtf => OfficeFormat::Rtf,
                    _ => OfficeFormat::Markdown,
                };
                let bytes = doc.export_office(fmt);
                app.start_job("Exporting document…", move || Ok(JobKind::ExportOffice { path: dest, bytes }));
            }
        }
        ExportKind::Images => {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
            app.start_job("Exporting page images…", move || {
                let mut exp = Exporter::from_source(src);
                let mut count = 0usize;
                let ext = image_format.extension();
                exp.images(&pages, dpi, image_format, |p, data| {
                    let out = dir.join(format!("{stem}_Page_{:04}.{ext}", p + 1));
                    write_atomic_file(&out, &data).map_err(|e| e.to_string())?;
                    count += 1;
                    Ok(())
                })?;
                Ok(JobKind::ExportImages { dir, count })
            });
        }
        ExportKind::ExtractImages => {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
            app.start_job("Extracting embedded images…", move || {
                let exported = weave_engine::export::extract_images(&src, &pages, 16)?;
                let mut count = 0usize;
                for (idx, img) in exported.images.iter().enumerate() {
                    let fname = weave_engine::export::image_file_name(&stem, img, idx + 1, src.pages);
                    write_atomic_file(&dir.join(fname), &img.data).map_err(|e| e.to_string())?;
                    count += 1;
                }
                Ok(JobKind::ExportImages { dir, count })
            });
        }
    }
}

fn show_split(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut mode: SplitMode,
    mut every_n: usize,
    mut parts_n: usize,
    custom_ranges: String,
) {
    let mut close = false;
    let mut run = false;
    egui::Window::new("Split PDF")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.radio_value(&mut mode, SplitMode::EveryN, "Split every N pages:");
            if mode == SplitMode::EveryN {
                ui.add(egui::DragValue::new(&mut every_n).range(1..=500));
            }
            ui.radio_value(&mut mode, SplitMode::Parts, "Split into N equal parts:");
            if mode == SplitMode::Parts {
                ui.add(egui::DragValue::new(&mut parts_n).range(2..=100));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Choose Folder & Split…").clicked() {
                    run = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if run {
        if let Some(id) = app.active_doc_id()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            let stem = app
                .active_doc()
                .map(|d| d.name.trim_end_matches(".pdf").to_string())
                .unwrap_or_else(|| "part".into());
            let page_count = app.active_doc().map_or(1, |d| d.info.pages.len());
            let by = match mode {
                SplitMode::EveryN => weave_engine::SplitBy::PageCount(every_n.max(1)),
                SplitMode::Parts => {
                    let parts = parts_n.max(2).min(page_count.max(1));
                    let cuts = (1..parts).map(|i| (i * page_count) / parts).collect();
                    weave_engine::SplitBy::Before(cuts)
                }
            };
            match app.session.split(id, &by) {
                Ok(parts) => {
                    let count = parts.len();
                    for (start, end, bytes) in parts {
                        let out = dir.join(format!("{stem}_p{start}-{end}.pdf"));
                        let _ = write_atomic_file(&out, &bytes);
                    }
                    app.toast(format!("Split into {count} PDF file(s)"), false);
                }
                Err(e) => app.toast(e.to_string(), true),
            }
        }
        return;
    }
    if !close {
        app.modal = Some(ModalState::Split {
            mode,
            every_n,
            parts_n,
            custom_ranges,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn show_security(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut open_pw: String,
    mut owner_pw: String,
    mut require_open: bool,
    mut require_perms: bool,
    mut printing: usize,
    changes: usize,
    mut copy: bool,
    mut accessibility: bool,
    mut error: Option<String>,
) {
    let mut close = false;
    let mut apply = false;
    egui::Window::new("Password & Permissions (AES-256)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(420.0)
        .show(ctx, |ui| {
            ui.checkbox(&mut require_open, "Require a password to open the document");
            if require_open {
                ui.add(egui::TextEdit::singleline(&mut open_pw).password(true).hint_text("Open password"));
            }
            ui.add_space(6.0);
            ui.checkbox(&mut require_perms, "Restrict editing and printing with a permissions password");
            if require_perms {
                ui.add(egui::TextEdit::singleline(&mut owner_pw).password(true).hint_text("Permissions password"));
                ui.horizontal(|ui| {
                    ui.label("Printing:");
                    ui.radio_value(&mut printing, 0, "None");
                    ui.radio_value(&mut printing, 1, "Low Res");
                    ui.radio_value(&mut printing, 2, "High Res");
                });
                ui.checkbox(&mut copy, "Allow copying text and images");
                ui.checkbox(&mut accessibility, "Allow screen reader access");
            }
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply Security").clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if apply {
        let prot = make_protection(
            require_open.then_some(open_pw.clone()),
            require_perms.then_some(owner_pw.clone()),
            printing,
            changes,
            copy,
            accessibility,
        );
        if let Some(id) = app.active_doc_id() {
            if app.apply_edit(id, Edit::Protect(prot)) {
                app.toast("Password protection applied (save to write to disk)", false);
                return;
            }
            error = Some("Passwords must be non-empty and distinct.".into());
        }
    }
    if !close {
        app.modal = Some(ModalState::Security {
            open_pw,
            owner_pw,
            require_open,
            require_perms,
            printing,
            changes,
            copy,
            accessibility,
            error,
        });
    }
}

fn show_unlock_owner(app: &mut WeaveApp, ctx: &egui::Context, mut password: String, mut error: Option<String>) {
    let mut close = false;
    let mut unlock = false;
    egui::Window::new("Unlock Permissions")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("Enter the permissions password:");
            ui.add(egui::TextEdit::singleline(&mut password).password(true));
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            }
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Unlock").clicked() {
                    unlock = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if unlock && let Some(id) = app.active_doc_id() {
        match app.session.unlock(id, &password) {
            Ok(()) => {
                app.toast("Document permissions unlocked", false);
                return;
            }
            Err(e) => error = Some(e.to_string()),
        }
    }
    if !close {
        app.modal = Some(ModalState::UnlockOwner { password, error });
    }
}

#[allow(clippy::too_many_arguments)]
fn show_watermark(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut text: String,
    mut opacity: f32,
    mut rotation: f32,
    mut font_size: f32,
    color: [f32; 3],
    mut behind: bool,
    mut range: String,
) {
    let mut close = false;
    let mut apply = false;
    let mut remove = false;
    egui::Window::new("Add Watermark")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Text:");
                ui.text_edit_singleline(&mut text);
            });
            ui.horizontal(|ui| {
                ui.label("Opacity:");
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size.y = 16.0;
                    ui.add(egui::Slider::new(&mut opacity, 0.1..=1.0));
                });
            });
            ui.horizontal(|ui| {
                ui.label("Rotation:");
                ui.add(egui::DragValue::new(&mut rotation).range(-180.0..=180.0).suffix("°"));
                ui.label("Size:");
                ui.add(egui::DragValue::new(&mut font_size).range(12.0..=144.0).suffix(" pt"));
            });
            ui.checkbox(&mut behind, "Place behind page content");
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.add(egui::TextEdit::singleline(&mut range).hint_text("All pages"));
            });
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply").clicked() {
                    apply = true;
                }
                if ui.button("Remove Existing").clicked() {
                    remove = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if remove && let Some(id) = app.active_doc_id() {
        app.apply_edit(id, Edit::RemoveMarks { kind: MarkKind::Watermark });
        return;
    }
    if apply && let Some(id) = app.active_doc_id() {
        let pages = parse_range_or_all(app, &range);
        let wm = Watermark {
            text: text.clone(),
            opacity: f64::from(opacity),
            rotation: f64::from(rotation),
            font_size: f64::from(font_size),
            color: color.map(f64::from),
            behind,
            ..Watermark::default()
        };
        app.apply_edit(
            id,
            Edit::AddWatermark {
                pages,
                settings: wm,
                replace: true,
                file: None,
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::Watermark {
            text,
            opacity,
            rotation,
            font_size,
            color,
            behind,
            range,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn show_header_footer(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut text: [String; 6],
    mut font_size: f32,
    color: [f32; 3],
    mut shrink: bool,
    mut start_number: u32,
    range: String,
) {
    let mut close = false;
    let mut apply = false;
    let mut remove = false;
    egui::Window::new("Headers & Footers")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(480.0)
        .show(ctx, |ui| {
            ui.label("Tokens: <<1>> page, <<n>> total, <<Page 1 of n>>, <<yyyy-mm-dd>>, <<bates:6>>");
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Preset: Page 1 of N").clicked() {
                    text[4] = "Page <<1>> of <<n>>".to_string();
                }
                if ui.small_button("Preset: Bates Numbering").clicked() {
                    text[5] = "<<bates:6>>".to_string();
                }
                if ui.small_button("Preset: Date Header").clicked() {
                    text[2] = "<<yyyy-mm-dd>>".to_string();
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut text[0]).hint_text("Header Left").desired_width(140.0));
                ui.add(egui::TextEdit::singleline(&mut text[1]).hint_text("Header Center").desired_width(140.0));
                ui.add(egui::TextEdit::singleline(&mut text[2]).hint_text("Header Right").desired_width(140.0));
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut text[3]).hint_text("Footer Left").desired_width(140.0));
                ui.add(egui::TextEdit::singleline(&mut text[4]).hint_text("Footer Center").desired_width(140.0));
                ui.add(egui::TextEdit::singleline(&mut text[5]).hint_text("Footer Right").desired_width(140.0));
            });
            ui.horizontal(|ui| {
                ui.label("Size:");
                ui.add(egui::DragValue::new(&mut font_size).range(6.0..=36.0).suffix(" pt"));
                ui.label("Start #:");
                ui.add(egui::DragValue::new(&mut start_number).range(1..=9999));
                ui.checkbox(&mut shrink, "Shrink content to avoid overlap");
            });
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply").clicked() {
                    apply = true;
                }
                if ui.button("Remove Existing").clicked() {
                    remove = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if remove && let Some(id) = app.active_doc_id() {
        app.apply_edit(id, Edit::RemoveMarks { kind: MarkKind::HeaderFooter });
        return;
    }
    if apply && let Some(id) = app.active_doc_id() {
        let pages = parse_range_or_all(app, &range);
        let hf = HeaderFooter {
            text: text.clone(),
            font_size: f64::from(font_size),
            color: color.map(f64::from),
            shrink,
            start_number,
            ..HeaderFooter::default()
        };
        app.apply_edit(
            id,
            Edit::AddHeaderFooter {
                pages,
                settings: hf,
                replace: true,
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::HeaderFooter {
            text,
            font_size,
            color,
            shrink,
            start_number,
            range,
        });
    }
}

fn show_background(app: &mut WeaveApp, ctx: &egui::Context, mut color: [f32; 3], mut opacity: f32, range: String) {
    let mut close = false;
    let mut apply = false;
    let mut remove = false;
    egui::Window::new("Page Background")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Color:");
                ui.color_edit_button_rgb(&mut color);
            });
            ui.horizontal(|ui| {
                ui.label("Opacity:");
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size.y = 16.0;
                    ui.add(egui::Slider::new(&mut opacity, 0.1..=1.0));
                });
            });
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply").clicked() {
                    apply = true;
                }
                if ui.button("Remove Existing").clicked() {
                    remove = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if remove && let Some(id) = app.active_doc_id() {
        app.apply_edit(id, Edit::RemoveMarks { kind: MarkKind::Background });
        return;
    }
    if apply && let Some(id) = app.active_doc_id() {
        let pages = parse_range_or_all(app, &range);
        let bg = Background {
            color: color.map(f64::from),
            opacity: f64::from(opacity),
            ..Background::default()
        };
        app.apply_edit(
            id,
            Edit::AddBackground {
                pages,
                settings: bg,
                replace: true,
                file: None,
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::Background { color, opacity, range });
    }
}

fn show_crop(app: &mut WeaveApp, ctx: &egui::Context, mut top: f64, mut bottom: f64, mut left: f64, mut right: f64, mut all_pages: bool) {
    let mut close = false;
    let mut apply = false;
    let mut reset = false;
    egui::Window::new("Crop Pages (points)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Top:");
                ui.add(egui::DragValue::new(&mut top).range(0.0..=300.0));
                ui.label("Bottom:");
                ui.add(egui::DragValue::new(&mut bottom).range(0.0..=300.0));
            });
            ui.horizontal(|ui| {
                ui.label("Left:");
                ui.add(egui::DragValue::new(&mut left).range(0.0..=300.0));
                ui.label("Right:");
                ui.add(egui::DragValue::new(&mut right).range(0.0..=300.0));
            });
            ui.checkbox(&mut all_pages, "Apply to all pages");
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Crop").clicked() {
                    apply = true;
                }
                if ui.button("Reset").clicked() {
                    reset = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if (apply || reset) && let Some(tab_idx) = app.active_tab {
        let id = app.tabs[tab_idx].doc_id;
        let total = app.session.get(id).map_or(1, |d| d.info.pages.len());
        let pages = if all_pages { (0..total).collect() } else { vec![app.tabs[tab_idx].current_page] };
        let spec = if reset {
            BoxSpec::Remove
        } else {
            BoxSpec::Margins([left, bottom, right, top])
        };
        app.apply_edit(
            id,
            Edit::SetPageBox {
                pages,
                which: PageBox::Crop,
                spec,
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::Crop {
            top,
            bottom,
            left,
            right,
            all_pages,
        });
    }
}

fn show_optimize(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut target_dpi: f32,
    mut drop_metadata: bool,
    mut drop_bookmarks: bool,
    mut drop_attachments: bool,
    last_report: Option<(usize, usize, usize)>,
) {
    let mut close = false;
    let mut run = false;
    egui::Window::new("Optimize & Reduce PDF Size")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Downsample images to:");
                ui.add(egui::DragValue::new(&mut target_dpi).range(72.0..=300.0).suffix(" DPI"));
            });
            ui.checkbox(&mut drop_metadata, "Discard document metadata");
            ui.checkbox(&mut drop_bookmarks, "Discard bookmarks");
            ui.checkbox(&mut drop_attachments, "Discard attachments");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Optimize Copy").clicked() {
                    run = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
    if run && let Some(doc) = app.active_doc() {
        let doc_id = doc.id;
        let orig_len = doc.bytes.len();
        let mut settings = optimize::Settings::default();
        settings.color.target_ppi = f64::from(target_dpi);
        settings.gray.target_ppi = f64::from(target_dpi);
        let mut discard = Vec::new();
        if drop_metadata {
            discard.push(Hidden::Metadata);
        }
        if drop_bookmarks {
            discard.push(Hidden::Bookmarks);
        }
        if drop_attachments {
            discard.push(Hidden::Attachments);
        }
        match app.session.optimized_bytes(doc_id, &settings, &discard) {
            Ok((bytes, report)) => {
                app.start_job("Finishing optimization…", move || {
                    Ok(JobKind::Optimize {
                        doc_id,
                        bytes,
                        orig_len,
                        merged: report.merged,
                    })
                });
                return;
            }
            Err(e) => app.toast(e.to_string(), true),
        }
    }
    if !close {
        app.modal = Some(ModalState::Optimize {
            target_dpi,
            drop_metadata,
            drop_bookmarks,
            drop_attachments,
            last_report,
        });
    }
}

fn show_redact_audit(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    findings: Vec<weave_audit::AuditFinding>,
    error: Option<String>,
) {
    let mut close = false;
    let mut jump = None;
    egui::Window::new("Faux-Redaction Audit")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(460.0)
        .show(ctx, |ui| {
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            } else if findings.is_empty() {
                ui.label(RichText::new("No faux redactions or unapplied redaction marks found.").color(app.palette.accent));
            } else {
                ui.label(RichText::new(format!("Found {} potential exposure(s):", findings.len())).strong());
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for f in &findings {
                        sedge_kit::section_card(ui, "", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("Page {} · {:?}", f.page + 1, f.kind)).strong());
                                if ui.small_button("Go to page").clicked() {
                                    jump = Some(f.page);
                                }
                            });
                            if !f.covered_text.is_empty() {
                                ui.label(RichText::new(format!("Exposed text: \"{}\"", f.covered_text)).size(12.0));
                            }
                        });
                    }
                });
            }
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                close = true;
            }
        });
    if let Some(p) = jump
        && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
    {
        tab.current_page = p;
        tab.scroll_to_page = Some(p);
        return;
    }
    if !close {
        app.modal = Some(ModalState::RedactAudit { findings, error });
    }
}

fn show_compare(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut other_path: String,
    result: Option<weave_engine::compare::Comparison>,
    mut error: Option<String>,
) {
    let mut close = false;
    let mut run = false;
    egui::Window::new("Compare Documents")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(470.0)
        .min_width(440.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let te_w = (ui.available_width() - 96.0).max(180.0);
                ui.add(egui::TextEdit::singleline(&mut other_path).hint_text("Second PDF to compare against").desired_width(te_w));
                let browse_btn = egui::Button::new("Browse…")
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .min_size(Vec2::new(84.0, 26.0));
                if ui.add(browse_btn).clicked()
                    && let Some(f) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_file()
                {
                    other_path = f.to_string_lossy().into_owned();
                }
            });
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            }
            if let Some(cmp) = &result {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{} difference(s) found.", cmp.changes.len())).strong());
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for ch in cmp.changes.iter().take(60) {
                        ui.label(format!("{:?} (p.{}): \"{}\"", ch.kind, ch.new.page + 1, ch.new.text));
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Compare").clicked() {
                    run = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
    if run && let Some(cur_id) = app.active_doc_id() {
        match std::fs::read(other_path.trim()) {
            Ok(bytes) => {
                let mut temp_sess = weave_engine::Session::new();
                if let Some(cur_doc) = app.session.get(cur_id) {
                    let cur_bytes = cur_doc.bytes.clone();
                    let cur_name = cur_doc.name.clone();
                    let pw = cur_doc.password.clone();
                    match (
                        temp_sess.open(cur_name, None, cur_bytes, pw.as_deref()),
                        temp_sess.open("Other.pdf", None, Arc::new(bytes), None),
                    ) {
                        (Ok(a), Ok(b)) => match temp_sess.compare(a, b) {
                            Ok(comparison) => {
                                app.modal = Some(ModalState::Compare {
                                    other_path,
                                    result: Some(comparison),
                                    error: None,
                                });
                                return;
                            }
                            Err(e) => error = Some(e.to_string()),
                        },
                        (Err(e), _) | (_, Err(e)) => error = Some(e.to_string()),
                    }
                }
            }
            Err(e) => error = Some(e.to_string()),
        }
    }
    if !close {
        app.modal = Some(ModalState::Compare { other_path, result, error });
    }
}

fn show_preflight(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut level: usize,
    mut issues: Vec<weave_preflight::Issue>,
    mut a11y_report: Option<A11yReport>,
) {
    let mut close = false;
    let mut fix_pdfa = false;
    let mut rm_pdfa = false;
    let mut rm_pdfx = false;
    let mut auto_tag = false;
    let mut refresh = false;
    let mut open_checker = false;
    let mut open_wizard = false;
    let mut open_print_prod = false;

    let declared = app.active_doc().map(weave_engine::Document::standards).unwrap_or_default();

    egui::Window::new("Apply PDF Standards & Preflight (PDF/A, PDF/UA, PDF/X)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(500.0)
        .show(ctx, |ui| {
            let pdfa_lbl = declared.pdfa.as_ref().map_or_else(|| "None".into(), |(p, c)| format!("PDF/A-{p}{c}"));
            let pdfua_lbl = declared.pdfua.map_or_else(|| "None".into(), |u| format!("PDF/UA-{u}"));
            let intent_lbl = if declared.output_intents.is_empty() { "None".into() } else { declared.output_intents.join(", ") };
            ui.label(RichText::new(format!("Declared: {pdfa_lbl} · {pdfua_lbl} · Intents: {intent_lbl}")).size(12.0).color(app.palette.muted));
            ui.horizontal(|ui| {
                ui.label("Verify PDF/A profile:");
                if ui.radio_value(&mut level, 0, "PDF/A-2b").changed() || ui.radio_value(&mut level, 1, "PDF/A-3b").changed() {
                    refresh = true;
                }
            });
            sedge_kit::section_card(ui, &format!("PDF/A Verification ({} issue(s))", issues.len()), |ui| {
                if issues.is_empty() {
                    ui.label("Passes PDF/A checks.");
                } else {
                    egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                        for iss in issues.iter().take(25) {
                            ui.label(RichText::new(format!("• {}", iss.message)).size(12.0));
                        }
                    });
                }
            });
            ui.add_space(6.0);
            let failed_rules: Vec<_> = a11y_report
                .as_ref()
                .map(|r| r.results.iter().filter(|rr| rr.status == A11yStatus::Failed).collect())
                .unwrap_or_default();
            let manual_count = a11y_report.as_ref().map_or(0, |r| r.count(A11yStatus::Manual));
            sedge_kit::section_card(
                ui,
                &format!("PDF/UA Accessibility ({} failed, {} manual)", failed_rules.len(), manual_count),
                |ui| {
                    if failed_rules.is_empty() {
                        ui.label("No automated accessibility failures detected.");
                    } else {
                        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                            for rr in failed_rules.iter().take(25) {
                                ui.label(RichText::new(format!("• {}", rr.rule.name())).size(12.0));
                            }
                        });
                    }
                },
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if sedge_kit::suggested_button(ui, "Save / Convert as PDF/A").clicked() {
                    fix_pdfa = true;
                }
                if ui.button("Auto-Tag Text (PDF/UA)").clicked() {
                    auto_tag = true;
                }
                if ui.button("Make Accessible…").clicked() {
                    open_wizard = true;
                }
                if ui.button("Open A11y Checker").clicked() {
                    open_checker = true;
                }
                if ui.button("Print Production (PDF/X)…").clicked() {
                    open_print_prod = true;
                }
                if declared.pdfa.is_some() && ui.button("Clear PDF/A ID").clicked() {
                    rm_pdfa = true;
                }
                if !declared.output_intents.is_empty() && ui.button("Clear PDF/X ID").clicked() {
                    rm_pdfx = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if open_checker {
        app.run_a11y_check();
        return;
    }
    if open_wizard {
        app.start_make_accessible_modal();
        return;
    }
    if open_print_prod {
        app.start_print_production_modal();
        return;
    }
    if let Some(id) = app.active_doc_id() {
        let lvl = if level == 1 { PdfaLevel::A3b } else { PdfaLevel::A2b };
        if fix_pdfa {
            app.apply_edit(id, Edit::ConvertPdfA { level: lvl });
            refresh = true;
        }
        if auto_tag {
            app.apply_edit(id, Edit::AutoTagDocument);
            refresh = true;
        }
        if rm_pdfa {
            app.apply_edit(id, Edit::RemoveStandardId { standard: Standard::PdfA });
            refresh = true;
        }
        if rm_pdfx {
            app.apply_edit(id, Edit::RemoveStandardId { standard: Standard::PdfX });
            refresh = true;
        }
        if refresh && let Some(doc) = app.session.get(id) {
            issues = doc.pdfa_verify(lvl);
            a11y_report = doc.accessibility_check(&weave_engine::a11y::Options::default());
        }
    }
    if !close {
        app.modal = Some(ModalState::Preflight { level, issues, a11y_report });
    }
}

#[allow(clippy::too_many_arguments)]
fn show_print(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut range: String,
    mut copies: u32,
    mut grayscale: bool,
    mut raster: bool,
    mut dpi: f64,
    mut status: Option<String>,
) {
    let mut close = false;
    let mut submit_print = false;
    let mut save_pdf = false;
    let printers = spool::printer_queues();

    egui::Window::new("Print Document")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(400.0)
        .show(ctx, |ui| {
            ui.label(format!("Detected printers: {}", printers.len()));
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.add(egui::TextEdit::singleline(&mut range).hint_text("All pages (or 1-3)"));
            });
            ui.horizontal(|ui| {
                ui.label("Copies:");
                ui.add(egui::DragValue::new(&mut copies).range(1..=99));
                ui.checkbox(&mut grayscale, "Grayscale");
            });
            ui.checkbox(&mut raster, "Print as image (compatibility mode)");
            if raster {
                ui.horizontal(|ui| {
                    ui.label("DPI:");
                    ui.add(egui::DragValue::new(&mut dpi).range(150.0..=600.0));
                });
            }
            if let Some(st) = &status {
                ui.label(RichText::new(st).color(app.palette.accent));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!printers.is_empty(), egui::Button::new("Print")).clicked() {
                    submit_print = true;
                }
                if ui.button("Save Print-Ready PDF…").clicked() {
                    save_pdf = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if (submit_print || save_pdf) && let Some(doc) = app.active_doc() {
        let total = doc.info.pages.len();
        let pages = if range.trim().is_empty() {
            (0..total).collect()
        } else {
            weave_print::select_pages(total, Some(&range), &[], weave_print::Subset::All, false).unwrap_or_else(|_| (0..total).collect())
        };
        let settings = print::Settings {
            pages,
            raster: raster.then_some(print::Raster {
                dpi,
                grayscale,
                colour: None,
            }),
            ..print::Settings::default()
        };
        match app.session.print_pdf(doc.id, &settings) {
            Ok(bytes) => {
                if save_pdf {
                    if let Some(dest) = rfd::FileDialog::new().set_file_name("print-ready.pdf").save_file() {
                        let _ = write_atomic_file(&dest, &bytes);
                        status = Some("Saved print-ready PDF".into());
                    }
                } else if let Some(first) = printers.first() {
                    let mut job = spool::Job {
                        printer: Some(first.name.clone()),
                        title: doc.name.clone(),
                        copies,
                        grayscale,
                        ..spool::Job::default()
                    };
                    let bytes = weave_engine::spooler::spooler_copy(bytes, &mut job, false);
                    match spool::submit(&bytes, &job) {
                        Ok(msg) => {
                            app.toast(format!("Sent to printer: {msg}"), false);
                            return;
                        }
                        Err(e) => status = Some(e.to_string()),
                    }
                }
            }
            Err(e) => status = Some(e.to_string()),
        }
    }
    if !close {
        app.modal = Some(ModalState::Print {
            range,
            copies,
            grayscale,
            raster,
            dpi,
            status,
        });
    }
}

fn show_properties(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(doc) = app.active_doc() else {
        app.modal = None;
        return;
    };
    let doc_id = doc.id;
    let name = doc.name.clone();
    let version = doc.info.pdf_version.clone();
    let pages = doc.info.pages.len();
    let size_kb = doc.info.file_size as f64 / 1024.0;
    let mut title = doc.info.title.clone().unwrap_or_default();
    let mut author = doc.info.author.clone().unwrap_or_default();
    let mut subject = doc.info.subject.clone().unwrap_or_default();
    let mut keywords = doc.info.keywords.clone().unwrap_or_default();
    let sec = doc.security_summary();
    let fonts = doc.info.fonts.clone();
    let modify = doc.allows_modification();

    let mut close = false;
    let mut save_meta = false;

    egui::Window::new(format!("Properties — {name}"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(470.0)
        .show(ctx, |ui| {
            sedge_kit::section_card(ui, "File & Metadata", |ui| {
                ui.label(format!("PDF {version} · {pages} pages · {size_kb:.1} KB"));
                ui.horizontal(|ui| {
                    ui.label("Title:");
                    ui.text_edit_singleline(&mut title);
                });
                ui.horizontal(|ui| {
                    ui.label("Author:");
                    ui.text_edit_singleline(&mut author);
                });
                ui.horizontal(|ui| {
                    ui.label("Subject:");
                    ui.text_edit_singleline(&mut subject);
                });
                ui.horizontal(|ui| {
                    ui.label("Keywords:");
                    ui.text_edit_singleline(&mut keywords);
                });
            });
            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Security", |ui| {
                if let Some(s) = &sec {
                    ui.label(format!("Encryption: {} (Owner: {})", s.method, if s.owner { "Yes" } else { "No" }));
                } else {
                    ui.label("Unencrypted document");
                }
            });
            ui.add_space(6.0);
            sedge_kit::section_card(ui, &format!("Fonts ({})", fonts.len()), |ui| {
                egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                    for f in fonts.iter().take(40) {
                        ui.label(RichText::new(format!("{} ({}, {})", f.name, f.kind, if f.embedded { "embedded" } else { "not embedded" })).size(11.5));
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(modify, egui::Button::new("Save Metadata")).clicked() {
                    save_meta = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if save_meta {
        app.apply_edit(
            doc_id,
            Edit::Batch {
                label: "Update metadata".into(),
                edits: vec![
                    Edit::SetInfo { key: "Title".into(), value: title },
                    Edit::SetInfo { key: "Author".into(), value: author },
                    Edit::SetInfo { key: "Subject".into(), value: subject },
                    Edit::SetInfo { key: "Keywords".into(), value: keywords },
                ],
            },
        );
        close = true;
    }
    if close {
        app.modal = None;
    }
}

fn show_sticky_note(app: &mut WeaveApp, ctx: &egui::Context, page: usize, at_user: [f64; 2], mut text: String) {
    let mut close = false;
    let mut add = false;
    egui::Window::new("Add Sticky Note")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).hint_text("Type comment…"));
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Add Note").clicked() {
                    add = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if add && let Some(id) = app.active_doc_id() {
        let shape = Shape::Note {
            at: at_user,
            icon: weave_engine::NoteIcon::Comment,
        };
        let mut style = Style::default_for(&shape);
        style.color = app.markup_color.map(f64::from);
        app.apply_edit(
            id,
            Edit::AddAnnotation(NewAnnotation {
                page,
                shape,
                style,
                contents: text,
                author: app.settings.author_name.clone(),
            }),
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::StickyNoteInput { page, at_user, text });
    }
}

fn show_type_text(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    page: usize,
    at_user: [f64; 2],
    is_box: bool,
    mut text: String,
    mut font_size: f64,
) {
    let mut close = false;
    let mut add = false;
    egui::Window::new(if is_box { "Add Text Box" } else { "Type Text" })
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.add(egui::TextEdit::multiline(&mut text).desired_rows(3).hint_text("Enter text…"));
            ui.horizontal(|ui| {
                ui.label("Size:");
                ui.add(egui::DragValue::new(&mut font_size).range(6.0..=72.0).suffix(" pt"));
            });
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Place Text").clicked() {
                    add = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if add && let Some(id) = app.active_doc_id() {
        let doc = app.session.get(id);
        let info = doc.and_then(|d| d.info.pages.get(page)).cloned();
        if is_box {
            let h = info.as_ref().map_or(792.0, |p| f64::from(p.height));
            let w = info.as_ref().map_or(612.0, |p| f64::from(p.width));
            let pt_view = info
                .as_ref()
                .map_or([at_user[0] as f32, at_user[1] as f32], |p| p.user_to_view(at_user[0] as f32, at_user[1] as f32));
            let x0 = f64::from(pt_view[0]).clamp(12.0, (w - 180.0).max(12.0));
            let y_top = (h - f64::from(pt_view[1])).clamp(40.0, h - 12.0);
            let added = AddedText {
                rect: [x0, y_top - 48.0, (x0 + 220.0).min(w - 12.0), y_top],
                text,
                family: app.text_family,
                bold: app.text_bold,
                italic: app.text_italic,
                size: font_size,
                color: app.markup_color.map(f64::from),
                ..AddedText::default()
            };
            app.apply_edit(id, Edit::AddText { page, text: added });
        } else {
            let rect = [at_user[0], at_user[1] - font_size * 1.4, at_user[0] + 240.0, at_user[1]];
            let shape = Shape::Typewriter { rect, font_size };
            let mut style = Style::default_for(&shape);
            style.color = app.markup_color.map(f64::from);
            app.apply_edit(
                id,
                Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: text,
                    author: app.settings.author_name.clone(),
                }),
            );
        }
        return;
    }
    if !close {
        app.modal = Some(ModalState::TypeTextInput {
            page,
            at_user,
            is_box,
            text,
            font_size,
        });
    }
}

fn show_link_input(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    page: usize,
    rect_user: [f64; 4],
    mut url: String,
    mut dest_page: usize,
    mut is_url: bool,
) {
    let mut close = false;
    let mut add = false;
    let total_pages = app.active_doc().map_or(1, |d| d.info.pages.len());
    egui::Window::new("Add Link")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut is_url, true, "Web URL");
                ui.radio_value(&mut is_url, false, "Page in document");
            });
            if is_url {
                ui.text_edit_singleline(&mut url);
            } else {
                ui.add(egui::DragValue::new(&mut dest_page).range(1..=total_pages));
            }
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Add Link").clicked() {
                    add = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if add && let Some(id) = app.active_doc_id() {
        let action = if is_url {
            LinkAction::Uri(url)
        } else {
            LinkAction::Page {
                page: dest_page.saturating_sub(1),
                zoom: LinkZoom::FitPage,
            }
        };
        app.apply_edit(
            id,
            Edit::AddLink {
                page,
                rect: rect_user,
                action,
                style: LinkStyle::default(),
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::LinkInput {
            page,
            rect_user,
            url,
            dest_page,
            is_url,
        });
    }
}

fn show_bookmark_add(app: &mut WeaveApp, ctx: &egui::Context, page: usize, mut title: String) {
    let mut close = false;
    let mut add = false;
    egui::Window::new("Add Bookmark")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Title:");
                ui.text_edit_singleline(&mut title);
            });
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Add").clicked() {
                    add = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    if add && let Some(id) = app.active_doc_id() {
        let idx = app.active_doc().map_or(0, |d| d.info.outline.len());
        app.apply_edit(
            id,
            Edit::AddBookmark {
                parent: Vec::new(),
                index: idx,
                title,
                page,
                left: None,
                top: None,
            },
        );
        return;
    }
    if !close {
        app.modal = Some(ModalState::BookmarkAdd { page, title });
    }
}

fn show_close_confirm(app: &mut WeaveApp, ctx: &egui::Context, tab_index: usize) {
    let name = app
        .tabs
        .get(tab_index)
        .and_then(|t| app.session.get(t.doc_id))
        .map_or_else(|| "Document".to_string(), |d| d.name.clone());
    let mut choice = 0u8;
    egui::Window::new("Unsaved Changes")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("Save changes to \"{name}\" before closing?"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Save").clicked() {
                    choice = 1;
                }
                if ui.button("Don't Save").clicked() {
                    choice = 2;
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
    match choice {
        1 => {
            app.active_tab = Some(tab_index);
            if app.save_active() {
                app.force_close_tab(tab_index);
            }
        }
        2 => app.force_close_tab(tab_index),
        3 => {}
        _ => app.modal = Some(ModalState::CloseConfirm { tab_index }),
    }
}

fn parse_range_or_all(app: &WeaveApp, range: &str) -> Vec<usize> {
    let total = app.active_doc().map_or(1, |d| d.info.pages.len());
    if range.trim().is_empty() {
        (0..total).collect()
    } else {
        weave_print::select_pages(total, Some(range), &[], weave_print::Subset::All, false).unwrap_or_else(|_| (0..total).collect())
    }
}
