//! Tabbed Sedge ribbon, quick-access tab bar, and contextual format strip.

use egui::{Align, CornerRadius, FontId, Id, Layout, Margin, Popup, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;
use weave_engine::{Edit, FontFamily, MarkKind};

use crate::settings::{SidebarTab, ViewMode};
use crate::state::{
    ActiveTool, BackstageSection, ExportKind, MeasureKind, ModalState, NewFieldKind, RibbonTab, ShapeKind, SplitMode, WeaveApp,
};

const TOP_BAR_H: f32 = 38.0;
const RIBBON_TABS_H: f32 = 30.0;
const RIBBON_BODY_H: f32 = 86.0;
const CONTEXT_BAR_H: f32 = 34.0;

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    show_top_bar(app, &ctx, ui);
    if !app.backstage_open && app.active_doc().is_some() {
        show_ribbon_tabs(app, ui);
        if !app.ribbon_collapsed {
            show_ribbon_body(app, ui);
        }
        if show_contextual_needed(app) {
            show_contextual_strip(app, ui);
        }
    }
}

fn show_top_bar(app: &mut WeaveApp, ctx: &egui::Context, ui: &mut Ui) {
    let p = app.palette;
    let has_doc = app.active_doc().is_some();
    egui::Panel::top("weave_top_bar")
        .exact_size(TOP_BAR_H)
        .frame(
            egui::Frame::new()
                .fill(p.header_bg)
                .inner_margin(Margin::symmetric(8, 4))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                show_file_pill(app, ui);
                ui.add_space(2.0);
                show_quick_access(app, ui, has_doc);
                ui.separator();

                let right_reserved = 186.0;
                let tabs_w = (ui.available_width() - right_reserved).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(tabs_w, TOP_BAR_H - 8.0),
                    Layout::left_to_right(Align::Center),
                    |ui| show_doc_tabs(app, ui),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if sedge_kit::icon_button_sized(ui, icons::QUESTION, "Keyboard shortcuts & help", 17.0, true, None).clicked() {
                        app.backstage_open = true;
                        app.backstage_section = BackstageSection::Shortcuts;
                    }
                    show_theme_button(app, ctx, ui);
                    let ai_tip = if app.assistant_open { "Hide AI Assistant" } else { "Show AI Assistant" };
                    if sedge_kit::icon_button_sized(ui, icons::SPARKLE, ai_tip, 17.0, true, None).clicked() {
                        app.assistant_open = !app.assistant_open;
                        app.settings.assistant_open = app.assistant_open;
                        app.settings.save(&app.paths.config);
                    }
                    let insp_tip = if app.inspector_open { "Hide Properties" } else { "Show Properties" };
                    if sedge_kit::icon_button_sized(ui, icons::SLIDERS_HORIZONTAL, insp_tip, 17.0, has_doc, Some("Open a PDF first")).clicked() {
                        app.inspector_open = !app.inspector_open;
                    }
                    let col_icon = if app.ribbon_collapsed { icons::CARET_DOWN } else { icons::CARET_UP };
                    let col_tip = if app.ribbon_collapsed { "Expand ribbon" } else { "Collapse ribbon" };
                    if sedge_kit::icon_button_sized(ui, col_icon, col_tip, 16.0, !app.backstage_open && has_doc, Some("Open a PDF and close File view first")).clicked() {
                        app.ribbon_collapsed = !app.ribbon_collapsed;
                        app.settings.ribbon_collapsed = app.ribbon_collapsed;
                        app.settings.save(&app.paths.config);
                    }
                });
            });
        });
}

fn show_file_pill(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let active = app.backstage_open;
    let bg = if active { sedge_kit::mix(p.accent_bg, p.fg, 0.14) } else { p.accent_bg };
    let btn = egui::Button::new(RichText::new("File").size(13.0).strong().color(p.accent_fg))
        .fill(bg)
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(50.0, 26.0));
    if ui.add(btn).on_hover_text("Open, create, save, export, and preferences").clicked() {
        if app.active_doc().is_some() {
            app.backstage_open = !app.backstage_open;
        } else {
            app.backstage_open = true;
            app.backstage_section = BackstageSection::Start;
        }
    }
}

fn show_quick_access(app: &mut WeaveApp, ui: &mut Ui, has_doc: bool) {
    if sedge_kit::icon_button_sized(ui, icons::FOLDER_OPEN, "Open PDF (Ctrl+O)", 17.0, true, None).clicked() {
        app.open_file_dialog();
    }
    let dirty = app.active_doc().is_some_and(|d| d.dirty);
    if sedge_kit::icon_button_sized(ui, icons::FLOPPY_DISK, "Save (Ctrl+S)", 17.0, has_doc, Some("Open a PDF first")).clicked() {
        app.save_active();
    }
    let can_undo = app.active_doc().and_then(|d| d.can_undo()).is_some();
    let undo_tip = app
        .active_doc()
        .and_then(|d| d.can_undo())
        .map(|l| format!("Undo {l} (Ctrl+Z)"))
        .unwrap_or_else(|| "Undo (Ctrl+Z)".to_string());
    if sedge_kit::icon_button_sized(ui, icons::ARROW_COUNTER_CLOCKWISE, &undo_tip, 17.0, can_undo, Some("Nothing to undo")).clicked() {
        app.undo();
    }
    let can_redo = app.active_doc().and_then(|d| d.can_redo()).is_some();
    let redo_tip = app
        .active_doc()
        .and_then(|d| d.can_redo())
        .map(|l| format!("Redo {l} (Ctrl+Y)"))
        .unwrap_or_else(|| "Redo (Ctrl+Y)".to_string());
    if sedge_kit::icon_button_sized(ui, icons::ARROW_CLOCKWISE, &redo_tip, 17.0, can_redo, Some("Nothing to redo")).clicked() {
        app.redo();
    }
    let can_print = app.active_doc().is_some_and(|d| d.allows_printing());
    if sedge_kit::icon_button_sized(ui, icons::PRINTER, "Print (Ctrl+P)", 17.0, can_print, Some("Open a printable PDF first")).clicked() {
        app.start_print_modal();
    }
    if sedge_kit::icon_button_sized(ui, icons::FILES, "Combine files into one PDF", 17.0, true, None).clicked() {
        app.start_combine_modal();
    }
    let _ = dirty;
}

