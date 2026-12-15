//! Unified PDF tools panels and specialized modals:
//! Tools Hub, Fill & Sign, Prepare a Form, Stamps, Remove Hidden Info,
//! Find & Redact, Print Production, Measure Scale/CSV, Guided Actions, and Search Index.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use egui::{Color32, CornerRadius, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;
use weave_engine::actions::{self, Step};
use weave_engine::{
    BoxSpec, Edit, FillMark, Hairlines, Hidden, MarkKind, NewAnnotation, PageBox, PrinterMarks,
    Shape, StampGroup, StampKind, Style, TabOrder, HIDDEN,
};

use crate::state::{ActiveTool, JobKind, ModalState, ToolLaunch, WeaveApp, write_atomic_file};

const SEARCH_INDEX_KEY: &str = "weave-search-index.json";

pub fn show_tools_sidebar(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    ui.label(RichText::new("RECOMMENDED TOOLS").size(11.0).strong().color(p.muted));
    ui.add_space(4.0);
    for (icon, label, sub, launch) in [
        (icons::SQUARES_FOUR, "Organize pages", "Page grid · Rotate · Delete", ToolLaunch::OrganizePages),
        (icons::CHAT_TEARDROP_TEXT, "Add comments", "Sticky note · Highlight · Underline", ToolLaunch::AddComments),
        (icons::TEXTBOX, "Prepare a form", "Field list · Detect form fields · Clear form", ToolLaunch::PrepareForm),
        (icons::PENCIL_SIMPLE, "Edit a PDF", "Edit text & images · Rotate · Insert", ToolLaunch::EditPdf),
        (icons::LOCK, "Protect a PDF", "Protect with password · Remove hidden info", ToolLaunch::ProtectPdf),
        (icons::SIGNATURE, "Fill & Sign", "Add text · Marks · Signature · Initials", ToolLaunch::FillSign),
    ] {
        tool_card_row(app, ui, icon, label, sub, launch);
    }

    ui.add_space(8.0);
    ui.label(RichText::new("OTHER OPTIONS").size(11.0).strong().color(p.muted));
    ui.add_space(4.0);
    tool_list_row(app, ui, icons::FILES, "Combine files", ToolLaunch::CombineFiles);
    tool_list_row(app, ui, icons::EYE_SLASH, "Redact a PDF", ToolLaunch::RedactPdf);
    tool_list_row(app, ui, icons::TEXTBOX, "Prepare a form", ToolLaunch::PrepareForm);

    ui.add_space(8.0);
    ui.label(RichText::new("ALL TOOLS").size(11.0).strong().color(p.muted));
    ui.add_space(4.0);
    for (icon, label, launch) in all_tools_catalog() {
        tool_list_row(app, ui, icon, label, launch);
    }
}

pub fn all_tools_catalog() -> [(&'static str, &'static str, ToolLaunch); 14] {
    [
        (icons::SCAN, "Scan & OCR", ToolLaunch::ScanOcr),
        (icons::LOCK, "Protect a PDF", ToolLaunch::ProtectPdf),
        (icons::EYE_SLASH, "Redact a PDF", ToolLaunch::RedactPdf),
        (icons::ARROWS_IN, "Compress a PDF", ToolLaunch::CompressPdf),
        (icons::TEXTBOX, "Prepare a form", ToolLaunch::PrepareForm),
        (icons::STAMP, "Add a stamp", ToolLaunch::AddStamp),
        (icons::SEAL_CHECK, "Secure Digital Signing", ToolLaunch::UseCertificate),
        (icons::PRINTER, "Use print production", ToolLaunch::PrintProduction),
        (icons::RULER, "Measure objects", ToolLaunch::MeasureObjects),
        (icons::GIT_DIFF, "Compare files", ToolLaunch::CompareFiles),
        (icons::LIST_CHECKS, "Use guided actions", ToolLaunch::GuidedActions),
        (icons::CHECK_CIRCLE, "Prepare for accessibility", ToolLaunch::PrepareAccessibility),
        (icons::SHIELD_CHECK, "Apply PDF standards", ToolLaunch::ApplyStandards),
        (icons::MAGNIFYING_GLASS, "Add search index", ToolLaunch::SearchIndex),
    ]
}

fn tool_card_row(app: &mut WeaveApp, ui: &mut Ui, icon: &str, title: &str, sub: &str, launch: ToolLaunch) {
    let p = app.palette;
    let frame = egui::Frame::new()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(MarginRect::card());
    let mut clicked = false;
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let resp = ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(16.0).color(p.accent));
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(12.5).strong());
                ui.label(RichText::new(sub).size(11.0).color(p.muted));
            });
        }).response;
        if ui.interact(resp.rect, ui.scope_id().with(title), Sense::click()).clicked() {
            clicked = true;
        }
    });
    if clicked {
        app.launch_tool(launch);
    }
    ui.add_space(4.0);
}

struct MarginRect;
impl MarginRect {
    fn card() -> egui::Margin {
        egui::Margin::symmetric(8, 6)
    }
}

fn tool_list_row(app: &mut WeaveApp, ui: &mut Ui, icon: &str, label: &str, launch: ToolLaunch) {
    let p = app.palette;
    let btn = egui::Button::new(RichText::new(format!("{icon}  {label}")).size(12.5).color(p.fg))
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(ui.available_width(), 28.0));
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
        if ui.add(btn).clicked() {
            app.launch_tool(launch);
        }
    });
}

