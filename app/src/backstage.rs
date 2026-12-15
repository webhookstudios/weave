//! Backstage File view and Sedge Start screen.

use std::path::Path;

use egui::{CornerRadius, Margin, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;

use crate::settings::{ViewMode, ZoomMode};
use crate::state::{BackstageSection, ExportKind, ModalState, ToolLaunch, WeaveApp};

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let ctx = ui.ctx().clone();
    egui::Panel::left("weave_backstage_nav")
        .exact_size(214.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar_bg)
                .stroke(Stroke::new(1.0, p.line))
                .inner_margin(Margin::symmetric(12, 16)),
        )
        .show(ui, |ui| show_nav_rail(app, ui));

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::same(28)))
        .show(ui, |ui| {
            let max_w = (ui.available_width() - 12.0).max(240.0);
            egui::ScrollArea::vertical()
                .id_salt("weave_backstage_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(max_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    match app.backstage_section {
                        BackstageSection::Start => show_start(app, ui),
                        BackstageSection::Create => show_create(app, ui),
                        BackstageSection::Export => show_export(app, ui),
                        BackstageSection::Properties => show_properties(app, ui),
                        BackstageSection::Preferences => show_preferences(app, &ctx, ui),
                        BackstageSection::Shortcuts => show_shortcuts(app, ui),
                        BackstageSection::Credits => show_credits(app, ui),
                    }
                });
        });
}

fn show_nav_rail(app: &mut WeaveApp, ui: &mut Ui) {
    let has_doc = app.active_doc().is_some();
    egui::ScrollArea::vertical().id_salt("weave_backstage_nav_scroll").show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            show_ai_rail_btn(app, ui);
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            if has_doc {
                let back_btn = egui::Button::new(RichText::new(format!("{}  Back to document", icons::ARROW_LEFT)).size(13.5).strong())
                    .min_size(Vec2::new(188.0, 32.0))
                    .corner_radius(CornerRadius::same(8));
                if ui.add(back_btn).clicked() {
                    app.backstage_open = false;
                }
                ui.add_space(6.0);
            }
            nav_btn(app, ui, icons::HOUSE, "Start & Open", BackstageSection::Start);
            nav_btn(app, ui, icons::FILE_PLUS, "Create PDF", BackstageSection::Create);
            if has_doc {
                show_doc_rail_actions(app, ui);
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            nav_btn(app, ui, icons::GEAR, "Preferences", BackstageSection::Preferences);
            nav_btn(app, ui, icons::KEYBOARD, "Shortcuts", BackstageSection::Shortcuts);
            nav_btn(app, ui, icons::SCROLL, "About & Credits", BackstageSection::Credits);
        });
    });
}

fn show_ai_rail_btn(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let active = app.assistant_open;
    let fill = if active { p.accent_bg } else { egui::Color32::TRANSPARENT };
    let fg = if active { p.accent_fg } else { p.fg };
    let btn = egui::Button::new(RichText::new(format!("{}  AI Assistant", icons::SPARKLE)).size(13.5).strong().color(fg))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(188.0, 32.0));
    if ui.add(btn).clicked() {
        app.assistant_open = !app.assistant_open;
        app.settings.assistant_open = app.assistant_open;
        app.settings.save(&app.paths.config);
    }
}

fn show_doc_rail_actions(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    if action_btn(ui, &p, icons::FLOPPY_DISK, "Save", true) {
        app.save_active();
    }
    if action_btn(ui, &p, icons::FLOPPY_DISK_BACK, "Save As…", true) {
        app.save_active_as();
    }
    nav_btn(app, ui, icons::EXPORT, "Export", BackstageSection::Export);
    if action_btn(ui, &p, icons::ARROWS_IN, "Optimize Size…", true) {
        app.modal = Some(ModalState::Optimize {
            target_dpi: 150.0,
            drop_metadata: false,
            drop_bookmarks: false,
            drop_attachments: false,
            last_report: None,
        });
    }
    let can_print = app.active_doc().is_some_and(|d| d.allows_printing());
    if action_btn(ui, &p, icons::PRINTER, "Print…", can_print) {
        app.start_print_modal();
    }
    nav_btn(app, ui, icons::INFO, "Properties", BackstageSection::Properties);
}

fn nav_btn(app: &mut WeaveApp, ui: &mut Ui, icon: &str, label: &str, section: BackstageSection) {
    let p = app.palette;
    let selected = app.backstage_section == section;
    let fill = if selected { p.accent_bg } else { egui::Color32::TRANSPARENT };
    let fg = if selected { p.accent_fg } else { p.fg };
    let btn = egui::Button::new(RichText::new(format!("{icon}  {label}")).size(13.5).color(fg))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(188.0, 32.0));
    if ui.add(btn).clicked() {
        app.backstage_section = section;
    }
}