fn show_doc_tabs(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let mut switch_to = None;
    let mut close_idx = None;
    egui::ScrollArea::horizontal()
        .id_salt("weave_doc_tabs_scroll")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (i, tab) in app.tabs.iter().enumerate() {
                    let Some(doc) = app.session.get(tab.doc_id) else { continue };
                    let active = !app.backstage_open && app.active_tab == Some(i);
                    let title = if doc.dirty { format!("● {}", doc.name) } else { doc.name.clone() };
                    let short: String = title.chars().take(24).collect();
                    let bg = if active { p.view_bg } else { sedge_kit::mix(p.header_bg, p.fg, 0.04) };
                    let stroke = if active { Stroke::new(1.0, p.accent) } else { Stroke::new(1.0, p.line) };
                    let frame = egui::Frame::new()
                        .fill(bg)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 3));
                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let lbl = ui
                                .add(egui::Label::new(RichText::new(short).size(12.5).color(if active { p.fg } else { p.muted })).sense(Sense::click()))
                                .on_hover_text(&doc.name);
                            if lbl.clicked() {
                                switch_to = Some(i);
                            }
                            if lbl.middle_clicked() {
                                close_idx = Some(i);
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("×").size(12.5).color(p.muted)).frame(false))
                                .on_hover_text("Close tab (Ctrl+W)")
                                .clicked()
                            {
                                close_idx = Some(i);
                            }
                        });
                    });
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("+").size(14.0).strong().color(p.muted))
                            .frame(false)
                            .min_size(Vec2::new(22.0, 22.0)),
                    )
                    .on_hover_text("Open or create a PDF")
                    .clicked()
                {
                    app.backstage_open = true;
                    app.backstage_section = BackstageSection::Start;
                }
            });
        });

    if let Some(i) = switch_to {
        app.active_tab = Some(i);
        app.backstage_open = false;
    }
    if let Some(i) = close_idx {
        app.request_close_tab(i);
    }
}

fn show_theme_button(app: &mut WeaveApp, ctx: &egui::Context, ui: &mut Ui) {
    let resp = sedge_kit::icon_button_sized(ui, icons::PALETTE, "Appearance & Sedge themes", 17.0, true, None);
    let popup_id = Id::unique("weave_theme_popup");
    if resp.clicked() {
        Popup::toggle_id(ctx, popup_id);
    }
    Popup::from_toggle_button_response(&resp).id(popup_id).show(|ui| {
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

fn show_ribbon_tabs(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    egui::Panel::top("weave_ribbon_tabs")
        .exact_size(RIBBON_TABS_H)
        .frame(
            egui::Frame::new()
                .fill(p.header_bg)
                .inner_margin(Margin::symmetric(10, 0))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("weave_ribbon_tabs_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for tab in RibbonTab::ALL {
                            let selected = app.ribbon_tab == tab && !app.ribbon_collapsed;
                            let fill = if selected { p.view_bg } else { egui::Color32::TRANSPARENT };
                            let fg = if selected { p.accent } else { p.fg };
                            let btn = egui::Button::new(RichText::new(tab.label()).size(12.5).strong().color(fg))
                                .fill(fill)
                                .stroke(if selected { Stroke::new(1.0, p.line) } else { Stroke::NONE })
                                .corner_radius(CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 })
                                .min_size(Vec2::new(66.0, 24.0));
                            if ui.add(btn).clicked() {
                                if app.ribbon_tab == tab && !app.ribbon_collapsed {
                                    // Keep open on click unless collapsed
                                } else {
                                    app.ribbon_tab = tab;
                                    app.ribbon_collapsed = false;
                                    app.settings.ribbon_collapsed = false;
                                }
                            }
                        }
                    });
                });
        });
}

fn show_ribbon_body(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    egui::Panel::top("weave_ribbon_body")
        .exact_size(RIBBON_BODY_H)
        .frame(
            egui::Frame::new()
                .fill(p.view_bg)
                .inner_margin(Margin::symmetric(10, 4))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("weave_ribbon_body_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        match app.ribbon_tab {
                            RibbonTab::Home => show_tab_home(app, ui),
                            RibbonTab::Convert => show_tab_convert(app, ui),
                            RibbonTab::Edit => show_tab_edit(app, ui),
                            RibbonTab::Review => show_tab_review(app, ui),
                            RibbonTab::Forms => show_tab_forms(app, ui),
                            RibbonTab::Protect => show_tab_protect(app, ui),
                            RibbonTab::Accessibility => show_tab_accessibility(app, ui),
                            RibbonTab::PageLayout => show_tab_layout(app, ui),
                        }
                    });
                });
        });
}

fn cluster(app: &mut WeaveApp, ui: &mut Ui, title: &str, body: impl FnOnce(&mut WeaveApp, &mut Ui)) {
    let p = app.palette;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let resp = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.set_min_height(52.0);
                body(app, ui);
            })
            .response;
        let text_pos = egui::pos2(resp.rect.center().x, resp.rect.bottom() + 7.0);
        ui.painter().text(text_pos, egui::Align2::CENTER_CENTER, title, FontId::proportional(10.5), p.muted);
        ui.add_space(11.0);
    });
    let (div_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 64.0), Sense::hover());
    ui.painter().vline(div_rect.center().x, div_rect.y_range().shrink(4.0), Stroke::new(1.0, p.line));
}

fn large_btn(ui: &mut Ui, p: &sedge_kit::Palette, icon: &str, label: &str, active: bool, enabled: bool, tip: &str) -> bool {
    let size = Vec2::new(56.0, 52.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let fill = if active {
            sedge_kit::mix(p.accent_bg, p.view_bg, 0.72)
        } else if enabled && resp.hovered() {
            p.hover
        } else {
            egui::Color32::TRANSPARENT
        };
        let stroke = if active { Stroke::new(1.0, p.accent) } else { Stroke::NONE };
        ui.painter().rect(rect, CornerRadius::same(7), fill, stroke, egui::StrokeKind::Inside);
        let fg = if !enabled {
            sedge_kit::mix(p.fg, p.view_bg, 0.62)
        } else if active {
            p.accent
        } else {
            p.fg
        };
        ui.painter().text(
            rect.center() - Vec2::new(0.0, 9.0),
            egui::Align2::CENTER_CENTER,
            icon,
            FontId::proportional(20.0),
            fg,
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 14.0),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            fg,
        );
    }
    let hover = if enabled { tip.to_string() } else { format!("{tip} — open an editable PDF first") };
    resp.on_hover_text(hover).clicked() && enabled
}

