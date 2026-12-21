//! Full-canvas Page Organizer Grid for multi-select reordering, rotating, splitting, and extracting.

use egui::{CornerRadius, Margin, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;
use weave_engine::Edit;

use crate::render_cache::ThumbKey;
use crate::state::{DocTab, ModalState, SplitMode, WeaveApp};

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let assemble = doc.allows_assembly();
    let extract_ok = doc.allows_page_extraction();
    let page_count = doc.info.pages.len();
    let doc_gen = doc.edit_generation();
    let page_meta: Vec<(f32, f32, String)> = doc.info.pages.iter().map(|p| (p.width, p.height, p.label.clone())).collect();
    let p = app.palette;

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::same(14)))
        .show(ui, |ui| {
            show_toolbar(app, tab_idx, page_count, assemble, extract_ok, ui);
            ui.add_space(10.0);
            show_grid(app, tab_idx, doc_gen, &page_meta, assemble, ui);
        });
}

fn show_toolbar(app: &mut WeaveApp, tab_idx: usize, page_count: usize, assemble: bool, extract_ok: bool, ui: &mut Ui) {
    let p = app.palette;
    let doc_id = app.tabs[tab_idx].doc_id;
    let selected: Vec<usize> = app.tabs[tab_idx].selected_pages.iter().copied().collect();
    let has_sel = !selected.is_empty();

    sedge_kit::section_card(ui, "", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if ui.button(format!("{} Exit Grid", icons::ARROW_LEFT)).clicked() {
                app.tabs[tab_idx].view_mode = app.settings.default_view;
            }
            ui.separator();
            if ui.add_enabled(assemble, egui::Button::new(format!("{} Insert Blank", icons::FILE_PLUS))).clicked() {
                let at = selected.last().map_or(page_count, |p| p + 1);
                app.apply_edit(
                    doc_id,
                    Edit::InsertBlankPage {
                        at,
                        width: 612.0,
                        height: 792.0,
                    },
                );
            }
            if ui.add_enabled(assemble, egui::Button::new(format!("{} Insert PDF…", icons::FILE_ARROW_UP))).clicked() {
                crate::ribbon::insert_pages_from_file(app);
                return;
            }
            if ui.add_enabled(assemble && has_sel, egui::Button::new("Replace…")).clicked() {
                crate::ribbon::replace_pages_from_file(app);
                return;
            }
            if ui.button(format!("{} Merge Files…", icons::FILES)).clicked() {
                app.start_combine_modal();
                return;
            }
            if ui.add_enabled(assemble && has_sel, egui::Button::new(format!("{} Rotate CW", icons::ARROW_CLOCKWISE))).clicked() {
                app.apply_edit(
                    doc_id,
                    Edit::RotatePages {
                        pages: selected.clone(),
                        degrees: 90,
                    },
                );
            }
            if ui
                .add_enabled(assemble && has_sel, egui::Button::new(format!("{} Rotate CCW", icons::ARROW_COUNTER_CLOCKWISE)))
                .clicked()
            {
                app.apply_edit(
                    doc_id,
                    Edit::RotatePages {
                        pages: selected.clone(),
                        degrees: -90,
                    },
                );
            }
            if ui.add_enabled(assemble && has_sel, egui::Button::new("180°")).clicked() {
                app.apply_edit(
                    doc_id,
                    Edit::RotatePages {
                        pages: selected.clone(),
                        degrees: 180,
                    },
                );
            }
            if ui.add_enabled(assemble && has_sel && selected[0] > 0, egui::Button::new(format!("Move {}", icons::CARET_LEFT))).clicked() {
                let to = selected[0] - 1;
                app.apply_edit(doc_id, Edit::MovePages { pages: selected.clone(), to });
            }
            if ui
                .add_enabled(
                    assemble && has_sel && selected.last().is_some_and(|&p| p + 1 < page_count),
                    egui::Button::new(format!("Move {}", icons::CARET_RIGHT)),
                )
                .clicked()
                && let Some(&last) = selected.last()
            {
                app.apply_edit(
                    doc_id,
                    Edit::MovePages {
                        pages: selected.clone(),
                        to: last + 2,
                    },
                );
            }
            if ui.add_enabled(assemble && has_sel, egui::Button::new(format!("{} Duplicate", icons::COPY))).clicked() {
                let at = selected.last().map(|p| p + 1);
                app.apply_edit(
                    doc_id,
                    Edit::DuplicatePages {
                        pages: selected.clone(),
                        at,
                    },
                );
            }
            if ui.add_enabled(assemble && selected.len() >= 2, egui::Button::new("Reverse")).clicked() {
                app.apply_edit(doc_id, Edit::ReversePages { pages: selected.clone() });
            }
            if ui.add_enabled(extract_ok && has_sel, egui::Button::new(format!("{} Extract", icons::EXPORT))).clicked() {
                match app.session.extract(doc_id, &selected) {
                    Ok(bytes) => {
                        if let Ok(new_id) = app.session.open_new("Extracted.pdf", bytes) {
                            app.tabs.push(DocTab::new(new_id, &app.settings));
                            app.active_tab = Some(app.tabs.len() - 1);
                        }
                    }
                    Err(e) => app.toast(e.to_string(), true),
                }
            }
            if ui.add_enabled(extract_ok, egui::Button::new(format!("{} Split…", icons::SCISSORS))).clicked() {
                app.modal = Some(ModalState::Split {
                    mode: SplitMode::EveryN,
                    every_n: 1,
                    parts_n: 2,
                    custom_ranges: "1-2".into(),
                });
            }
            if ui
                .add_enabled(
                    assemble && has_sel && selected.len() < page_count,
                    egui::Button::new(format!("{} Delete", icons::TRASH)),
                )
                .clicked()
            {
                app.apply_edit(doc_id, Edit::DeletePages { pages: selected.clone() });
            }
            ui.separator();
            if ui.small_button("All").clicked() {
                app.tabs[tab_idx].selected_pages = (0..page_count).collect();
            }
            if ui.small_button("Odd").clicked() {
                app.tabs[tab_idx].selected_pages = (0..page_count).filter(|p| p % 2 == 0).collect();
            }
            if ui.small_button("Even").clicked() {
                app.tabs[tab_idx].selected_pages = (0..page_count).filter(|p| p % 2 == 1).collect();
            }
            if ui.small_button("Clear").clicked() {
                app.tabs[tab_idx].selected_pages.clear();
            }
            ui.label(RichText::new(format!("{} selected", selected.len())).size(12.0).color(p.muted));
        });
    });
}