fn action_btn(ui: &mut Ui, p: &sedge_kit::Palette, icon: &str, label: &str, enabled: bool) -> bool {
    let fg = if enabled { p.fg } else { p.muted };
    let btn = egui::Button::new(RichText::new(format!("{icon}  {label}")).size(13.5).color(fg))
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(188.0, 32.0));
    ui.add_enabled(enabled, btn).clicked()
}

fn show_start(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Weave", 32.0).color(p.fg));
    ui.label(RichText::new("Read, edit, convert, OCR, organize, and sign PDFs locally on your computer.").size(14.0).color(p.muted));
    ui.add_space(18.0);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        if start_card(ui, &p, icons::FOLDER_OPEN, "Open PDF", "Browse PDF, image, or text files") {
            app.open_file_dialog();
        }
        if start_card(ui, &p, icons::FILES, "Combine Files", "Merge PDFs and images into one") {
            app.start_combine_modal();
        }
        if start_card(ui, &p, icons::IMAGES, "From Images", "Turn PNG, JPEG, or TIFF into PDF") {
            app.create_from_images_dialog();
        }
        if start_card(ui, &p, icons::FILE_PLUS, "Blank PDF", "Start with a fresh document") {
            app.modal = Some(ModalState::NewBlank {
                preset: 0,
                width_pt: 612.0,
                height_pt: 792.0,
                pages: 1,
            });
        }
    });

    ui.add_space(20.0);
    ui.label(sedge_kit::display("Recommended tools", 19.0).color(p.fg));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for (icon, title, sub, launch) in [
            (icons::SQUARES_FOUR, "Organize pages", "Page grid · Rotate · Delete", ToolLaunch::OrganizePages),
            (icons::CHAT_TEARDROP_TEXT, "Add comments", "Sticky note · Highlight · Underline", ToolLaunch::AddComments),
            (icons::TEXTBOX, "Prepare a form", "Field list · Detect · Clear form", ToolLaunch::PrepareForm),
            (icons::PENCIL_SIMPLE, "Edit a PDF", "Edit text & images · Insert pages", ToolLaunch::EditPdf),
            (icons::LOCK, "Protect a PDF", "Password · Remove hidden info", ToolLaunch::ProtectPdf),
            (icons::SIGNATURE, "Fill & Sign", "Text · Marks · Signature · Initials", ToolLaunch::FillSign),
        ] {
            if start_card(ui, &p, icon, title, sub) {
                app.launch_tool(launch);
            }
        }
    });

    ui.add_space(16.0);
    ui.label(RichText::new("All tools").size(14.0).strong().color(p.muted));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for (icon, label, launch) in crate::tools_ui::all_tools_catalog() {
            if sedge_kit::pill_small(ui, false, &format!("{icon} {label}")).clicked() {
                app.launch_tool(launch);
            }
        }
    });

    ui.add_space(24.0);
    ui.label(sedge_kit::display("Recent files", 19.0).color(p.fg));
    ui.add_space(8.0);
    if app.settings.recent_files.is_empty() {
        sedge_kit::section_card(ui, "", |ui| {
            ui.label(RichText::new("No recent documents yet. Open or drop a PDF anywhere onto the window.").color(p.muted));
        });
        return;
    }

    let mut open_path = None;
    let mut toggle_pin = None;
    let mut remove_path = None;
    for (idx, item) in app.settings.recent_files.iter().enumerate() {
        let row_w = (ui.available_width() - 24.0).max(200.0);
        let frame = egui::Frame::new()
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 8));
        frame.show(ui, |ui| {
            ui.set_width(row_w);
            ui.horizontal(|ui| {
                let pin_icon = icons::PUSH_PIN;
                if ui
                    .add(egui::Button::new(RichText::new(pin_icon).color(if item.pinned { p.accent } else { p.muted })).frame(false))
                    .on_hover_text(if item.pinned { "Unpin" } else { "Pin to top" })
                    .clicked()
                {
                    toggle_pin = Some(idx);
                }
                let text_w = (row_w - 64.0).max(120.0);
                let clicked = ui
                    .allocate_ui_with_layout(
                        Vec2::new(text_w, 34.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_max_width(text_w);
                            let name_r = ui.add(
                                egui::Label::new(RichText::new(&item.name).size(13.5).strong())
                                    .truncate()
                                    .sense(Sense::click()),
                            );
                            let path_r = ui.add(
                                egui::Label::new(RichText::new(&item.path).size(11.5).color(p.muted))
                                    .truncate()
                                    .sense(Sense::click()),
                            );
                            name_r.clicked() || path_r.clicked()
                        },
                    )
                    .inner;
                if clicked {
                    open_path = Some(item.path.clone());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("×").color(p.muted)).frame(false))
                        .on_hover_text("Remove from recent")
                        .clicked()
                    {
                        remove_path = Some(idx);
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
    if let Some(i) = toggle_pin {
        app.settings.recent_files[i].pinned = !app.settings.recent_files[i].pinned;
        app.settings.recent_files.sort_by_key(|r| !r.pinned);
        app.settings.save(&app.paths.config);
    }
    if let Some(i) = remove_path {
        app.settings.recent_files.remove(i);
        app.settings.save(&app.paths.config);
    }
    if let Some(path_str) = open_path {
        app.open_path(Path::new(&path_str));
    }
}

fn start_card(ui: &mut Ui, p: &sedge_kit::Palette, icon: &str, title: &str, subtitle: &str) -> bool {
    let size = Vec2::new(196.0, 102.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() { sedge_kit::mix(p.card_bg, p.accent_bg, 0.14) } else { p.card_bg };
        let stroke = if resp.hovered() { Stroke::new(1.2, p.accent) } else { Stroke::new(1.0, p.line) };
        ui.painter().rect(rect, CornerRadius::same(12), fill, stroke, egui::StrokeKind::Inside);
        let painter = ui.painter().with_clip_rect(rect.shrink(6.0));
        painter.text(
            rect.left_top() + Vec2::new(16.0, 24.0),
            egui::Align2::LEFT_CENTER,
            icon,
            egui::FontId::proportional(24.0),
            p.accent,
        );
        painter.text(
            rect.left_top() + Vec2::new(16.0, 50.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(14.5),
            p.fg,
        );
        let sub_galley = painter.layout(
            subtitle.to_string(),
            egui::FontId::proportional(11.5),
            p.muted,
            (rect.width() - 32.0).max(40.0),
        );
        painter.galley(rect.left_top() + Vec2::new(16.0, 62.0), sub_galley, p.muted);
    }
    resp.clicked()
}

fn show_create(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Create PDF", 24.0).color(p.fg));
    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        if start_card(ui, &p, icons::FILE, "US Letter (8.5 × 11 in)", "1 blank page") {
            app.create_blank_pdf(612.0, 792.0, 1);
        }
        if start_card(ui, &p, icons::FILE, "A4 (210 × 297 mm)", "1 blank page") {
            app.create_blank_pdf(595.28, 841.89, 1);
        }
        if start_card(ui, &p, icons::IMAGES, "From Images", "One page per image") {
            app.create_from_images_dialog();
        }
        if start_card(ui, &p, icons::FILES, "Combine Files", "Merge PDFs, images & text") {
            app.start_combine_modal();
        }
    });
}

fn show_export(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Export Document", 24.0).color(p.fg));
    ui.add_space(12.0);
    let can_copy = app.active_doc().is_some_and(|d| d.allows_copying());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        for (icon, title, sub, kind, need_copy) in [
            (icons::FILE_DOC, "Word (.docx)", "Flowing editable document", ExportKind::Docx, true),
            (icons::PRESENTATION, "PowerPoint (.pptx)", "Slides from pages", ExportKind::Pptx, true),
            (icons::CODE, "HTML (.html)", "Web page export", ExportKind::Html, true),
            (icons::FILE_TEXT, "Rich Text (.rtf)", "RTF document", ExportKind::Rtf, true),
            (icons::FILE_TEXT, "Plain Text (.txt)", "Reading-order text", ExportKind::PlainText, true),
            (icons::IMAGE, "Page Images", "PNG, JPEG, or TIFF", ExportKind::Images, false),
            (icons::EXPORT, "Extract Images", "Original embedded images", ExportKind::ExtractImages, true),
        ] {
            if (!need_copy || can_copy) && start_card(ui, &p, icon, title, sub) {
                app.start_export_modal(kind);
            }
        }
    });
}