fn small_btn(ui: &mut Ui, p: &sedge_kit::Palette, icon: &str, label: &str, active: bool, enabled: bool, tip: &str) -> bool {
    let w = (label.len() as f32 * 6.8 + 28.0).max(76.0);
    let size = Vec2::new(w, 22.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let fill = if active {
            sedge_kit::mix(p.accent_bg, p.view_bg, 0.72)
        } else if enabled && resp.hovered() {
            p.hover
        } else {
            egui::Color32::TRANSPARENT
        };
        let stroke = if active { Stroke::new(1.0, p.accent) } else { Stroke::NONE };
        ui.painter().rect(rect, CornerRadius::same(5), fill, stroke, egui::StrokeKind::Inside);
        let fg = if !enabled {
            sedge_kit::mix(p.fg, p.view_bg, 0.62)
        } else if active {
            p.accent
        } else {
            p.fg
        };
        ui.painter().text(
            egui::pos2(rect.left() + 12.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            icon,
            FontId::proportional(13.5),
            fg,
        );
        ui.painter().text(
            egui::pos2(rect.left() + 23.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.5),
            fg,
        );
    }
    let hover = if enabled { tip.to_string() } else { format!("{tip} — unavailable for this document") };
    resp.on_hover_text(hover).clicked() && enabled
}

fn tool_btn(app: &mut WeaveApp, ui: &mut Ui, icon: &str, label: &str, tool: ActiveTool, enabled: bool, tip: &str) {
    let p = app.palette;
    let active = app.tool == tool;
    if large_btn(ui, &p, icon, label, active, enabled, tip) {
        app.tool = tool;
    }
}

fn small_tool_btn(app: &mut WeaveApp, ui: &mut Ui, icon: &str, label: &str, tool: ActiveTool, enabled: bool, tip: &str) {
    let p = app.palette;
    let active = app.tool == tool;
    if small_btn(ui, &p, icon, label, active, enabled, tip) {
        app.tool = tool;
    }
}

fn doc_caps(app: &WeaveApp) -> (bool, bool, bool, bool) {
    let has = app.active_doc().is_some();
    let modify = app.active_doc().is_some_and(|d| d.allows_modification());
    let annot = app.active_doc().is_some_and(|d| d.allows_annotation());
    let assemble = app.active_doc().is_some_and(|d| d.allows_assembly());
    (has, modify, annot, assemble)
}

fn show_tab_home(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, annot, assemble) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Tools", |app, ui| {
        tool_btn(app, ui, icons::CURSOR_TEXT, "Select", ActiveTool::SelectText, has, "Select text on pages");
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::HAND, "Hand", ActiveTool::Hand, has, "Pan around pages");
            small_tool_btn(app, ui, icons::PENCIL_SIMPLE, "Edit", ActiveTool::EditContent, modify, "Edit existing text and images");
        });
    });
    cluster(app, ui, "Create & Convert", |app, ui| {
        if large_btn(ui, &p, icons::FILES, "Merge PDFs", false, true, "Merge PDFs, images, and text into one PDF") {
            app.start_combine_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::FILE_DOC, "To Word", false, has, "Export PDF to .docx") {
                app.start_export_modal(ExportKind::Docx);
            }
            if small_btn(ui, &p, icons::IMAGE, "To Images", false, has, "Export pages as PNG, JPEG, or TIFF") {
                app.start_export_modal(ExportKind::Images);
            }
        });
        if large_btn(ui, &p, icons::SCAN, "OCR", false, modify, "Recognize text in scanned pages") {
            app.start_ocr_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::ARROWS_IN, "Compress", false, has, "Reduce PDF file size") {
                app.modal = Some(ModalState::Optimize {
                    target_dpi: 150.0,
                    drop_metadata: false,
                    drop_bookmarks: false,
                    drop_attachments: false,
                    last_report: None,
                });
            }
            if small_btn(ui, &p, icons::LIST_CHECKS, "All Tools", app.sidebar_open && app.sidebar_tab == SidebarTab::Tools, has, "Open All Tools drawer") {
                app.open_sidebar(SidebarTab::Tools);
            }
        });
    });
    cluster(app, ui, "Review & Edit", |app, ui| {
        tool_btn(app, ui, icons::HIGHLIGHTER, "Highlight", ActiveTool::Highlight, annot, "Highlight selected text");
        tool_btn(app, ui, icons::NOTE, "Note", ActiveTool::StickyNote, annot, "Add a sticky note comment");
        tool_btn(app, ui, icons::TEXT_T, "Type Text", ActiveTool::TypeText, annot, "Type text directly onto a page");
    });
    cluster(app, ui, "Sign & Protect", |app, ui| {
        let fs_on = app.sidebar_open && app.sidebar_tab == SidebarTab::FillSign;
        if large_btn(ui, &p, icons::SIGNATURE, "Fill & Sign", fs_on, annot, "Open Fill & Sign (text, checkmarks, date, signature, initials)") {
            app.open_sidebar(SidebarTab::FillSign);
        }
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::EYE_SLASH, "Mark Redact", ActiveTool::RedactMark, modify, "Mark areas to permanently redact");
            if small_btn(ui, &p, icons::SHIELD_CHECK, "Apply Redact", false, modify, "Permanently remove redacted content") {
                app.apply_redactions_now();
            }
        });
    });
    cluster(app, ui, "Pages", |app, ui| {
        if large_btn(ui, &p, icons::ARROW_CLOCKWISE, "Rotate", false, assemble, "Rotate current page 90° clockwise")
            && let Some((id, page)) = app.active_tab.and_then(|i| app.tabs.get(i)).map(|t| (t.doc_id, t.current_page))
        {
            app.apply_edit(id, Edit::RotatePages { pages: vec![page], degrees: 90 });
        }
        let grid_on = app.active_tab.and_then(|i| app.tabs.get(i)).is_some_and(|t| t.view_mode == ViewMode::OrganizerGrid);
        if large_btn(ui, &p, icons::SQUARES_FOUR, "Page Grid", grid_on, has, "Open visual page organizer grid")
            && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
        {
            tab.view_mode = if grid_on { app.settings.default_view } else { ViewMode::OrganizerGrid };
        }
    });
    cluster(app, ui, "Assistant", |app, ui| {
        if large_btn(ui, &p, icons::SPARKLE, "AI Tools", app.assistant_open, true, "Open Sedge AI Assistant for PDFs") {
            app.assistant_open = !app.assistant_open;
            app.settings.assistant_open = app.assistant_open;
            app.settings.save(&app.paths.config);
        }
    });
}

fn show_tab_convert(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, _, _) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Create PDF", |app, ui| {
        if large_btn(ui, &p, icons::FILE_PLUS, "Blank PDF", false, true, "Create a new blank PDF") {
            app.modal = Some(ModalState::NewBlank {
                preset: 0,
                width_pt: 612.0,
                height_pt: 792.0,
                pages: 1,
            });
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::IMAGES, "From Images", false, true, "Create a PDF from image files") {
                app.create_from_images_dialog();
            }
            if small_btn(ui, &p, icons::FILES, "Combine Files", false, true, "Merge multiple files into one PDF") {
                app.start_combine_modal();
            }
        });
    });
    cluster(app, ui, "Convert To", |app, ui| {
        let can_copy = app.active_doc().is_some_and(|d| d.allows_copying());
        if large_btn(ui, &p, icons::FILE_DOC, "To Word", false, has && can_copy, "Export PDF to .docx") {
            app.start_export_modal(ExportKind::Docx);
        }
        if large_btn(ui, &p, icons::PRESENTATION, "To Slides", false, has && can_copy, "Export PDF to .pptx") {
            app.start_export_modal(ExportKind::Pptx);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::FILE_TEXT, "To Plain Text", false, has && can_copy, "Export extracted text to .txt") {
                app.start_export_modal(ExportKind::PlainText);
            }
            if small_btn(ui, &p, icons::CODE, "To HTML / RTF", false, has && can_copy, "Export PDF to HTML or RTF") {
                app.start_export_modal(ExportKind::Html);
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::IMAGE, "Page Images", false, has, "Render pages to PNG, JPEG, or TIFF") {
                app.start_export_modal(ExportKind::Images);
            }
            if small_btn(ui, &p, icons::EXPORT, "Extract Images", false, has && can_copy, "Extract embedded images from PDF") {
                app.start_export_modal(ExportKind::ExtractImages);
            }
        });
    });
    cluster(app, ui, "Optical Text (OCR)", |app, ui| {
        if large_btn(ui, &p, icons::SCAN, "Recognize", false, modify, "Run OCR on scanned pages") {
            app.start_ocr_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::SPARKLE, "Enhance Scan", false, modify, "Deskew and clean scanned page images") {
                run_quick_scan_enhance(app);
            }
            if small_btn(ui, &p, icons::DOWNLOAD_SIMPLE, "OCR Models", false, true, "Check or install local OCR models") {
                app.start_ocr_modal();
            }
        });
    });
}