pub fn show_fill_sign_sidebar(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(doc) = app.active_doc() else {
        ui.label("Open a PDF to fill and sign.");
        return;
    };
    let annot = doc.allows_annotation();
    let modify = doc.allows_modification();
    let p = app.palette;

    ui.label(RichText::new("FILL").size(11.0).strong().color(p.muted));
    ui.add_space(4.0);
    for (icon, label, tool) in [
        (icons::TEXT_T, "Add text", ActiveTool::TypeText),
        (icons::CHECK, "Checkmark", ActiveTool::FillMark(FillMark::Check)),
        (icons::X, "Cross", ActiveTool::FillMark(FillMark::Cross)),
        (icons::CIRCLE, "Dot", ActiveTool::FillMark(FillMark::Dot)),
        (icons::MINUS, "Line", ActiveTool::FillMark(FillMark::Line)),
        (icons::CLOCK, "Date", ActiveTool::FillDate),
    ] {
        fill_tool_row(app, ui, icon, label, tool, annot);
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("SIGN YOURSELF").size(11.0).strong().color(p.muted));
    ui.add_space(4.0);

    let sigs = app.settings.saved_signatures.clone();
    let mut delete_id = None;
    for sig in sigs {
        ui.horizontal(|ui| {
            let active = app.tool == ActiveTool::QuickSign(sig.id);
            let tag = if sig.is_initials { "Initials" } else { "Signature" };
            let btn = egui::Button::new(
                RichText::new(format!("{}  {} ({tag})", icons::SIGNATURE, sig.label))
                    .size(12.5)
                    .color(if active { p.accent_fg } else { p.fg }),
            )
            .fill(if active { p.accent_bg } else { p.card_bg })
            .min_size(Vec2::new((ui.available_width() - 28.0).max(120.0), 28.0));
            if ui.add_enabled(annot, btn).clicked() {
                app.tool = ActiveTool::QuickSign(sig.id);
                app.toast(format!("Click page to place \"{}\"", sig.label), false);
            }
            if ui.small_button("×").on_hover_text("Delete saved signature").clicked() {
                delete_id = Some(sig.id);
            }
        });
    }
    if let Some(id) = delete_id {
        app.settings.saved_signatures.retain(|s| s.id != id);
        app.settings.save(&app.paths.config);
        if app.tool == ActiveTool::QuickSign(id) {
            app.tool = ActiveTool::SelectText;
        }
    }

    ui.add_space(4.0);
    if ui.add(egui::Button::new(format!("{}  Add signature", icons::PLUS)).min_size(Vec2::new(ui.available_width(), 28.0))).clicked() {
        app.open_quicksign_manager(false);
    }
    if ui.add(egui::Button::new(format!("{}  Add initials", icons::PLUS)).min_size(Vec2::new(ui.available_width(), 28.0))).clicked() {
        app.open_quicksign_manager(true);
    }

    ui.add_space(8.0);
    if ui.checkbox(&mut app.settings.lock_fill_sign_on_save, "Lock into the page when saving").changed() {
        app.settings.save(&app.paths.config);
    }
    if ui
        .add_enabled(modify, egui::Button::new(format!("{}  Lock marks now", icons::LOCK)))
        .on_hover_text("Flatten all Fill & Sign text, marks, and signatures into page content")
        .clicked()
        && let Some(id) = app.active_doc_id()
    {
        app.apply_edit(id, Edit::FlattenFillSign);
    }
}

fn fill_tool_row(app: &mut WeaveApp, ui: &mut Ui, icon: &str, label: &str, tool: ActiveTool, enabled: bool) {
    let p = app.palette;
    let active = app.tool == tool;
    let row = egui::Frame::new()
        .fill(if active { sedge_kit::mix(p.accent_bg, p.card_bg, 0.72) } else { p.card_bg })
        .stroke(Stroke::new(1.0, if active { p.accent } else { p.line }))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(MarginRect::card());
    let mut clicked = false;
    row.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let resp = ui
            .horizontal(|ui| {
                ui.label(RichText::new(icon).size(14.5).color(p.accent));
                ui.label(RichText::new(label).size(12.5).color(if enabled { p.fg } else { p.muted }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let badge_text = if active { "Active" } else { "Ready" };
                    let badge_bg = if active { p.accent_bg } else { sedge_kit::mix(p.accent_bg, p.view_bg, 0.78) };
                    let badge_fg = if active { p.accent_fg } else { p.accent };
                    egui::Frame::new()
                        .fill(badge_bg)
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.label(RichText::new(badge_text).size(10.5).strong().color(badge_fg));
                        });
                });
            })
            .response;
        if enabled && ui.interact(resp.rect, ui.scope_id().with(label), Sense::click()).clicked() {
            clicked = true;
        }
    });
    if clicked {
        app.tool = tool;
    }
    ui.add_space(3.0);
}

pub fn show_forms_sidebar(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let modify = doc.allows_modification();
    let can_fill = doc.allows_form_filling();
    let fields = doc.info.fields.clone();
    let p = app.palette;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        if ui.add_enabled(modify, egui::Button::new("Detect Fields")).clicked() {
            app.detect_form_fields_now();
        }
        if ui.add_enabled(can_fill, egui::Button::new("Clear Form")).clicked() {
            app.apply_edit(doc_id, Edit::ResetForm { names: None });
        }
        if ui.button("Import…").clicked() {
            app.import_form_data_dialog();
        }
    });
    if modify {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let pages: Vec<usize> = app.session.get(doc_id).map(|d| (0..d.info.pages.len()).collect()).unwrap_or_default();
            if ui.small_button("Tab: Rows").clicked() {
                app.apply_edit(doc_id, Edit::SetTabOrder { pages: pages.clone(), order: TabOrder::Row });
            }
            if ui.small_button("Tab: Cols").clicked() {
                app.apply_edit(doc_id, Edit::SetTabOrder { pages: pages.clone(), order: TabOrder::Column });
            }
            if ui.small_button("Tab: Structure").clicked() {
                app.apply_edit(doc_id, Edit::SetTabOrder { pages, order: TabOrder::Structure });
            }
        });
    }

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(format!("{} form field(s)", fields.len())).size(12.0).strong().color(p.muted));
    ui.add_space(4.0);

    if fields.is_empty() {
        ui.label(RichText::new("No interactive form fields yet. Use Detect Fields or add fields from the Forms ribbon tab.").size(12.0).color(p.muted));
        return;
    }

    let mut jump = None;
    let mut del_name = None;
    for f in fields {
        sedge_kit::section_card(ui, "", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&f.name).strong().size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if modify && ui.small_button("×").on_hover_text("Delete field").clicked() {
                        del_name = Some(f.name.clone());
                    }
                    if let Some(pg) = f.page
                        && ui.small_button(format!("p.{}", pg + 1)).clicked()
                    {
                        jump = Some(pg);
                    }
                });
            });
            ui.label(RichText::new(format!("{:?}{}", f.kind, f.value.as_deref().map(|v| format!(" · \"{v}\"")).unwrap_or_default())).size(11.0).color(p.muted));
        });
        ui.add_space(3.0);
    }
    if let Some(pg) = jump {
        app.tabs[tab_idx].current_page = pg;
        app.tabs[tab_idx].scroll_to_page = Some(pg);
    }
    if let Some(name) = del_name {
        app.apply_edit(doc_id, Edit::DeleteField { name });
    }
}

