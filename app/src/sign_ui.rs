//! QuickSign signature manager (Draw / Type / Upload) and PKCS#12 digital certificate signer.

use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use weave_engine::{Edit, NewAnnotation, Shape, SignOptions, Style, typed_signature_shape};

use crate::settings::{SavedSignature, SignaturePayload};
use crate::state::{ActiveTool, ModalState, QuickSignTab, SignMode, WeaveApp, write_atomic_file};

pub fn show_quicksign_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(ModalState::QuickSignManager {
        tab,
        label,
        is_initials,
        typed_text,
        strokes,
        cur_stroke,
        color,
        uploaded_png,
        error,
    }) = app.modal.take()
    else {
        return;
    };

    let mut tab = tab;
    let mut label = label;
    let mut is_initials = is_initials;
    let mut typed_text = typed_text;
    let mut strokes = strokes;
    let mut cur_stroke = cur_stroke;
    let mut color = color;
    let mut uploaded_png = uploaded_png;
    let mut error = error;

    let mut close = false;
    let mut save_new = false;
    let mut use_existing: Option<u64> = None;
    let mut del_existing: Option<u64> = None;

    let saved = app.settings.saved_signatures.clone();
    let p = app.palette;

    egui::Window::new("QuickSign Profiles")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(470.0)
        .show(ctx, |ui| {
            if !saved.is_empty() {
                sedge_kit::section_card(ui, "Saved Signatures", |ui| {
                    for sig in &saved {
                        ui.horizontal(|ui| {
                            let kind = if sig.is_initials { "Initials" } else { "Signature" };
                            ui.label(RichText::new(format!("{} ({kind})", sig.label)).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Delete").clicked() {
                                    del_existing = Some(sig.id);
                                }
                                if ui.small_button("Place on PDF").clicked() {
                                    use_existing = Some(sig.id);
                                }
                            });
                        });
                    }
                });
                ui.add_space(8.0);
            }

            sedge_kit::section_card(ui, "Create New Signature", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Label:");
                    ui.text_edit_singleline(&mut label);
                    ui.checkbox(&mut is_initials, "Initials");
                });
                ui.horizontal(|ui| {
                    if sedge_kit::pill_small(ui, tab == QuickSignTab::Draw, "Draw").clicked() {
                        tab = QuickSignTab::Draw;
                    }
                    if sedge_kit::pill_small(ui, tab == QuickSignTab::Type, "Type").clicked() {
                        tab = QuickSignTab::Type;
                    }
                    if sedge_kit::pill_small(ui, tab == QuickSignTab::Image, "Upload Image").clicked() {
                        tab = QuickSignTab::Image;
                    }
                });
                ui.add_space(6.0);
                match tab {
                    QuickSignTab::Draw => draw_signature_pad(ui, &p, &mut strokes, &mut cur_stroke, &mut color),
                    QuickSignTab::Type => {
                        ui.horizontal(|ui| {
                            ui.label("Ink:");
                            for (c, lbl) in [([0.08, 0.14, 0.28], "Navy"), ([0.05, 0.05, 0.05], "Black"), ([0.14, 0.45, 0.41], "Teal")] {
                                if sedge_kit::pill_small(ui, color[0] == c[0] && color[2] == c[2], lbl).clicked() {
                                    color = c;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Text:");
                            ui.add(egui::TextEdit::singleline(&mut typed_text).desired_width((ui.available_width() - 8.0).max(180.0)));
                        });
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.0, p.line))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                let ink = Color32::from_rgb((color[0] * 255.0) as u8, (color[1] * 255.0) as u8, (color[2] * 255.0) as u8);
                                let preview = if typed_text.trim().is_empty() { "Signature preview" } else { typed_text.trim() };
                                ui.label(sedge_kit::display(preview, 26.0).color(ink));
                            });
                    }
                    QuickSignTab::Image => {
                        if ui.button("Choose PNG or JPEG…").clicked()
                            && let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file()
                        {
                            match load_signature_image(&path) {
                                Ok(img) => {
                                    uploaded_png = Some(img);
                                    error = None;
                                }
                                Err(e) => error = Some(e),
                            }
                        }
                        if let Some((_, w, h)) = &uploaded_png {
                            ui.label(RichText::new(format!("Image ready ({w} × {h} px)")).size(12.0).color(p.accent));
                        }
                    }
                }
                if let Some(err) = &error {
                    ui.label(RichText::new(err).color(Color32::RED));
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Save & Place").clicked() {
                    save_new = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if let Some(id) = del_existing {
        app.settings.saved_signatures.retain(|s| s.id != id);
        app.settings.save(&app.paths.config);
    }
    if let Some(id) = use_existing {
        app.tool = ActiveTool::QuickSign(id);
        app.toast("Click on the PDF page to place your signature", false);
        return;
    }
    if save_new {
        let payload = match tab {
            QuickSignTab::Draw => {
                if strokes.is_empty() {
                    error = Some("Draw a signature first.".into());
                    None
                } else {
                    Some(SignaturePayload::Drawn { strokes: strokes.clone(), color })
                }
            }
            QuickSignTab::Type => {
                if typed_text.trim().is_empty() {
                    error = Some("Enter text for your signature.".into());
                    None
                } else {
                    Some(SignaturePayload::Typed {
                        text: typed_text.clone(),
                        color,
                    })
                }
            }
            QuickSignTab::Image => match &uploaded_png {
                Some((png, w, h)) => Some(SignaturePayload::Image {
                    png_base64: base64::engine::general_purpose::STANDARD.encode(png),
                    width: *w,
                    height: *h,
                }),
                None => {
                    error = Some("Upload a PNG or JPEG image first.".into());
                    None
                }
            },
        };
        if let Some(payload) = payload {
            let id = app.settings.next_sig_id;
            app.settings.next_sig_id += 1;
            app.settings.saved_signatures.push(SavedSignature {
                id,
                label: if label.trim().is_empty() { "Signature".into() } else { label.trim().to_string() },
                is_initials,
                payload,
            });
            app.settings.save(&app.paths.config);
            app.tool = ActiveTool::QuickSign(id);
            app.toast("Saved signature — click on page to place", false);
            return;
        }
    }

    if !close {
        app.modal = Some(ModalState::QuickSignManager {
            tab,
            label,
            is_initials,
            typed_text,
            strokes,
            cur_stroke,
            color,
            uploaded_png,
            error,
        });
    }
}