fn show_tab_edit(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, annot, assemble) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Content", |app, ui| {
        tool_btn(app, ui, icons::PENCIL_SIMPLE, "Edit Text", ActiveTool::EditContent, modify, "Edit existing paragraphs and images");
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::TEXTBOX, "Add Text Box", ActiveTool::AddTextBox, modify, "Place editable page text");
            if small_btn(ui, &p, icons::IMAGE_SQUARE, "Add Image", false, modify, "Place an image on the current page") {
                add_image_to_current_page(app);
            }
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::LINK, "Add Link", ActiveTool::AddLink, modify, "Draw a clickable hyperlink rectangle");
            small_tool_btn(app, ui, icons::ERASER, "Whiteout", ActiveTool::Whiteout, modify, "Cover content with opaque white box");
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::MAGIC_WAND, "Auto-Link URLs", false, modify, "Create links for URLs in text") {
                auto_link_urls(app);
            }
            if small_btn(ui, &p, icons::PALETTE, "Grayscale", false, modify, "Convert document colors to grayscale")
                && let Some(id) = app.active_doc_id()
            {
                let pages: Vec<usize> = app.session.get(id).map(|d| (0..d.info.pages.len()).collect()).unwrap_or_default();
                let settings = weave_engine::ConvertColours {
                    target: weave_engine::ColourTarget::Gray,
                    preserve_black: true,
                    images: true,
                    annotations: true,
                };
                app.apply_edit(id, Edit::ConvertColours { pages, settings });
            }
        });
    });
    cluster(app, ui, "Pages", |app, ui| {
        let grid_on = app.active_tab.and_then(|i| app.tabs.get(i)).is_some_and(|t| t.view_mode == ViewMode::OrganizerGrid);
        if large_btn(ui, &p, icons::SQUARES_FOUR, "Page Grid", grid_on, has, "Add, remove, rotate, and reorder pages")
            && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
        {
            tab.view_mode = if grid_on { app.settings.default_view } else { ViewMode::OrganizerGrid };
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::FILE_PLUS, "Add Blank", false, assemble, "Insert a blank page after current page")
                && let Some((id, page, w, h)) = app.active_tab.and_then(|i| app.tabs.get(i)).and_then(|t| {
                    app.session.get(t.doc_id).map(|d| {
                        let pg = d.info.pages.get(t.current_page);
                        (t.doc_id, t.current_page + 1, pg.map_or(612.0, |p| f64::from(p.width)), pg.map_or(792.0, |p| f64::from(p.height)))
                    })
                })
            {
                app.apply_edit(id, Edit::InsertBlankPage { at: page, width: w, height: h });
            }
            if small_btn(ui, &p, icons::FILE_ARROW_UP, "Insert PDF", false, assemble, "Insert pages from another file") {
                insert_pages_from_file(app);
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::ARROWS_CLOCKWISE, "Replace", false, assemble, "Replace current page with another file") {
                replace_pages_from_file(app);
            }
            if small_btn(ui, &p, icons::SCISSORS, "Split PDF", false, has && app.active_doc().is_some_and(|d| d.allows_page_extraction()), "Split document into files") {
                app.modal = Some(ModalState::Split {
                    mode: SplitMode::EveryN,
                    every_n: 1,
                    parts_n: 2,
                    custom_ranges: "1-2".into(),
                });
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::COPY, "Duplicate", false, assemble, "Duplicate current page")
                && let Some((id, page)) = app.active_tab.and_then(|i| app.tabs.get(i)).map(|t| (t.doc_id, t.current_page))
            {
                app.apply_edit(id, Edit::DuplicatePages { pages: vec![page], at: Some(page + 1) });
            }
            if small_btn(ui, &p, icons::TRASH, "Delete Page", false, assemble && app.active_doc().is_some_and(|d| d.info.pages.len() > 1), "Delete current page")
                && let Some((id, page)) = app.active_tab.and_then(|i| app.tabs.get(i)).map(|t| (t.doc_id, t.current_page))
            {
                app.apply_edit(id, Edit::DeletePages { pages: vec![page] });
            }
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CROP, "Crop Box", ActiveTool::CropBox, assemble, "Drag to crop page margins");
            if small_btn(ui, &p, icons::EXPORT, "Extract Page", false, app.active_doc().is_some_and(|d| d.allows_page_extraction()), "Extract current page to new tab") {
                extract_current_page(app);
            }
        });
    });
    cluster(app, ui, "Page Marks & Size", |app, ui| {
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::STAMP, "Watermark", false, modify, "Add text watermark") {
                app.modal = Some(ModalState::Watermark {
                    text: "CONFIDENTIAL".into(),
                    opacity: 0.35,
                    rotation: 45.0,
                    font_size: 48.0,
                    color: [0.5, 0.5, 0.5],
                    behind: true,
                    range: String::new(),
                });
            }
            if small_btn(ui, &p, icons::TEXT_ALIGN_CENTER, "Header/Footer", false, modify, "Add headers, footers, or page numbers") {
                app.modal = Some(ModalState::HeaderFooter {
                    text: ["".into(), "".into(), "".into(), "".into(), "Page <<1>> of <<n>>".into(), "".into()],
                    font_size: 9.0,
                    color: [0.2, 0.2, 0.2],
                    shrink: false,
                    start_number: 1,
                    range: String::new(),
                });
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::PAINT_BUCKET, "Background", false, modify, "Set page background color") {
                app.modal = Some(ModalState::Background {
                    color: [0.98, 0.96, 0.88],
                    opacity: 1.0,
                    range: String::new(),
                });
            }
            if small_btn(ui, &p, icons::ARROWS_IN, "Optimize Size", false, has, "Reduce PDF file size") {
                app.modal = Some(ModalState::Optimize {
                    target_dpi: 150.0,
                    drop_metadata: false,
                    drop_bookmarks: false,
                    drop_attachments: false,
                    last_report: None,
                });
            }
        });
        let _ = annot;
    });
}