pub fn show_modals(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(modal) = app.modal.take() else { return };
    match modal {
        ModalState::StampPalette => show_stamp_palette_modal(app, ctx),
        ModalState::RemoveHidden { counts, selected } => show_remove_hidden_modal(app, ctx, counts, selected),
        ModalState::FindRedact { query, case_sensitive, whole_word, match_count, status } => {
            show_find_redact_modal(app, ctx, query, case_sensitive, whole_word, match_count, status);
        }
        ModalState::PrintProduction {
            color_target, preserve_black, color_images, color_annots,
            pm_trim, pm_bleed, pm_reg, pm_bars, pm_info, pm_weight, pm_make_room,
            hl_thresh, hl_width, hl_type3, hl_patterns,
            box_which, box_margins, all_pages, status,
        } => {
            show_print_production_modal(
                app, ctx,
                PrintProdState {
                    color_target, preserve_black, color_images, color_annots,
                    pm_trim, pm_bleed, pm_reg, pm_bars, pm_info, pm_weight, pm_make_room,
                    hl_thresh, hl_width, hl_type3, hl_patterns,
                    box_which, box_margins, all_pages, status,
                },
            );
        }
        ModalState::MeasureScale { units_per_inch, unit, precision, status } => {
            show_measure_scale_modal(app, ctx, units_per_inch, unit, precision, status);
        }
        ModalState::GuidedActions { selected_idx, custom_steps, add_step_idx, log, error } => {
            show_guided_actions_modal(app, ctx, selected_idx, custom_steps, add_step_idx, log, error);
        }
        ModalState::SearchIndex { query, stats, hits, folder_query, folder_hits, status } => {
            show_search_index_modal(
                app,
                ctx,
                SearchIndexState {
                    query,
                    stats,
                    hits,
                    folder_query,
                    folder_hits,
                    status,
                },
            );
        }
        other => app.modal = Some(other),
    }
}

fn show_stamp_palette_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let mut close = false;
    let mut picked = None;
    let mut custom = false;

    egui::Window::new("Add a Stamp")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(480.0)
        .show(ctx, |ui| {
            ui.label("Pick a stamp then click on the page to place it, or place a custom image/PDF stamp.");
            ui.add_space(6.0);
            for (group, heading) in [
                (StampGroup::Dynamic, "Dynamic (Auto-stamped Author & Time)"),
                (StampGroup::SignHere, "Sign Here"),
                (StampGroup::StandardBusiness, "Standard Business"),
            ] {
                sedge_kit::section_card(ui, heading, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for kind in StampKind::ALL.into_iter().filter(|k| k.group() == group) {
                            let active = app.tool == ActiveTool::Stamp(kind);
                            if sedge_kit::pill_small(ui, active, kind.label()).clicked() {
                                picked = Some(kind);
                            }
                        }
                    });
                });
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Custom Image/PDF Stamp…").clicked() {
                    custom = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if let Some(kind) = picked {
        app.tool = ActiveTool::Stamp(kind);
        app.toast(format!("Click page to place \"{}\" stamp", kind.label()), false);
        return;
    }
    if custom {
        app.add_custom_stamp_dialog();
        return;
    }
    if !close {
        app.modal = Some(ModalState::StampPalette);
    }
}