fn show_properties(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Document Properties", 24.0).color(p.fg));
    ui.add_space(10.0);
    let Some(doc) = app.active_doc() else {
        ui.label("No document open.");
        return;
    };
    sedge_kit::section_card(ui, "Overview", |ui| {
        egui::Grid::new("weave_bs_props").spacing(Vec2::new(16.0, 6.0)).show(ui, |ui| {
            prop_row(ui, "File name", &doc.name);
            prop_row(ui, "Pages", &doc.info.pages.len().to_string());
            prop_row(ui, "PDF version", &doc.info.pdf_version);
            prop_row(ui, "File size", &format!("{:.1} KB", doc.info.file_size as f64 / 1024.0));
            prop_row(ui, "Title", doc.info.title.as_deref().unwrap_or("—"));
            prop_row(ui, "Author", doc.info.author.as_deref().unwrap_or("—"));
            prop_row(ui, "Tagged (PDF/UA)", if doc.info.tagged { "Yes" } else { "No" });
        });
    });
    ui.add_space(10.0);
    if sedge_kit::suggested_button(ui, "Edit Metadata & Security…").clicked() {
        app.modal = Some(ModalState::Properties);
    }
}

fn prop_row(ui: &mut Ui, label: &str, val: &str) {
    ui.label(RichText::new(label).strong());
    ui.label(val);
    ui.end_row();
}