fn draw_signature_pad(
    ui: &mut Ui,
    p: &sedge_kit::Palette,
    strokes: &mut Vec<Vec<[f32; 2]>>,
    cur_stroke: &mut Vec<[f32; 2]>,
    color: &mut [f32; 3],
) {
    ui.horizontal(|ui| {
        ui.label("Ink:");
        for (c, lbl) in [([0.08, 0.14, 0.28], "Navy"), ([0.05, 0.05, 0.05], "Black"), ([0.14, 0.45, 0.41], "Teal")] {
            if sedge_kit::pill_small(ui, (*color)[0] == c[0] && (*color)[2] == c[2], lbl).clicked() {
                *color = c;
            }
        }
        if ui.small_button("Clear").clicked() {
            strokes.clear();
            cur_stroke.clear();
        }
    });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(420.0, 140.0), Sense::drag());
    ui.painter().rect_filled(rect, CornerRadius::same(8), Color32::WHITE);
    ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let ink = Color32::from_rgb((color[0] * 255.0) as u8, (color[1] * 255.0) as u8, (color[2] * 255.0) as u8);

    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let nx = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let ny = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        cur_stroke.push([nx, ny]);
    }
    if resp.drag_stopped() && cur_stroke.len() >= 2 {
        strokes.push(std::mem::take(cur_stroke));
    } else if resp.drag_stopped() {
        cur_stroke.clear();
    }

    for st in strokes.iter().chain(std::iter::once(&*cur_stroke)) {
        let pts: Vec<Pos2> = st
            .iter()
            .map(|pt| Pos2::new(rect.left() + pt[0] * rect.width(), rect.top() + pt[1] * rect.height()))
            .collect();
        if pts.len() >= 2 {
            ui.painter().line(pts, Stroke::new(2.2, ink));
        }
    }
    let _ = Rect::ZERO;
}

fn load_signature_image(path: &Path) -> Result<(Vec<u8>, u32, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| format!("Invalid image: {e}"))?;
    let (w, h) = (img.width(), img.height());
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((out, w, h))
}