fn show_grid(
    app: &mut WeaveApp,
    tab_idx: usize,
    doc_gen: u64,
    page_meta: &[(f32, f32, String)],
    assemble: bool,
    ui: &mut Ui,
) {
    let doc_id = app.tabs[tab_idx].doc_id;
    let p = app.palette;
    let avail_w = ui.available_width().max(300.0);
    let card_w = 174.0;
    let cols = ((avail_w / (card_w + 14.0)).floor() as usize).max(1);
    let mut pending_edit: Option<Edit> = None;
    let mut open_page: Option<usize> = None;
    let mut drop_target: Option<usize> = None;
    let drag_src = app.tabs[tab_idx].organizer_drag;

    egui::ScrollArea::vertical().id_salt("weave_org_grid").show(ui, |ui| {
        ui.set_max_width(avail_w);
        egui::Grid::new("weave_org_cells").spacing(Vec2::new(14.0, 14.0)).show(ui, |ui| {
            for (idx, (pw, ph, label)) in page_meta.iter().enumerate() {
                let selected = app.tabs[tab_idx].selected_pages.contains(&idx);
                let is_drop = drag_src.is_some() && drag_src != Some(idx) && ui.rect_contains_pointer(ui.cursor());
                let thumb_w = 148.0;
                let aspect = (ph / pw.max(1.0)).clamp(0.45, 1.8);
                let thumb_h = thumb_w * aspect;
                let scale = (thumb_w / pw.max(1.0)).clamp(0.12, 0.5);

                let frame = egui::Frame::new()
                    .fill(if selected { sedge_kit::mix(p.accent_bg, p.card_bg, 0.78) } else { p.card_bg })
                    .stroke(Stroke::new(if selected || is_drop { 2.0 } else { 1.0 }, if selected || is_drop { p.accent } else { p.line }))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10));
                let card_resp = frame.show(ui, |ui| {
                    ui.set_width(card_w - 20.0);
                    ui.vertical_centered(|ui| {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), Sense::click_and_drag());
                        if let Some(tex) = app.render_cache.request_thumb(
                            ThumbKey {
                                doc_id,
                                generation: doc_gen,
                                page: idx,
                            },
                            scale,
                        ) {
                            ui.painter().image(
                                tex.id(),
                                rect,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                egui::Color32::WHITE,
                            );
                        } else {
                            ui.painter().rect_filled(rect, CornerRadius::same(4), egui::Color32::WHITE);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("{}", idx + 1),
                                egui::FontId::proportional(16.0),
                                p.muted,
                            );
                        }
                        if assemble && resp.drag_started() {
                            app.tabs[tab_idx].organizer_drag = Some(idx);
                        }
                        if resp.hovered() && drag_src.is_some() {
                            drop_target = Some(idx);
                        }
                        if resp.double_clicked() {
                            open_page = Some(idx);
                        } else if resp.clicked() {
                            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                            let shift = ui.input(|i| i.modifiers.shift);
                            if ctrl {
                                if selected {
                                    app.tabs[tab_idx].selected_pages.remove(&idx);
                                } else {
                                    app.tabs[tab_idx].selected_pages.insert(idx);
                                }
                            } else if shift {
                                let anchor = app.tabs[tab_idx].current_page;
                                let (lo, hi) = (anchor.min(idx), anchor.max(idx));
                                for k in lo..=hi {
                                    app.tabs[tab_idx].selected_pages.insert(k);
                                }
                            } else {
                                app.tabs[tab_idx].selected_pages.clear();
                                app.tabs[tab_idx].selected_pages.insert(idx);
                            }
                            app.tabs[tab_idx].current_page = idx;
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if assemble && idx > 0 && ui.small_button(icons::CARET_LEFT).on_hover_text("Move earlier").clicked() {
                                pending_edit = Some(Edit::MovePages {
                                    pages: vec![idx],
                                    to: idx - 1,
                                });
                            }
                            ui.label(RichText::new(format!("Page {label}")).size(12.0).color(if selected { p.accent } else { p.fg }));
                            if assemble && idx + 1 < page_meta.len() && ui.small_button(icons::CARET_RIGHT).on_hover_text("Move later").clicked() {
                                pending_edit = Some(Edit::MovePages {
                                    pages: vec![idx],
                                    to: idx + 2,
                                });
                            }
                        });
                    });
                });
                let _ = card_resp;
                if idx % cols == cols - 1 {
                    ui.end_row();
                }
            }
        });
    });

    if let Some(src) = app.tabs[tab_idx].organizer_drag
        && ui.input(|i| i.pointer.any_released())
    {
        app.tabs[tab_idx].organizer_drag = None;
        if let Some(target) = drop_target
            && target != src
            && assemble
        {
            let to = if target > src { target + 1 } else { target };
            pending_edit = Some(Edit::MovePages { pages: vec![src], to });
        }
    }

    if let Some(p_idx) = open_page {
        app.tabs[tab_idx].current_page = p_idx;
        app.tabs[tab_idx].scroll_to_page = Some(p_idx);
        app.tabs[tab_idx].view_mode = app.settings.default_view;
    }
    if let Some(edit) = pending_edit {
        app.apply_edit(doc_id, edit);
    }
}