fn show_tab_review(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, annot, _) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Text Markup", |app, ui| {
        tool_btn(app, ui, icons::HIGHLIGHTER, "Highlight", ActiveTool::Highlight, annot, "Highlight text");
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::TEXT_UNDERLINE, "Underline", ActiveTool::Underline, annot, "Underline text");
            small_tool_btn(app, ui, icons::TEXT_STRIKETHROUGH, "Strikeout", ActiveTool::Strikeout, annot, "Strikethrough text");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::WAVE_SINE, "Squiggly", ActiveTool::Squiggly, annot, "Squiggly underline");
            small_tool_btn(app, ui, icons::TEXT_T, "Typewriter", ActiveTool::TypeText, annot, "Type note onto page");
        });
    });
    cluster(app, ui, "Comments & Drawing", |app, ui| {
        tool_btn(app, ui, icons::NOTE, "Note", ActiveTool::StickyNote, annot, "Add sticky note");
        tool_btn(app, ui, icons::PEN_NIB, "Draw", ActiveTool::Ink, annot, "Freehand pen drawing");
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CHAT_TEXT, "Callout", ActiveTool::Callout, annot, "Add callout comment");
            small_tool_btn(app, ui, icons::ERASER, "Eraser", ActiveTool::Eraser, annot, "Erase ink strokes");
        });
    });
    cluster(app, ui, "Shapes", |app, ui| {
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::SQUARE, "Rectangle", ActiveTool::Shape(ShapeKind::Rectangle), annot, "Draw rectangle");
            small_tool_btn(app, ui, icons::CIRCLE, "Oval", ActiveTool::Shape(ShapeKind::Oval), annot, "Draw oval");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::ARROW_UP_RIGHT, "Arrow", ActiveTool::Shape(ShapeKind::Arrow), annot, "Draw arrow");
            small_tool_btn(app, ui, icons::MINUS, "Line", ActiveTool::Shape(ShapeKind::Line), annot, "Draw straight line");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CLOUD, "Cloud", ActiveTool::Shape(ShapeKind::Cloud), annot, "Draw revision cloud");
        });
    });
    cluster(app, ui, "Stamps & Measure", |app, ui| {
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::STAMP, "Stamps…", matches!(app.tool, ActiveTool::Stamp(_)), annot, "Choose from 22 stamps or add a custom stamp") {
                app.modal = Some(ModalState::StampPalette);
            }
            small_tool_btn(app, ui, icons::RULER, "Distance", ActiveTool::Measure(MeasureKind::Distance), annot, "Measure distance");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::POLYGON, "Perimeter", ActiveTool::Measure(MeasureKind::Perimeter), annot, "Measure perimeter");
            small_tool_btn(app, ui, icons::BOUNDING_BOX, "Area", ActiveTool::Measure(MeasureKind::Area), annot, "Measure area");
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::SLIDERS_HORIZONTAL, "Scale / CSV", false, has, "Set drawing scale & export measurements CSV") {
                app.start_measure_scale_modal();
            }
        });
    });
    cluster(app, ui, "Review Tools", |app, ui| {
        if large_btn(ui, &p, icons::GIT_DIFF, "Compare", false, has, "Compare text with another PDF") {
            app.modal = Some(ModalState::Compare {
                other_path: String::new(),
                result: None,
                error: None,
            });
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::CHECK_SQUARE, "Flatten", false, modify, "Flatten comments into page content")
                && let Some(id) = app.active_doc_id()
            {
                app.apply_edit(id, Edit::Flatten { comments: true, fields: false });
            }
            if small_btn(ui, &p, icons::EXPORT, "Export XFDF", false, has, "Export comments as XFDF") {
                export_comments_xfdf(app);
            }
        });
    });
}

fn show_tab_forms(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, _, _) = doc_caps(app);
    let can_fill = app.active_doc().is_some_and(|d| d.allows_form_filling());
    let p = app.palette;
    cluster(app, ui, "Prepare & Fill", |app, ui| {
        tool_btn(app, ui, icons::CURSOR, "Fill / Select", ActiveTool::SelectText, can_fill || has, "Click fields to fill them");
        if large_btn(ui, &p, icons::SCAN, "Detect", false, modify, "Automatically detect interactive form fields") {
            app.detect_form_fields_now();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::LIST, "Field List", app.sidebar_open && app.sidebar_tab == SidebarTab::Forms, has, "Open Prepare a Form field list") {
                app.open_sidebar(SidebarTab::Forms);
            }
            let hl = app.active_tab.and_then(|i| app.tabs.get(i)).is_some_and(|t| t.highlight_fields);
            if small_btn(ui, &p, icons::HIGHLIGHTER, "Highlight", hl, has, "Highlight interactive form fields")
                && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
            {
                tab.highlight_fields = !tab.highlight_fields;
            }
        });
    });
    cluster(app, ui, "Create Form Fields", |app, ui| {
        tool_btn(app, ui, icons::TEXTBOX, "Text Field", ActiveTool::CreateField(NewFieldKind::Text), modify, "Drag to place a text field");
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CHECK_SQUARE, "Checkbox", ActiveTool::CreateField(NewFieldKind::CheckBox), modify, "Drag to place a checkbox");
            small_tool_btn(app, ui, icons::RADIO_BUTTON, "Radio", ActiveTool::CreateField(NewFieldKind::Radio), modify, "Drag to place a radio button");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CARET_CIRCLE_DOWN, "Dropdown", ActiveTool::CreateField(NewFieldKind::Combo), modify, "Drag to place a dropdown");
            small_tool_btn(app, ui, icons::LIST, "List Box", ActiveTool::CreateField(NewFieldKind::List), modify, "Drag to place a list box");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::CLOCK, "Date Field", ActiveTool::CreateField(NewFieldKind::Date), modify, "Drag to place a formatted date field");
            small_tool_btn(app, ui, icons::IMAGE, "Image Field", ActiveTool::CreateField(NewFieldKind::Image), modify, "Drag to place an image button field");
        });
        ui.vertical(|ui| {
            small_tool_btn(app, ui, icons::RECTANGLE, "Button", ActiveTool::CreateField(NewFieldKind::Button), modify, "Drag to place a push button");
            small_tool_btn(app, ui, icons::SIGNATURE, "Signature", ActiveTool::CreateField(NewFieldKind::Signature), modify, "Drag to place a signature field");
        });
    });
    cluster(app, ui, "Form Data", |app, ui| {
        if large_btn(ui, &p, icons::ERASER, "Clear Form", false, can_fill, "Reset all form fields to defaults")
            && let Some(id) = app.active_doc_id()
        {
            app.apply_edit(id, Edit::ResetForm { names: None });
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::CHECK_SQUARE, "Flatten Form", false, modify, "Bake form fields into page content")
                && let Some(id) = app.active_doc_id()
            {
                app.apply_edit(id, Edit::Flatten { comments: false, fields: true });
            }
            if small_btn(ui, &p, icons::EXPORT, "Export Data", false, has, "Export form data (XFDF/CSV/XML)") {
                export_form_data(app);
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::FILE_ARROW_UP, "Import Data", false, modify, "Import form data (XFDF/FDF/XML/CSV)") {
                app.import_form_data_dialog();
            }
        });
    });
}