fn show_remove_hidden_modal(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut counts: Vec<(Hidden, usize)>,
    mut selected: [bool; 9],
) {
    let mut close = false;
    let mut run_selected = false;
    let mut sanitize_all = false;
    let can_mod = app.active_doc().is_some_and(|d| d.allows_modification());

    egui::Window::new("Remove Hidden Information")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(440.0)
        .show(ctx, |ui| {
            ui.label("Select categories to permanently strip before sharing this PDF:");
            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Detected Categories", |ui| {
                for (i, kind) in HIDDEN.iter().enumerate() {
                    let count = counts.iter().find(|(k, _)| k == kind).map_or(0, |(_, c)| *c);
                    ui.checkbox(&mut selected[i], format!("{}  ({count})", kind.label()));
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(can_mod, egui::Button::new("Remove Selected")).clicked() {
                    run_selected = true;
                }
                if sedge_kit::suggested_button(ui, "Sanitize All").clicked() && can_mod {
                    sanitize_all = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if let Some(id) = app.active_doc_id() {
        if sanitize_all {
            if app.apply_edit(id, Edit::Sanitize) {
                app.toast("Sanitized document (save to finalize rewrite)", false);
                counts = app.session.get(id).map(weave_engine::Document::hidden_info).unwrap_or_default();
            }
        } else if run_selected {
            let which: Vec<Hidden> = HIDDEN.iter().enumerate().filter(|(i, _)| selected[*i]).map(|(_, h)| *h).collect();
            if !which.is_empty() && app.apply_edit(id, Edit::RemoveHidden { which }) {
                app.toast("Removed selected hidden information", false);
                counts = app.session.get(id).map(weave_engine::Document::hidden_info).unwrap_or_default();
            }
        }
    }
    if !close {
        app.modal = Some(ModalState::RemoveHidden { counts, selected });
    }
}

fn show_find_redact_modal(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut query: String,
    mut case_sensitive: bool,
    mut whole_word: bool,
    mut match_count: Option<usize>,
    mut status: Option<String>,
) {
    let mut close = false;
    let mut mark = false;
    let mut apply_now = false;
    let can_mod = app.active_doc().is_some_and(|d| d.allows_modification());

    egui::Window::new("Find Text & Redact")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Text to redact:");
                ui.add(egui::TextEdit::singleline(&mut query).hint_text("Enter phrase or identifier").desired_width(240.0));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut case_sensitive, "Match case");
                ui.checkbox(&mut whole_word, "Whole words");
            });
            if let Some(n) = match_count {
                ui.label(RichText::new(format!("{n} redaction mark(s) placed.")).color(app.palette.accent));
            }
            if let Some(st) = &status {
                ui.label(RichText::new(st).size(12.0));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(can_mod && !query.trim().is_empty(), egui::Button::new("Mark All Matches")).clicked() {
                    mark = true;
                }
                if sedge_kit::suggested_button(ui, "Apply Redactions Now").clicked() && can_mod {
                    apply_now = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if mark {
        let placed = mark_query_redactions(app, &query, case_sensitive, whole_word);
        match_count = Some(placed);
        status = Some(if placed == 0 { "No matches found in document.".into() } else { format!("Marked {placed} occurrence(s). Click Apply Redactions Now to permanently remove.") });
    }
    if apply_now {
        app.apply_redactions_now();
        close = true;
    }
    if !close {
        app.modal = Some(ModalState::FindRedact {
            query,
            case_sensitive,
            whole_word,
            match_count,
            status,
        });
    }
}

fn mark_query_redactions(app: &mut WeaveApp, query: &str, case_sensitive: bool, whole_word: bool) -> usize {
    let Some(doc_id) = app.active_doc_id() else { return 0 };
    let Some(doc) = app.session.get(doc_id) else { return 0 };
    if !doc.allows_copying() {
        return 0;
    }
    let pages = doc.info.pages.clone();
    let mut renderer = weave_render::PageRenderer::new(doc.display.clone(), Default::default());
    let mut edits = Vec::new();
    let author = app.settings.author_name.clone();
    for (page, info) in pages.iter().enumerate() {
        let res = renderer.render(weave_render::RenderRequest {
            page,
            kind: weave_render::RequestKind::Text,
            scale: 1.0,
            ..Default::default()
        });
        let Some(pt) = res.text else { continue };
        for range in pt.find_opts(query, case_sensitive, whole_word) {
            let quads: Vec<[f64; 8]> = pt
                .line_rects(range)
                .into_iter()
                .map(|r| {
                    let a = info.view_to_user(r[0], r[1]);
                    let b = info.view_to_user(r[2], r[3]);
                    weave_engine::rect_quad([a[0].min(b[0]) as f64, a[1].min(b[1]) as f64, a[0].max(b[0]) as f64, a[1].max(b[1]) as f64])
                })
                .collect();
            if !quads.is_empty() {
                let shape = Shape::Redact { quads, overlay: String::new(), look: Default::default() };
                let style = Style::default_for(&shape);
                edits.push(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: String::new(),
                    author: author.clone(),
                }));
            }
        }
    }
    let count = edits.len();
    if count > 0 {
        app.apply_edit(doc_id, Edit::Batch { label: format!("Mark \"{query}\" for redaction"), edits });
    }
    count
}

struct PrintProdState {
    color_target: usize,
    preserve_black: bool,
    color_images: bool,
    color_annots: bool,
    pm_trim: bool,
    pm_bleed: bool,
    pm_reg: bool,
    pm_bars: bool,
    pm_info: bool,
    pm_weight: f64,
    pm_make_room: bool,
    hl_thresh: f64,
    hl_width: f64,
    hl_type3: bool,
    hl_patterns: bool,
    box_which: usize,
    box_margins: [f64; 4],
    all_pages: bool,
    status: Option<String>,
}

fn show_print_production_modal(app: &mut WeaveApp, ctx: &egui::Context, mut st: PrintProdState) {
    let mut close = false;
    let mut run_colors = false;
    let mut run_marks = false;
    let mut clear_marks = false;
    let mut run_hairlines = false;
    let mut run_boxes = false;
    let mut reset_box = false;

    let (mod_ok, assemble_ok, transp_pages, decl_summary) = inspect_print_prod(app);

    egui::Window::new("Print Production & Prepress")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(520.0)
        .show(ctx, |ui| {
            ui.checkbox(&mut st.all_pages, "Apply to all pages (uncheck for current page only)");
            ui.label(RichText::new(format!("Standards: {decl_summary} · Transparent pages: {}", transp_pages.len())).size(12.0).color(app.palette.muted));
            ui.add_space(4.0);

            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                sedge_kit::section_card(ui, "Convert Colours", |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut st.color_target, 0, "Grayscale");
                        ui.radio_value(&mut st.color_target, 1, "RGB");
                        ui.radio_value(&mut st.color_target, 2, "CMYK");
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut st.preserve_black, "Preserve Black");
                        ui.checkbox(&mut st.color_images, "Images");
                        ui.checkbox(&mut st.color_annots, "Annotations");
                    });
                    if ui.add_enabled(mod_ok, egui::Button::new("Convert Colours")).clicked() {
                        run_colors = true;
                    }
                });
                ui.add_space(6.0);
                sedge_kit::section_card(ui, "Printer Marks", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut st.pm_trim, "Trim");
                        ui.checkbox(&mut st.pm_bleed, "Bleed");
                        ui.checkbox(&mut st.pm_reg, "Registration");
                        ui.checkbox(&mut st.pm_bars, "Color Bars");
                        ui.checkbox(&mut st.pm_info, "Page Info");
                        ui.checkbox(&mut st.pm_make_room, "Widen Page");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Weight (pt):");
                        ui.add(egui::DragValue::new(&mut st.pm_weight).range(0.1..=2.0).speed(0.05));
                        if ui.add_enabled(mod_ok, egui::Button::new("Add Marks")).clicked() {
                            run_marks = true;
                        }
                        if ui.add_enabled(mod_ok, egui::Button::new("Remove Marks")).clicked() {
                            clear_marks = true;
                        }
                    });
                });
                ui.add_space(6.0);
                sedge_kit::section_card(ui, "Fix Hairlines", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Narrower than (pt):");
                        ui.add(egui::DragValue::new(&mut st.hl_thresh).range(0.01..=5.0).speed(0.02));
                        ui.label("Replace with:");
                        ui.add(egui::DragValue::new(&mut st.hl_width).range(0.1..=10.0).speed(0.05));
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut st.hl_type3, "Type 3");
                        ui.checkbox(&mut st.hl_patterns, "Patterns");
                        if ui.add_enabled(mod_ok, egui::Button::new("Fix Hairlines")).clicked() {
                            run_hairlines = true;
                        }
                    });
                });
                ui.add_space(6.0);
                sedge_kit::section_card(ui, "Set Page Boxes (Margins in pt)", |ui| {
                    ui.horizontal(|ui| {
                        for (idx, lbl) in [(0, "Crop"), (1, "Trim"), (2, "Bleed"), (3, "Art"), (4, "Media")] {
                            ui.radio_value(&mut st.box_which, idx, lbl);
                        }
                    });
                    ui.horizontal(|ui| {
                        for (i, lbl) in ["L", "B", "R", "T"].into_iter().enumerate() {
                            ui.label(lbl);
                            ui.add(egui::DragValue::new(&mut st.box_margins[i]).range(0.0..=300.0).speed(1.0));
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(assemble_ok, egui::Button::new("Apply Box Margins")).clicked() {
                            run_boxes = true;
                        }
                        if ui.add_enabled(assemble_ok, egui::Button::new("Reset Box")).clicked() {
                            reset_box = true;
                        }
                    });
                });
            });
            if let Some(msg) = &st.status {
                ui.label(RichText::new(msg).size(12.0).color(app.palette.accent));
            }
            ui.add_space(6.0);
            if ui.button("Close").clicked() {
                close = true;
            }
        });

    apply_print_prod_actions(app, &mut st, run_colors, run_marks, clear_marks, run_hairlines, run_boxes, reset_box);
    if !close {
        app.modal = Some(ModalState::PrintProduction {
            color_target: st.color_target,
            preserve_black: st.preserve_black,
            color_images: st.color_images,
            color_annots: st.color_annots,
            pm_trim: st.pm_trim,
            pm_bleed: st.pm_bleed,
            pm_reg: st.pm_reg,
            pm_bars: st.pm_bars,
            pm_info: st.pm_info,
            pm_weight: st.pm_weight,
            pm_make_room: st.pm_make_room,
            hl_thresh: st.hl_thresh,
            hl_width: st.hl_width,
            hl_type3: st.hl_type3,
            hl_patterns: st.hl_patterns,
            box_which: st.box_which,
            box_margins: st.box_margins,
            all_pages: st.all_pages,
            status: st.status,
        });
    }
}