fn show_preferences(app: &mut WeaveApp, ctx: &egui::Context, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Preferences", 24.0).color(p.fg));
    ui.add_space(10.0);

    sedge_kit::section_card(ui, "Identity & Defaults", |ui| {
        ui.horizontal(|ui| {
            ui.label("Author name:");
            if ui.text_edit_singleline(&mut app.settings.author_name).changed() {
                app.settings.save(&app.paths.config);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Default page layout:");
            egui::ComboBox::from_id_salt("weave_pref_view")
                .selected_text(format!("{:?}", app.settings.default_view))
                .show_ui(ui, |ui| {
                    for (m, lbl) in [
                        (ViewMode::Continuous, "Continuous"),
                        (ViewMode::Single, "Single Page"),
                        (ViewMode::Facing, "Facing"),
                        (ViewMode::Book, "Book"),
                    ] {
                        if ui.selectable_value(&mut app.settings.default_view, m, lbl).changed() {
                            app.settings.save(&app.paths.config);
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Default zoom:");
            let cur = match app.settings.default_zoom {
                ZoomMode::FitWidth => "Fit Width",
                ZoomMode::FitPage => "Fit Page",
                ZoomMode::Custom(_) => "100%",
            };
            egui::ComboBox::from_id_salt("weave_pref_zoom")
                .selected_text(cur)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut app.settings.default_zoom, ZoomMode::FitWidth, "Fit Width").changed()
                        || ui.selectable_value(&mut app.settings.default_zoom, ZoomMode::FitPage, "Fit Page").changed()
                        || ui.selectable_value(&mut app.settings.default_zoom, ZoomMode::Custom(1.0), "100%").changed()
                    {
                        app.settings.save(&app.paths.config);
                    }
                });
        });
    });

    ui.add_space(12.0);
    sedge_kit::section_card(ui, "Appearance & Shared Sedge Theme", |ui| {
        let change = sedge_kit::theme_picker_with_shared(
            ui,
            &mut app.settings.theme,
            &mut app.settings.scheme,
            &mut app.settings.accent,
            &mut app.settings.apply_to_all,
        );
        if change.changed {
            app.apply_theme(ctx);
        }
    });
}

fn show_shortcuts(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("Keyboard Shortcuts", 24.0).color(p.fg));
    ui.add_space(10.0);
    sedge_kit::section_card(ui, "Navigation & Editing", |ui| {
        egui::Grid::new("weave_shortcuts").spacing(Vec2::new(24.0, 6.0)).show(ui, |ui| {
            for (k, d) in [
                ("Ctrl+O", "Open PDF or supported file"),
                ("Ctrl+S / Ctrl+Shift+S", "Save / Save As"),
                ("Ctrl+P", "Print document"),
                ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                ("Ctrl+F", "Search text in document"),
                ("Ctrl+C", "Copy selected text"),
                ("Ctrl++ / Ctrl+- / Ctrl+0", "Zoom in / Zoom out / Reset 100%"),
                ("Ctrl+Wheel", "Smooth zoom around pointer"),
                ("PageUp / PageDown", "Previous / Next page"),
                ("Ctrl+W", "Close active tab"),
                ("Esc", "Return to Select tool or exit inline edit"),
            ] {
                prop_row(ui, k, d);
            }
        });
    });
}

fn show_credits(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(sedge_kit::display("About Weave", 24.0).color(p.fg));
    ui.add_space(8.0);
    sedge_kit::section_card(ui, "Webhook Studios · Sedge Suite", |ui| {
        ui.label(format!("Weave v{}", env!("CARGO_PKG_VERSION")));
        ui.label("Local-first PDF workbench written in Rust for Windows, Mac, and Linux.");
        ui.add_space(6.0);
        ui.label("Dual-licensed under MIT OR Apache-2.0. Built on upstream PdfCraft (ArtCraft Team & contributors) with pure-Rust PDF rendering, editing, OCR, forms, and digital signatures.");
    });
}