fn show_tab_protect(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, annot, _) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Fill & Sign", |app, ui| {
        let fs_on = app.sidebar_open && app.sidebar_tab == SidebarTab::FillSign;
        if large_btn(ui, &p, icons::SIGNATURE, "Fill & Sign", fs_on, annot, "Add text, marks, dates, signatures, and initials") {
            app.open_sidebar(SidebarTab::FillSign);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::PEN_NIB, "Manage Signs", false, true, "Draw, type, or upload signatures") {
                app.open_quicksign_manager(false);
            }
            if small_btn(ui, &p, icons::LOCK, "Lock Marks", false, modify, "Bake Fill & Sign marks onto page")
                && let Some(id) = app.active_doc_id()
            {
                app.apply_edit(id, Edit::FlattenFillSign);
            }
        });
    });
    cluster(app, ui, "Secure Digital Signing", |app, ui| {
        tool_btn(app, ui, icons::SHIELD_CHECK, "Secure Sign", ActiveTool::DigitalSignArea, modify, "Drag box for Secure Digital Signing (PKCS #12) or normal signature");
        if large_btn(ui, &p, icons::SEAL_CHECK, "Validate", false, has, "Inspect and validate signatures") {
            app.open_sidebar(SidebarTab::Signatures);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::SHIELD_CHECK, "Certify Invis.", false, modify, "Add an invisible certifying PKCS#12 signature") {
                app.modal = Some(ModalState::DigitalSign {
                    mode: crate::state::SignMode::Certificate,
                    page: 0,
                    rect: None,
                    selected_sig: app.settings.saved_signatures.first().map(|s| s.id),
                    quick_text: app.settings.author_name.clone(),
                    lock_into_page: false,
                    p12_path: String::new(),
                    password: String::new(),
                    reason: "Certification".into(),
                    location: String::new(),
                    contact: String::new(),
                    certify: Some(2),
                    visible: false,
                    error: None,
                });
            }
        });
    });
    cluster(app, ui, "Security & Encryption", |app, ui| {
        let can_sec = app.active_doc().is_some_and(|d| d.allows_security_change());
        let can_unlock = app.active_doc().is_some_and(|d| d.can_unlock());
        if large_btn(ui, &p, icons::LOCK, "Protect", false, can_sec, "Set open password and permissions (AES-256)") {
            app.start_security_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::LOCK_OPEN, "Remove Sec", false, can_sec && app.active_doc().is_some_and(|d| d.permissions().is_some()), "Remove password protection")
                && let Some(id) = app.active_doc_id()
            {
                app.apply_edit(id, Edit::RemoveProtection);
            }
            if small_btn(ui, &p, icons::KEY, "Unlock Owner", false, can_unlock, "Enter permissions password") {
                app.modal = Some(ModalState::UnlockOwner {
                    password: String::new(),
                    error: None,
                });
            }
        });
    });
    cluster(app, ui, "Redaction & Sanitize", |app, ui| {
        tool_btn(app, ui, icons::EYE_SLASH, "Mark Redact", ActiveTool::RedactMark, modify, "Mark areas to permanently redact");
        if large_btn(ui, &p, icons::SHIELD_WARNING, "Apply", false, modify, "Permanently remove marked redactions") {
            app.apply_redactions_now();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::MAGNIFYING_GLASS, "Find & Redact", false, modify, "Find matching text across pages and mark for redaction") {
                app.modal = Some(ModalState::FindRedact {
                    query: String::new(),
                    case_sensitive: false,
                    whole_word: false,
                    match_count: None,
                    status: None,
                });
            }
            if small_btn(ui, &p, icons::DETECTIVE, "Audit Fake", false, has, "Scan for faux redactions hiding text") {
                app.run_faux_redaction_audit();
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::EYE_SLASH, "Remove Hidden", false, modify, "Selectively strip metadata, attachments, comments, hidden text, scripts") {
                app.start_remove_hidden_modal();
            }
            if small_btn(ui, &p, icons::BROOM, "Sanitize", false, modify, "Remove all hidden metadata, scripts, and attachments")
                && let Some(id) = app.active_doc_id()
            {
                app.apply_edit(id, Edit::Sanitize);
            }
        });
    });
}

fn show_tab_layout(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, _, _, _) = doc_caps(app);
    let p = app.palette;
    let cur_mode = app.active_tab.and_then(|i| app.tabs.get(i)).map(|t| t.view_mode);
    cluster(app, ui, "Page View", |app, ui| {
        if large_btn(ui, &p, icons::FILE, "Single", cur_mode == Some(ViewMode::Single), has, "One page at a time") {
            set_view_mode(app, ViewMode::Single);
        }
        if large_btn(ui, &p, icons::ROWS, "Continuous", cur_mode == Some(ViewMode::Continuous), has, "Scroll continuously") {
            set_view_mode(app, ViewMode::Continuous);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::BOOK_OPEN, "Facing", cur_mode == Some(ViewMode::Facing), has, "Two pages side-by-side") {
                set_view_mode(app, ViewMode::Facing);
            }
            if small_btn(ui, &p, icons::SQUARES_FOUR, "Page Grid", cur_mode == Some(ViewMode::OrganizerGrid), has, "Organize page thumbnails") {
                set_view_mode(app, ViewMode::OrganizerGrid);
            }
        });
    });
    cluster(app, ui, "Zoom & Rotate", |app, ui| {
        if large_btn(ui, &p, icons::ARROWS_OUT_LINE_HORIZONTAL, "Fit Width", false, has, "Fit page width to window") {
            set_zoom_mode(app, crate::settings::ZoomMode::FitWidth);
        }
        if large_btn(ui, &p, icons::FRAME_CORNERS, "Fit Page", false, has, "Fit whole page in window") {
            set_zoom_mode(app, crate::settings::ZoomMode::FitPage);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::MAGNIFYING_GLASS_PLUS, "Zoom 100%", false, has, "Actual size (100%)") {
                set_zoom_mode(app, crate::settings::ZoomMode::Custom(1.0));
            }
            if small_btn(ui, &p, icons::ARROWS_CLOCKWISE, "Rotate View", false, has, "Rotate display view 90° clockwise")
                && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
            {
                tab.view_rotation = (tab.view_rotation + 90) % 360;
            }
        });
    });
    cluster(app, ui, "Standards, Print & Automate", |app, ui| {
        let can_print = app.active_doc().is_some_and(|d| d.allows_printing());
        if large_btn(ui, &p, icons::PRINTER, "Print", false, can_print, "Print document") {
            app.start_print_modal();
        }
        if large_btn(ui, &p, icons::CHECK_CIRCLE, "Standards", false, has, "PDF/A, PDF/UA, and PDF/X standards & preflight") {
            app.start_preflight_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::PRINTER, "Print Prod.", false, has, "Convert colours, printer marks, fix hairlines, page boxes") {
                app.start_print_production_modal();
            }
            if small_btn(ui, &p, icons::INFO, "Properties", false, has, "Document properties & metadata") {
                app.modal = Some(ModalState::Properties);
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::LIST_CHECKS, "Guided Actions", false, has, "Run multi-step automated workflows & batch jobs") {
                app.start_guided_actions_modal();
            }
            if small_btn(ui, &p, icons::MAGNIFYING_GLASS, "Search Index", false, has, "Embed full-text index or search across a folder") {
                app.start_search_index_modal();
            }
        });
    });
}