pub fn show_digital_sign_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(ModalState::DigitalSign {
        mut mode,
        page,
        rect,
        mut selected_sig,
        mut quick_text,
        mut lock_into_page,
        mut p12_path,
        mut password,
        mut reason,
        mut location,
        mut contact,
        mut certify,
        mut visible,
        mut error,
    }) = app.modal.take()
    else {
        return;
    };

    let mut close = false;
    let mut do_normal = false;
    let mut do_cert = false;
    let mut open_manager = false;
    let saved = app.settings.saved_signatures.clone();

    egui::Window::new("Sign Document")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(480.0)
        .min_width(450.0)
        .show(ctx, |ui| {
            sedge_kit::segmented(
                ui,
                "weave_sign_mode",
                &mut mode,
                &[(SignMode::Normal, "Normal Signature"), (SignMode::Certificate, "Secure Digital Signing")],
            );
            ui.add_space(10.0);

            match mode {
                SignMode::Normal => {
                    show_normal_sign_tab(
                        ui,
                        &app.palette,
                        &saved,
                        &mut selected_sig,
                        &mut quick_text,
                        &mut lock_into_page,
                        &mut open_manager,
                    );
                }
                SignMode::Certificate => {
                    show_cert_sign_tab(
                        ui,
                        &mut p12_path,
                        &mut password,
                        &mut reason,
                        &mut location,
                        &mut contact,
                        &mut certify,
                        &mut visible,
                    );
                }
            }

            if let Some(err) = &error {
                ui.add_space(6.0);
                ui.label(RichText::new(err).color(Color32::RED));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let primary_lbl = if mode == SignMode::Normal { "Place Signature" } else { "Sign & Save…" };
                if sedge_kit::suggested_button(ui, primary_lbl).clicked() {
                    if mode == SignMode::Normal {
                        do_normal = true;
                    } else {
                        do_cert = true;
                    }
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });

    if open_manager {
        app.open_quicksign_manager(false);
        return;
    }
    if do_normal {
        match place_normal_signature(app, page, rect, selected_sig, &quick_text, lock_into_page) {
            Ok(()) => return,
            Err(e) => error = Some(e),
        }
    }
    if do_cert {
        match perform_digital_sign(app, page, if visible { rect } else { None }, &p12_path, &password, &reason, &location, &contact, certify) {
            Ok(()) => return,
            Err(e) => error = Some(e),
        }
    }

    if !close {
        app.modal = Some(ModalState::DigitalSign {
            mode,
            page,
            rect,
            selected_sig,
            quick_text,
            lock_into_page,
            p12_path,
            password,
            reason,
            location,
            contact,
            certify,
            visible,
            error,
        });
    }
}

fn show_normal_sign_tab(
    ui: &mut Ui,
    p: &sedge_kit::Palette,
    saved: &[SavedSignature],
    selected_sig: &mut Option<u64>,
    quick_text: &mut String,
    lock_into_page: &mut bool,
    open_manager: &mut bool,
) {
    sedge_kit::section_card(ui, "Signature", |ui| {
        if !saved.is_empty() {
            ui.label(RichText::new("Saved QuickSign profiles:").size(12.0).color(p.muted));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for sig in saved {
                    let active = *selected_sig == Some(sig.id);
                    if sedge_kit::pill_small(ui, active, &sig.label).clicked() {
                        *selected_sig = Some(sig.id);
                    }
                }
                if sedge_kit::pill_small(ui, selected_sig.is_none(), "Type signature").clicked() {
                    *selected_sig = None;
                }
            });
            ui.add_space(6.0);
        }
        if selected_sig.is_none() || saved.is_empty() {
            ui.horizontal(|ui| {
                ui.label("Type name:");
                let w = (ui.available_width() - 8.0).max(180.0);
                ui.add(egui::TextEdit::singleline(quick_text).hint_text("Your signature").desired_width(w));
            });
            if !quick_text.trim().is_empty() {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(sedge_kit::display(quick_text.trim(), 24.0).color(Color32::from_rgb(20, 36, 71)));
                    });
            }
        }
        ui.add_space(4.0);
        if ui.button("Draw or Upload New Signature…").clicked() {
            *open_manager = true;
        }
    });
    ui.add_space(6.0);
    ui.checkbox(lock_into_page, "Lock signature permanently into page content");
}