fn inspect_print_prod(app: &WeaveApp) -> (bool, bool, Vec<usize>, String) {
    let Some(doc) = app.active_doc() else {
        return (false, false, Vec::new(), "None".into());
    };
    let mod_ok = doc.allows_modification();
    let assemble_ok = doc.allows_assembly();
    let decl = doc.standards();
    let mut parts = Vec::new();
    if let Some((part, conf)) = decl.pdfa {
        parts.push(format!("PDF/A-{part}{conf}"));
    }
    if let Some(ua) = decl.pdfua {
        parts.push(format!("PDF/UA-{ua}"));
    }
    if !decl.output_intents.is_empty() {
        parts.push(decl.output_intents.join(", "));
    }
    let summary = if parts.is_empty() { "None declared".into() } else { parts.join(" · ") };
    let transp = weave_cos::Document::open(doc.bytes.clone())
        .map(|cos| {
            weave_model::pages(&cos)
                .iter()
                .enumerate()
                .filter(|(_, p)| weave_preflight::page_uses_transparency(&cos, &p.dict))
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default();
    (mod_ok, assemble_ok, transp, summary)
}

#[allow(clippy::too_many_arguments)]
fn apply_print_prod_actions(
    app: &mut WeaveApp,
    st: &mut PrintProdState,
    run_colors: bool,
    run_marks: bool,
    clear_marks: bool,
    run_hairlines: bool,
    run_boxes: bool,
    reset_box: bool,
) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let pages: Vec<usize> = if st.all_pages {
        app.session.get(doc_id).map(|d| (0..d.info.pages.len()).collect()).unwrap_or_default()
    } else {
        vec![app.tabs[tab_idx].current_page]
    };

    if run_colors {
        let target = match st.color_target {
            1 => weave_edit::ColourTarget::Rgb,
            2 => weave_edit::ColourTarget::Cmyk,
            _ => weave_edit::ColourTarget::Gray,
        };
        let settings = weave_edit::ConvertColours {
            target,
            preserve_black: st.preserve_black,
            images: st.color_images,
            annotations: st.color_annots,
        };
        if app.apply_edit(doc_id, Edit::ConvertColours { pages: pages.clone(), settings }) {
            st.status = Some("Converted document colours.".into());
        }
    }
    if run_marks {
        let name = app.session.get(doc_id).map(|d| d.name.clone()).unwrap_or_default();
        let settings = PrinterMarks {
            trim: st.pm_trim,
            bleed: st.pm_bleed,
            registration: st.pm_reg,
            color_bars: st.pm_bars,
            page_info: st.pm_info,
            line_weight: st.pm_weight,
            make_room: st.pm_make_room.then_some(36.0),
            label: name,
            date: app.session.today_text(None, None).unwrap_or_default(),
        };
        if app.apply_edit(doc_id, Edit::AddPrinterMarks { pages: pages.clone(), settings, replace: true }) {
            st.status = Some("Added printer marks.".into());
        }
    }
    if clear_marks && app.apply_edit(doc_id, Edit::RemoveMarks { kind: MarkKind::PrinterMarks }) {
        st.status = Some("Removed printer marks.".into());
    }
    if run_hairlines {
        let settings = Hairlines {
            narrower_than: st.hl_thresh,
            width: st.hl_width,
            type3: st.hl_type3,
            patterns: st.hl_patterns,
        };
        if app.apply_edit(doc_id, Edit::FixHairlines { pages: pages.clone(), settings }) {
            st.status = Some("Updated hairline stroke widths.".into());
        }
    }
    if run_boxes || reset_box {
        let which = match st.box_which {
            1 => PageBox::Trim,
            2 => PageBox::Bleed,
            3 => PageBox::Art,
            4 => PageBox::Media,
            _ => PageBox::Crop,
        };
        let spec = if reset_box { BoxSpec::Remove } else { BoxSpec::Margins(st.box_margins) };
        if app.apply_edit(doc_id, Edit::SetPageBox { pages, which, spec }) {
            st.status = Some("Updated page geometry boxes.".into());
        }
    }
}

fn show_measure_scale_modal(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut units_per_inch: f64,
    mut unit: String,
    mut precision: u8,
    mut status: Option<String>,
) {
    let mut close = false;
    let mut apply_scale = false;
    let mut export_csv = false;
    let count = app.active_doc().and_then(|d| d.measurements().ok()).map_or(0, |l| l.measurements.len());

    egui::Window::new("Measure Objects — Scale & Export")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(420.0)
        .show(ctx, |ui| {
            ui.label(format!("Current drawing scale: {}", app.measure_scale.ratio));
            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Calibration", |ui| {
                ui.horizontal(|ui| {
                    ui.label("1 inch on page =");
                    ui.add(egui::DragValue::new(&mut units_per_inch).range(0.01..=10000.0).speed(0.1));
                    ui.add(egui::TextEdit::singleline(&mut unit).desired_width(60.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Decimals:");
                    let mut p = precision as u32;
                    if ui.add(egui::DragValue::new(&mut p).range(0..=6)).changed() {
                        precision = p as u8;
                    }
                    for (preset_u, preset_val, lbl) in [("in", 1.0, "1:1 in"), ("mm", 25.4, "1:1 mm"), ("ft", 8.0, "1 in = 8 ft"), ("m", 1.0, "1 in = 1 m")] {
                        if ui.small_button(lbl).clicked() {
                            unit = preset_u.into();
                            units_per_inch = preset_val;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Document measurements recorded: {count}")).size(12.0));
            if let Some(st) = &status {
                ui.label(RichText::new(st).size(12.0).color(app.palette.accent));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply Scale").clicked() {
                    apply_scale = true;
                }
                if ui.add_enabled(count > 0, egui::Button::new("Export CSV…")).clicked() {
                    export_csv = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if apply_scale
        && let Ok(mut scale) = weave_engine::measure::Scale::new(units_per_inch.max(0.001) / 72.0, unit.trim(), precision)
    {
        scale.ratio = format!("1 in = {units_per_inch:.2} {}", unit.trim());
        app.measure_scale = scale.clone();
        if let Some(tab_idx) = app.active_tab
            && let Some(doc) = app.session.get(app.tabs[tab_idx].doc_id)
            && let Some(info) = doc.info.pages.get(app.tabs[tab_idx].current_page)
        {
            let doc_id = app.tabs[tab_idx].doc_id;
            let page = app.tabs[tab_idx].current_page;
            let bbox = [0.0, 0.0, f64::from(info.width), f64::from(info.height)];
            let name = scale.ratio.clone();
            let _ = app.apply_edit(doc_id, Edit::SetMeasurementScale { page, bbox, name, scale });
        }
        status = Some("Applied measurement scale.".into());
    }
    if export_csv && let Some(msg) = export_measurements_csv(app) {
        status = Some(msg);
    }
    if !close {
        app.modal = Some(ModalState::MeasureScale { units_per_inch, unit, precision, status });
    }
}

fn export_measurements_csv(app: &mut WeaveApp) -> Option<String> {
    let doc = app.active_doc()?;
    let listing = doc.measurements().ok()?;
    let dest = rfd::FileDialog::new().set_file_name("measurements.csv").add_filter("CSV", &["csv"]).save_file()?;
    let mut csv = String::from("Page,Label,Author,Value,Ratio\n");
    for m in &listing.measurements {
        let row = format!(
            "{},\"{}\",\"{}\",\"{}\",\"{}\"\n",
            m.page + 1,
            m.label.replace('"', "\"\""),
            m.author.replace('"', "\"\""),
            m.reading.label.replace('"', "\"\""),
            m.scale.ratio.replace('"', "\"\""),
        );
        csv.push_str(&row);
    }
    match write_atomic_file(&dest, csv.as_bytes()) {
        Ok(()) => Some(format!("Exported {} row(s) to {}", listing.measurements.len(), dest.display())),
        Err(e) => Some(format!("Export failed: {e}")),
    }
}

fn show_guided_actions_modal(
    app: &mut WeaveApp,
    ctx: &egui::Context,
    mut selected_idx: usize,
    mut custom_steps: Vec<Step>,
    mut add_step_idx: usize,
    log: Vec<String>,
    mut error: Option<String>,
) {
    let builtins = actions::builtin();
    let total_presets = builtins.len();
    let mut close = false;
    let mut run_current = false;
    let mut run_batch = false;

    egui::Window::new("Guided Actions Wizard")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(500.0)
        .show(ctx, |ui| {
            ui.label("Run automated multi-step workflows on this PDF or a batch of PDFs:");
            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Action", |ui| {
                for (i, act) in builtins.iter().enumerate() {
                    ui.radio_value(&mut selected_idx, i, format!("{} — {}", act.name, act.description));
                }
                ui.radio_value(&mut selected_idx, total_presets, "Custom Sequence…");
            });

            if selected_idx == total_presets {
                ui.add_space(4.0);
                sedge_kit::section_card(ui, "Custom Steps", |ui| {
                    let all_steps = Step::all();
                    let chosen_lbl = all_steps.get(add_step_idx).map_or("Step", Step::label);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("weave_action_step_pick")
                            .selected_text(chosen_lbl)
                            .show_ui(ui, |ui| {
                                for (i, s) in all_steps.iter().enumerate() {
                                    ui.selectable_value(&mut add_step_idx, i, s.label());
                                }
                            });
                        if ui.button("+ Add Step").clicked()
                            && let Some(s) = all_steps.get(add_step_idx)
                        {
                            custom_steps.push(s.clone());
                        }
                    });
                    let mut remove_idx = None;
                    for (i, s) in custom_steps.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}. {}", i + 1, s.label()));
                            if let Some(arg) = s.arg_mut() {
                                ui.add(egui::TextEdit::singleline(arg).hint_text("Parameter").desired_width(170.0));
                            }
                            if ui.small_button("×").clicked() {
                                remove_idx = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove_idx {
                        custom_steps.remove(i);
                    }
                });
            }

            if !log.is_empty() {
                ui.add_space(4.0);
                sedge_kit::section_card(ui, "Last Run Log", |ui| {
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for line in &log {
                            ui.label(RichText::new(line).size(12.0));
                        }
                    });
                });
            }
            if let Some(err) = &error {
                ui.label(RichText::new(err).color(Color32::RED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Run on Current PDF").clicked() {
                    run_current = true;
                }
                if ui.button("Batch Process Files…").clicked() {
                    run_batch = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    let action = if selected_idx < builtins.len() {
        builtins[selected_idx].clone()
    } else {
        actions::Action {
            name: "Custom Action".into(),
            description: "User-defined sequence".into(),
            steps: custom_steps.clone(),
            builtin: false,
        }
    };

    if run_current {
        if action.steps.is_empty() {
            error = Some("Add at least one step to the custom action.".into());
        } else if let Some(doc) = app.active_doc() {
            let doc_id = doc.id;
            let name = doc.name.clone();
            let bytes = doc.bytes.clone();
            app.start_job("Guided Action", move || {
                let res = actions::run_on(&action, &name, bytes, false, |_, _| {})?;
                Ok(JobKind::GuidedActionDoc {
                    doc_id,
                    bytes: res.bytes,
                    log: res.log,
                })
            });
            app.toast("Running guided action in background…", false);
        }
    } else if run_batch && !action.steps.is_empty() {
        start_guided_batch_job(app, action);
    }

    if !close {
        app.modal = Some(ModalState::GuidedActions {
            selected_idx,
            custom_steps,
            add_step_idx,
            log,
            error,
        });
    }
}

fn start_guided_batch_job(app: &mut WeaveApp, action: actions::Action) {
    let Some(files) = rfd::FileDialog::new().add_filter("PDFs", &["pdf"]).pick_files() else {
        return;
    };
    let Some(out_dir) = rfd::FileDialog::new().pick_folder() else {
        return;
    };
    app.start_job("Batch Guided Action", move || {
        let mut results = Vec::new();
        for path in files {
            let fname = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "doc.pdf".into());
            let r = match std::fs::read(&path) {
                Ok(b) => match actions::run_on(&action, &fname, Arc::new(b), false, |_, _| {}) {
                    Ok(res) => match write_atomic_file(&out_dir.join(&fname), &res.bytes) {
                        Ok(()) => Ok(res.log),
                        Err(e) => Err(e.to_string()),
                    },
                    Err(e) => Err(e),
                },
                Err(e) => Err(e.to_string()),
            };
            results.push((fname, r));
        }
        Ok(JobKind::GuidedActionBatch { out_dir, results })
    });
    app.toast("Batch guided action started…", false);
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SearchIndexPayload {
    pages: usize,
    terms: BTreeMap<String, Vec<usize>>,
}

pub fn read_search_index_stats(doc: &weave_engine::Document) -> Option<(usize, usize, usize)> {
    let att = doc.info.attachments.iter().find(|a| a.name == SEARCH_INDEX_KEY)?;
    let data = weave_render::attachment_data(&doc.bytes, doc.password.as_deref(), att).ok()?;
    let payload: SearchIndexPayload = serde_json::from_slice(&data).ok()?;
    Some((payload.pages, payload.terms.len(), data.len()))
}

struct SearchIndexState {
    query: String,
    stats: Option<(usize, usize, usize)>,
    hits: Vec<(usize, usize)>,
    folder_query: String,
    folder_hits: Vec<(PathBuf, String, Vec<usize>)>,
    status: Option<String>,
}

fn show_search_index_modal(app: &mut WeaveApp, ctx: &egui::Context, mut st: SearchIndexState) {
    let mut close = false;
    let mut build_index = false;
    let mut remove_index = false;
    let mut run_index_query = false;
    let mut search_folder = false;
    let mut jump_page = None;
    let mut open_file: Option<PathBuf> = None;
    let can_mod = app.active_doc().is_some_and(|d| d.allows_modification());

    egui::Window::new("Embedded Search Index & Multi-PDF Search")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(500.0)
        .min_width(460.0)
        .show(ctx, |ui| {
            sedge_kit::section_card(ui, "Embedded Full-Text Index (This PDF)", |ui| {
                if let Some((pages, terms, bytes)) = st.stats {
                    ui.label(format!("Index embedded: {pages} pages · {terms} unique words · {:.1} KB", bytes as f64 / 1024.0));
                } else {
                    ui.label(RichText::new("No embedded search index in this PDF yet.").color(app.palette.muted));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_mod, egui::Button::new("Build / Refresh Index")).clicked() {
                        build_index = true;
                    }
                    if st.stats.is_some() && ui.add_enabled(can_mod, egui::Button::new("Remove Index")).clicked() {
                        remove_index = true;
                    }
                });
                ui.horizontal(|ui| {
                    let te_w = (ui.available_width() - 116.0).max(180.0);
                    ui.add(egui::TextEdit::singleline(&mut st.query).hint_text("Instant word lookup in index…").desired_width(te_w));
                    let search_btn = egui::Button::new("Search Index")
                        .wrap_mode(egui::TextWrapMode::Extend)
                        .min_size(Vec2::new(104.0, 26.0));
                    if ui.add_enabled(st.stats.is_some() && !st.query.trim().is_empty(), search_btn).clicked() {
                        run_index_query = true;
                    }
                });
                for &(pg, cnt) in st.hits.iter().take(12) {
                    if ui.small_button(format!("Page {} ({cnt} matched term(s))", pg + 1)).clicked() {
                        jump_page = Some(pg);
                    }
                }
            });

            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Search Across a Folder of PDFs", |ui| {
                ui.horizontal(|ui| {
                    let te_w = (ui.available_width() - 168.0).max(160.0);
                    ui.add(egui::TextEdit::singleline(&mut st.folder_query).hint_text("Phrase to find across folder…").desired_width(te_w));
                    let folder_btn = egui::Button::new("Pick Folder & Search…")
                        .wrap_mode(egui::TextWrapMode::Extend)
                        .min_size(Vec2::new(156.0, 26.0));
                    if ui.add_enabled(!st.folder_query.trim().is_empty(), folder_btn).clicked() {
                        search_folder = true;
                    }
                });
                if !st.folder_hits.is_empty() {
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for (path, name, pgs) in &st.folder_hits {
                            let pages_str: Vec<String> = pgs.iter().take(6).map(|p| (p + 1).to_string()).collect();
                            if ui.small_button(format!("{name} (pages {})", pages_str.join(", "))).clicked() {
                                open_file = Some(path.clone());
                            }
                        }
                    });
                }
            });

            if let Some(msg) = &st.status {
                ui.label(RichText::new(msg).size(12.0).color(app.palette.accent));
            }
            ui.add_space(6.0);
            if ui.button("Close").clicked() {
                close = true;
            }
        });

    if let Some(pg) = jump_page
        && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
    {
        tab.current_page = pg;
        tab.scroll_to_page = Some(pg);
        return;
    }
    if let Some(p) = open_file {
        app.open_path(&p);
        return;
    }
    if build_index && let Some(msg) = build_embedded_search_index(app) {
        st.stats = app.active_doc().and_then(read_search_index_stats);
        st.status = Some(msg);
    }
    if remove_index && let Some(id) = app.active_doc_id() {
        let key = app
            .session
            .get(id)
            .and_then(|d| {
                d.info.attachments.iter().find_map(|a| {
                    if a.name == SEARCH_INDEX_KEY
                        && let weave_render::AttachmentSource::Document { ref key } = a.source
                    {
                        Some(key.clone())
                    } else {
                        None
                    }
                })
            });
        if let Some(key) = key
            && app.apply_edit(id, Edit::DeleteAttachment { key })
        {
            st.stats = None;
            st.hits.clear();
            st.status = Some("Removed embedded search index.".into());
        }
    }
    if run_index_query {
        st.hits = query_embedded_search_index(app, &st.query);
        st.status = Some(format!("Index matched {} page(s).", st.hits.len()));
    }
    if search_folder {
        start_folder_search_job(app, st.folder_query.clone());
        st.status = Some("Searching folder in background…".into());
    }
    if !close {
        app.modal = Some(ModalState::SearchIndex {
            query: st.query,
            stats: st.stats,
            hits: st.hits,
            folder_query: st.folder_query,
            folder_hits: st.folder_hits,
            status: st.status,
        });
    }
}

fn build_embedded_search_index(app: &mut WeaveApp) -> Option<String> {
    let doc_id = app.active_doc_id()?;
    let doc = app.session.get(doc_id)?;
    let words = doc.words();
    let pages = doc.info.pages.len();
    let existing_key = doc.info.attachments.iter().find_map(|a| {
        if a.name == SEARCH_INDEX_KEY
            && let weave_render::AttachmentSource::Document { ref key } = a.source
        {
            Some(key.clone())
        } else {
            None
        }
    });
    let mut terms: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for w in words {
        let norm = w.text.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if norm.len() >= 2 {
            terms.entry(norm).or_default().insert(w.page);
        }
    }
    let payload = SearchIndexPayload {
        pages,
        terms: terms.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect(),
    };
    let bytes = serde_json::to_vec(&payload).ok()?;
    let mut edits = Vec::new();
    if let Some(key) = existing_key {
        edits.push(Edit::DeleteAttachment { key });
    }
    edits.push(Edit::AddAttachment {
        name: SEARCH_INDEX_KEY.into(),
        bytes,
        description: Some("Weave full-text search index".into()),
        mime: Some("application/json".into()),
    });
    if app.apply_edit(doc_id, Edit::Batch { label: "Update embedded search index".into(), edits }) {
        Some(format!("Embedded index updated ({} unique terms).", payload.terms.len()))
    } else {
        Some("Could not embed search index.".into())
    }
}

fn query_embedded_search_index(app: &WeaveApp, query: &str) -> Vec<(usize, usize)> {
    let Some(doc) = app.active_doc() else { return Vec::new() };
    let Some(att) = doc.info.attachments.iter().find(|a| a.name == SEARCH_INDEX_KEY) else {
        return Vec::new();
    };
    let Ok(data) = weave_render::attachment_data(&doc.bytes, doc.password.as_deref(), att) else {
        return Vec::new();
    };
    let Ok(payload) = serde_json::from_slice::<SearchIndexPayload>(&data) else {
        return Vec::new();
    };
    let q_terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if q_terms.is_empty() {
        return Vec::new();
    }
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    for qt in &q_terms {
        for (term, pages) in &payload.terms {
            if term.contains(qt) {
                for &pg in pages {
                    *counts.entry(pg).or_insert(0) += 1;
                }
            }
        }
    }
    let mut res: Vec<(usize, usize)> = counts.into_iter().collect();
    res.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    res
}

fn start_folder_search_job(app: &mut WeaveApp, query: String) {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return;
    };
    app.start_job("Search Folder", move || {
        let mut pdfs = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
                    pdfs.push(p);
                }
            }
        }
        let needle = query.trim().to_lowercase();
        let mut hits = Vec::new();
        let scanned = pdfs.len();
        for path in pdfs {
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let mut renderer = weave_render::PageRenderer::new(Arc::new(bytes), Default::default());
            let mut pages = Vec::new();
            let total = renderer.page_count();
            for pg in 0..total {
                let res = renderer.render(weave_render::RenderRequest {
                    page: pg,
                    kind: weave_render::RequestKind::Text,
                    scale: 1.0,
                    ..Default::default()
                });
                if let Some(pt) = res.text
                    && pt.text_of(0..pt.glyphs.len()).to_lowercase().contains(&needle)
                {
                    pages.push(pg);
                }
            }
            if !pages.is_empty() {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                hits.push((path, name, pages));
            }
        }
        Ok(JobKind::FolderSearch { hits, scanned })
    });
}