fn show_tab_accessibility(app: &mut WeaveApp, ui: &mut Ui) {
    let (has, modify, _, _) = doc_caps(app);
    let p = app.palette;
    cluster(app, ui, "Make Accessible", |app, ui| {
        if large_btn(ui, &p, icons::MAGIC_WAND, "Wizard", false, modify, "Guided Make Accessible wizard (title, language, tags, tab order)") {
            app.start_make_accessible_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::SCAN, "Run OCR", false, modify, "Recognize scanned text for screen readers") {
                app.start_ocr_modal();
            }
            if small_btn(ui, &p, icons::SPARKLE, "Enhance Scan", false, modify, "Clean scanned page images") {
                run_quick_scan_enhance(app);
            }
        });
    });
    cluster(app, ui, "Tag & Structure", |app, ui| {
        if large_btn(ui, &p, icons::TAG, "Auto-Tag", false, modify, "Automatically tag headings, paragraphs, images, and form fields")
            && let Some(id) = app.active_doc_id()
            && app.apply_edit(id, Edit::AutoTagDocument)
        {
            if let Some(tab_idx) = app.active_tab
                && let Some(doc) = app.session.get(id)
            {
                app.tabs[tab_idx].a11y_report = doc.accessibility_check(&weave_a11y::Options::default());
            }
            app.toast("Generated document structure tags", false);
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::TEXTBOX, "Tag Forms", false, modify, "Add structure tags to form fields")
                && let Some(id) = app.active_doc_id()
                && app.apply_edit(id, Edit::AutoTagFormFields)
            {
                app.toast("Tagged interactive form fields", false);
            }
            if small_btn(ui, &p, icons::LIST, "Tag Tree", false, has, "Open Structure Tags & Reading Order panel") {
                app.open_sidebar(SidebarTab::Tags);
            }
        });
    });
    cluster(app, ui, "Alt Text & Order", |app, ui| {
        if large_btn(ui, &p, icons::IMAGE, "Alt Text", false, modify, "Review and edit figure alternate text") {
            app.start_alt_text_modal();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::ROWS, "Tab Order", false, modify, "Set all pages to Follow Document Structure")
                && let Some(id) = app.active_doc_id()
            {
                let pages: Vec<usize> = app.session.get(id).map(|d| (0..d.info.pages.len()).collect()).unwrap_or_default();
                if app.apply_edit(id, Edit::SetTabOrder { pages, order: weave_engine::TabOrder::Structure }) {
                    app.toast("Tab order set to Document Structure", false);
                }
            }
            if small_btn(ui, &p, icons::BOOKMARK_SIMPLE, "From Headings", false, modify, "Build bookmarks outline from tagged headings")
                && let Some(id) = app.active_doc_id()
                && app.apply_edit(id, Edit::BookmarksFromStructure)
            {
                app.open_sidebar(SidebarTab::Bookmarks);
                app.toast("Generated bookmarks from headings", false);
            }
        });
    });
    cluster(app, ui, "Audit & Standards", |app, ui| {
        if large_btn(ui, &p, icons::CHECK_CIRCLE, "Full Check", false, has, "Run 32-rule accessibility checker") {
            app.run_a11y_check();
        }
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::CODE, "HTML Report", false, has, "Export self-contained HTML accessibility report") {
                crate::a11y_ui::export_a11y_report_html(app);
            }
            if small_btn(ui, &p, icons::SHIELD_CHECK, "PDF/A Check", false, has, "Verify or convert to PDF/A archival standard") {
                app.start_preflight_modal();
            }
        });
        ui.vertical(|ui| {
            if small_btn(ui, &p, icons::SPARKLE, "AI Fix", app.assistant_open, true, "Ask the AI Assistant to audit & fix accessibility") {
                app.assistant_open = !app.assistant_open;
                app.settings.assistant_open = app.assistant_open;
                app.settings.save(&app.paths.config);
            }
        });
    });
}

fn set_view_mode(app: &mut WeaveApp, mode: ViewMode) {
    if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
        tab.view_mode = mode;
    }
}

fn set_zoom_mode(app: &mut WeaveApp, zm: crate::settings::ZoomMode) {
    if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
        tab.zoom_mode = zm;
        if let crate::settings::ZoomMode::Custom(z) = zm {
            tab.zoom = z;
        }
    }
}

fn show_contextual_needed(app: &WeaveApp) -> bool {
    matches!(
        app.tool,
        ActiveTool::EditContent
            | ActiveTool::TypeText
            | ActiveTool::AddTextBox
            | ActiveTool::Highlight
            | ActiveTool::Underline
            | ActiveTool::Strikeout
            | ActiveTool::Squiggly
            | ActiveTool::Shape(_)
            | ActiveTool::Ink
            | ActiveTool::Callout
    ) || app
        .active_tab
        .and_then(|i| app.tabs.get(i))
        .is_some_and(|t| t.selected_annot.is_some() || t.selected_added.is_some() || t.editing.is_some())
}