#[allow(clippy::too_many_arguments)]
fn show_cert_sign_tab(
    ui: &mut Ui,
    p12_path: &mut String,
    password: &mut String,
    reason: &mut String,
    location: &mut String,
    contact: &mut String,
    certify: &mut Option<u8>,
    visible: &mut bool,
) {
    sedge_kit::section_card(ui, "Secure Digital Certificate (PKCS #12)", |ui| {
        ui.horizontal(|ui| {
            let te_w = (ui.available_width() - 96.0).max(180.0);
            ui.add(egui::TextEdit::singleline(p12_path).hint_text("Path to .p12 or .pfx").desired_width(te_w));
            let browse_btn = egui::Button::new("Browse…")
                .wrap_mode(egui::TextWrapMode::Extend)
                .min_size(Vec2::new(84.0, 26.0));
            if ui.add(browse_btn).clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("PKCS #12", &["p12", "pfx"]).pick_file()
            {
                *p12_path = f.to_string_lossy().into_owned();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Password:");
            ui.add(egui::TextEdit::singleline(password).password(true).desired_width((ui.available_width() - 8.0).max(180.0)));
        });
    });
    ui.add_space(8.0);
    sedge_kit::section_card(ui, "Signature Details", |ui| {
        for (lbl, val) in [("Reason:", reason), ("Location:", location), ("Contact:", contact)] {
            ui.horizontal(|ui| {
                ui.label(lbl);
                ui.add(egui::TextEdit::singleline(val).desired_width((ui.available_width() - 8.0).max(180.0)));
            });
        }
        ui.checkbox(visible, "Show visible signature box on page");
        ui.horizontal(|ui| {
            ui.label("Permitted changes:");
            egui::ComboBox::from_id_salt("weave_certify")
                .selected_text(match *certify {
                    None => "Approval signature",
                    Some(1) => "Certify: No changes",
                    Some(2) => "Certify: Forms & sign",
                    _ => "Certify: Comments & forms",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(certify, None, "Approval signature");
                    ui.selectable_value(certify, Some(1), "Certify: No changes");
                    ui.selectable_value(certify, Some(2), "Certify: Forms & sign");
                    ui.selectable_value(certify, Some(3), "Certify: Comments & forms");
                });
        });
    });
}

fn place_normal_signature(
    app: &mut WeaveApp,
    page: usize,
    rect: Option<[f64; 4]>,
    selected_sig: Option<u64>,
    quick_text: &str,
    lock_into_page: bool,
) -> Result<(), String> {
    let doc_id = app.active_doc_id().ok_or("No active document")?;
    let info = app
        .session
        .get(doc_id)
        .and_then(|d| d.info.pages.get(page).cloned())
        .ok_or("Page unavailable")?;
    let author = app.settings.author_name.clone();
    let (user_pt, box_w, box_h) = match rect {
        Some(r) => ([r[0], (r[1] + r[3]) * 0.5], (r[2] - r[0]).max(80.0), (r[3] - r[1]).clamp(20.0, 56.0)),
        None => ([f64::from(info.width) * 0.5 - 70.0, f64::from(info.height) * 0.5], 140.0, 28.0),
    };

    if let Some(sig) = selected_sig.and_then(|id| app.saved_signature(id).cloned()) {
        apply_saved_signature(app, doc_id, page, &info, user_pt, box_w, box_h, &sig, &author)?;
    } else {
        let name = quick_text.trim();
        if name.is_empty() {
            return Err("Enter signature text or select a saved signature.".into());
        }
        let shape = typed_signature_shape(user_pt, name, box_h, i64::from(info.rotation))
            .ok_or("Signature text contains characters outside script font.")?;
        let mut style = Style::default_for(&shape);
        style.color = [0.08, 0.14, 0.28];
        if !app.apply_edit(doc_id, Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author })) {
            return Err("Could not place signature.".into());
        }
    }

    if lock_into_page {
        let _ = app.apply_edit(doc_id, Edit::FlattenFillSign);
        app.toast("Signature locked into page", false);
    } else {
        if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
            && let Some(doc) = app.session.get(doc_id)
            && let Some(last) = doc.info.annotations.iter().filter(|a| a.page == page).map(|a| a.index).max()
        {
            tab.selected_annot = Some((page, last));
        }
        app.tool = ActiveTool::SelectText;
        app.toast("Signature placed — drag to reposition, or Save to lock in", false);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_saved_signature(
    app: &mut WeaveApp,
    doc_id: weave_engine::DocId,
    page: usize,
    info: &weave_render::PageInfo,
    user_pt: [f64; 2],
    box_w: f64,
    box_h: f64,
    sig: &SavedSignature,
    author: &str,
) -> Result<(), String> {
    match &sig.payload {
        SignaturePayload::Typed { text, color } => {
            let shape = typed_signature_shape(user_pt, text, box_h, i64::from(info.rotation))
                .ok_or("Could not render saved signature text.")?;
            let mut style = Style::default_for(&shape);
            style.color = color.map(f64::from);
            app.apply_edit(doc_id, Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: author.into() }));
        }
        SignaturePayload::Drawn { strokes, color } => {
            let mapped: Vec<Vec<[f64; 2]>> = strokes
                .iter()
                .map(|st| st.iter().map(|pt| [user_pt[0] + f64::from(pt[0]) * box_w, user_pt[1] + f64::from(0.5 - pt[1]) * box_h]).collect())
                .collect();
            let shape = Shape::Signature { strokes: mapped };
            let mut style = Style::default_for(&shape);
            style.color = color.map(f64::from);
            app.apply_edit(doc_id, Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: author.into() }));
        }
        SignaturePayload::Image { png_base64, width, height } => {
            let bytes = base64::engine::general_purpose::STANDARD.decode(png_base64).map_err(|e| e.to_string())?;
            if let Ok(sig_img) = weave_engine::SignatureImage::from_bytes(&bytes)
                && let Some(edit) = sig_img.edit(page, info, user_pt, sig.is_initials, author)
            {
                app.apply_edit(doc_id, edit);
                return Ok(());
            }
            let aspect = (*height as f64 / (*width).max(1) as f64).clamp(0.15, 2.0);
            let w = box_w.max(110.0);
            let h = w * aspect;
            let rect = [user_pt[0], user_pt[1] - h * 0.5, user_pt[0] + w, user_pt[1] + h * 0.5];
            let file = weave_engine::MarkFile {
                name: "signature.png".into(),
                bytes: Arc::new(bytes),
                page: 0,
            };
            let stamp_name = if sig.is_initials { "Initials" } else { "Signature" }.into();
            app.apply_edit(
                doc_id,
                Edit::AddCustomStamp {
                    page,
                    rect,
                    name: stamp_name,
                    file,
                    author: author.into(),
                    line: None,
                },
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn perform_digital_sign(
    app: &mut WeaveApp,
    page: usize,
    rect: Option<[f64; 4]>,
    p12_path: &str,
    password: &str,
    reason: &str,
    location: &str,
    contact: &str,
    certify: Option<u8>,
) -> Result<(), String> {
    let id = app.active_doc_id().ok_or("No active document")?;
    let bytes = std::fs::read(p12_path.trim()).map_err(|e| format!("Could not read certificate: {e}"))?;
    let digital_id = weave_sign::pkcs12::open(&bytes, password).map_err(|e| e.to_string())?;
    let opts = SignOptions {
        field: None,
        page,
        rect,
        new_field_name: None,
        reason: (!reason.trim().is_empty()).then(|| reason.trim().to_string()),
        location: (!location.trim().is_empty()).then(|| location.trim().to_string()),
        contact: (!contact.trim().is_empty()).then(|| contact.trim().to_string()),
        certify,
        ..Default::default()
    };
    let signed = app.session.sign(id, &digital_id, opts).map_err(|e| e.to_string())?;
    let default_name = app
        .session
        .get(id)
        .map(|d| format!("{}-signed.pdf", d.name.trim_end_matches(".pdf")))
        .unwrap_or_else(|| "signed.pdf".into());
    let dest = rfd::FileDialog::new()
        .set_file_name(&default_name)
        .add_filter("PDF Document", &["pdf"])
        .save_file()
        .ok_or_else(|| "Cancelled".to_string())?;
    write_atomic_file(&dest, &signed).map_err(|e| e.to_string())?;
    let path_str = dest.to_string_lossy().into_owned();
    app.session.mark_signed(id, signed, Some(path_str)).map_err(|e| e.to_string())?;
    app.render_cache.invalidate_doc(id);
    app.toast("Document digitally signed and saved", false);
    Ok(())
}