fn show_contextual_strip(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    egui::Panel::top("weave_context_bar")
        .exact_size(CONTEXT_BAR_H)
        .frame(
            egui::Frame::new()
                .fill(sedge_kit::mix(p.header_bg, p.view_bg, 0.5))
                .inner_margin(Margin::symmetric(12, 4))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("weave_context_bar_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new(format!("Active: {}", app.tool.label())).size(12.0).strong().color(p.accent));
                        ui.separator();
                        ui.label(RichText::new("Color").size(12.0).color(p.muted));
                        for (rgb, tip) in [
                            ([1.0, 0.9, 0.2], "Yellow"),
                            ([0.14, 0.45, 0.41], "Teal"),
                            ([0.85, 0.22, 0.22], "Red"),
                            ([0.16, 0.42, 0.82], "Blue"),
                            ([0.1, 0.1, 0.1], "Black"),
                        ] {
                            let c = egui::Color32::from_rgb((rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8);
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 7.0, c);
                            if (app.markup_color[0] - rgb[0]).abs() < 0.05 && (app.markup_color[1] - rgb[1]).abs() < 0.05 {
                                ui.painter().circle_stroke(r.center(), 8.5, Stroke::new(1.5, p.fg));
                            }
                            if resp.on_hover_text(tip).clicked() {
                                app.markup_color = rgb;
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new("Font").size(12.0).color(p.muted));
                        egui::ComboBox::from_id_salt("weave_ctx_font")
                            .selected_text(app.text_family.label())
                            .width(92.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut app.text_family, FontFamily::Helvetica, "Helvetica");
                                ui.selectable_value(&mut app.text_family, FontFamily::Times, "Times");
                                ui.selectable_value(&mut app.text_family, FontFamily::Courier, "Courier");
                            });
                        ui.add(egui::DragValue::new(&mut app.text_size).range(6.0..=72.0).suffix(" pt").speed(0.2));
                        ui.toggle_value(&mut app.text_bold, RichText::new("B").strong());
                        ui.toggle_value(&mut app.text_italic, RichText::new("I").italics());
                        ui.separator();
                        ui.label(RichText::new("Stroke").size(12.0).color(p.muted));
                        ui.add(egui::DragValue::new(&mut app.stroke_width).range(0.5..=16.0).suffix(" pt").speed(0.1));
                    });
                });
        });
}

fn add_image_to_current_page(app: &mut WeaveApp) {
    let Some(tab) = app.active_tab.and_then(|i| app.tabs.get(i)) else { return };
    let (id, page) = (tab.doc_id, tab.current_page);
    let Some(file) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "tif", "tiff", "bmp"])
        .pick_file()
    else {
        return;
    };
    let Ok(bytes) = std::fs::read(&file) else { return };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "image.png".into());
    app.apply_edit(
        id,
        Edit::AddImage {
            page,
            rect: None,
            name,
            bytes: std::sync::Arc::new(bytes),
        },
    );
}

fn auto_link_urls(app: &mut WeaveApp) {
    let Some(id) = app.active_doc_id() else { return };
    let links = app.session.find_urls(id);
    if links.is_empty() {
        app.toast("No unlinked URLs found", false);
        return;
    }
    let n = links.len();
    if app.apply_edit(
        id,
        Edit::AddLinks {
            links,
            style: weave_engine::LinkStyle::default(),
        },
    ) {
        app.toast(format!("Added {n} clickable link(s)"), false);
    }
}

pub(crate) fn insert_pages_from_file(app: &mut WeaveApp) {
    let Some(tab) = app.active_tab.and_then(|i| app.tabs.get(i)) else { return };
    let (id, at) = (tab.doc_id, tab.current_page + 1);
    let Some(file) = rfd::FileDialog::new()
        .add_filter("PDF or Image", &["pdf", "png", "jpg", "jpeg"])
        .pick_file()
    else {
        return;
    };
    let Ok(bytes) = std::fs::read(&file) else { return };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "insert.pdf".into());
    let bytes = std::sync::Arc::new(bytes);
    match app.session.insert_source(id, &name, &bytes) {
        Ok((_, pdf)) => {
            app.apply_edit(
                id,
                Edit::InsertPagesFrom {
                    name,
                    bytes: pdf,
                    pages: None,
                    at,
                    field_conflicts: weave_engine::FieldConflicts::Rename,
                },
            );
        }
        Err(e) => app.toast(e.to_string(), true),
    }
}

pub(crate) fn replace_pages_from_file(app: &mut WeaveApp) {
    let Some(tab) = app.active_tab.and_then(|i| app.tabs.get(i)) else { return };
    let id = tab.doc_id;
    let target_pages: Vec<usize> = if tab.selected_pages.is_empty() {
        vec![tab.current_page]
    } else {
        tab.selected_pages.iter().copied().collect()
    };
    let Some(file) = rfd::FileDialog::new()
        .add_filter("PDF or Image", &["pdf", "png", "jpg", "jpeg"])
        .pick_file()
    else {
        return;
    };
    let Ok(bytes) = std::fs::read(&file) else { return };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "replace.pdf".into());
    let bytes = std::sync::Arc::new(bytes);
    match app.session.insert_source(id, &name, &bytes) {
        Ok((src_count, pdf)) => {
            let take = target_pages.len().min(src_count);
            if take == 0 {
                app.toast("Selected replacement file has no pages", true);
                return;
            }
            let src_pages: Vec<usize> = (0..take).collect();
            let dst_pages = target_pages[..take].to_vec();
            app.apply_edit(
                id,
                Edit::ReplacePages {
                    pages: dst_pages,
                    name,
                    bytes: pdf,
                    src_pages,
                },
            );
        }
        Err(e) => app.toast(e.to_string(), true),
    }
}

fn extract_current_page(app: &mut WeaveApp) {
    let Some(tab) = app.active_tab.and_then(|i| app.tabs.get(i)) else { return };
    let (id, page) = (tab.doc_id, tab.current_page);
    match app.session.extract(id, &[page]) {
        Ok(bytes) => {
            if let Ok(new_id) = app.session.open_new(format!("Page {}.pdf", page + 1), bytes) {
                app.tabs.push(crate::state::DocTab::new(new_id, &app.settings));
                app.active_tab = Some(app.tabs.len() - 1);
            }
        }
        Err(e) => app.toast(e.to_string(), true),
    }
}

fn export_comments_xfdf(app: &mut WeaveApp) {
    let Some(id) = app.active_doc_id() else { return };
    let Some(dest) = rfd::FileDialog::new()
        .set_file_name("comments.xfdf")
        .add_filter("XFDF", &["xfdf"])
        .save_file()
    else {
        return;
    };
    match app.session.export_data(id, weave_engine::DataFormat::Xfdf, true, false) {
        Ok(bytes) => match crate::state::write_atomic_file(&dest, &bytes) {
            Ok(()) => app.toast("Comments exported to XFDF", false),
            Err(e) => app.toast(format!("Write failed: {e}"), true),
        },
        Err(e) => app.toast(e.to_string(), true),
    }
}

fn export_form_data(app: &mut WeaveApp) {
    let Some(id) = app.active_doc_id() else { return };
    let Some(dest) = rfd::FileDialog::new()
        .set_file_name("form-data.xfdf")
        .add_filter("XFDF", &["xfdf"])
        .save_file()
    else {
        return;
    };
    match app.session.export_data(id, weave_engine::DataFormat::Xfdf, false, true) {
        Ok(bytes) => match crate::state::write_atomic_file(&dest, &bytes) {
            Ok(()) => app.toast("Form data exported", false),
            Err(e) => app.toast(format!("Write failed: {e}"), true),
        },
        Err(e) => app.toast(e.to_string(), true),
    }
}

fn run_quick_scan_enhance(app: &mut WeaveApp) {
    let Some(id) = app.active_doc_id() else { return };
    app.toast("Use Recognize Text with Auto-rotate & Deskew for scanned pages", false);
    let _ = (id, MarkKind::Background);
    app.start_ocr_modal();
}
