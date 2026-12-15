//! Bottom status bar: document badges, page navigation, view modes, and zoom controls.

use egui::{Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;

use crate::settings::{ViewMode, ZoomMode};
use crate::state::{ModalState, WeaveApp};

const STATUS_H: f32 = 28.0;

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let Some(doc_id) = app.tabs.get(tab_idx).map(|t| t.doc_id) else { return };
    let Some(doc) = app.session.get(doc_id) else { return };
    let page_count = doc.info.pages.len();
    let cur_page = app.tabs[tab_idx].current_page.min(page_count.saturating_sub(1));
    let page_dims = doc
        .info
        .pages
        .get(cur_page)
        .map(|pg| format!("{:.1} × {:.1} in", pg.width / 72.0, pg.height / 72.0))
        .unwrap_or_default();
    let dirty = doc.dirty;
    let encrypted = doc.info.encrypted || doc.permissions().is_some();
    let sig_summary = app.active_signature_summary();
    let job_running = app.jobs.first().map(|j| j.label.clone());

    let p = app.palette;
    egui::Panel::bottom("weave_status_bar")
        .exact_size(STATUS_H)
        .frame(
            egui::Frame::new()
                .fill(p.header_bg)
                .inner_margin(Margin::symmetric(10, 2))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Left status badges
                if !page_dims.is_empty() {
                    ui.label(RichText::new(page_dims).size(11.5).color(p.muted));
                }
                let save_label = if dirty { "Edited" } else { "Saved" };
                ui.label(RichText::new(save_label).size(11.5).color(if dirty { p.accent } else { p.muted }));
                if encrypted
                    && ui
                        .add(egui::Button::new(RichText::new(format!("{} Protected", icons::LOCK)).size(11.5).color(p.muted)).frame(false))
                        .on_hover_text("View security settings")
                        .clicked()
                {
                    app.modal = Some(ModalState::Properties);
                }
                if let Some((total, valid, invalid)) = sig_summary {
                    let sig_text = if invalid > 0 {
                        format!("{} {invalid} invalid sig", icons::WARNING)
                    } else if valid == total {
                        format!("{} Signed", icons::SEAL_CHECK)
                    } else {
                        format!("{} {total} sig(s)", icons::SIGNATURE)
                    };
                    if ui
                        .add(egui::Button::new(RichText::new(sig_text).size(11.5).color(p.muted)).frame(false))
                        .clicked()
                    {
                        app.sidebar_open = true;
                        app.sidebar_tab = crate::settings::SidebarTab::Signatures;
                    }
                }
                if let Some(lbl) = job_running {
                    ui.spinner();
                    ui.label(RichText::new(lbl).size(11.5).color(p.accent));
                }

                // Center-ish page nav
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    show_zoom_controls(app, tab_idx, ui);
                    ui.separator();
                    show_view_mode_icons(app, tab_idx, ui);
                    ui.separator();
                    show_page_nav(app, tab_idx, page_count, ui);
                });
            });
        });
}

fn show_page_nav(app: &mut WeaveApp, tab_idx: usize, page_count: usize, ui: &mut Ui) {
    let tab = &mut app.tabs[tab_idx];
    let cur = tab.current_page;
    let last = page_count.saturating_sub(1);
    if sedge_kit::icon_button_sized(ui, icons::CARET_DOUBLE_RIGHT, "Last page", 14.0, cur < last, None).clicked() {
        tab.current_page = last;
        tab.scroll_to_page = Some(last);
    }
    if sedge_kit::icon_button_sized(ui, icons::CARET_RIGHT, "Next page", 14.0, cur < last, None).clicked() {
        tab.current_page = (cur + 1).min(last);
        tab.scroll_to_page = Some(tab.current_page);
    }
    ui.label(RichText::new(format!("/ {}", page_count.max(1))).size(11.5).color(app.palette.muted));
    let mut page_num = (cur + 1) as i32;
    let dv = ui.add(egui::DragValue::new(&mut page_num).range(1..=(page_count.max(1) as i32)).speed(0.2));
    if dv.changed() {
        let p = ((page_num - 1).max(0) as usize).min(last);
        tab.current_page = p;
        tab.scroll_to_page = Some(p);
    }
    if sedge_kit::icon_button_sized(ui, icons::CARET_LEFT, "Previous page", 14.0, cur > 0, None).clicked() {
        tab.current_page = cur.saturating_sub(1);
        tab.scroll_to_page = Some(tab.current_page);
    }
    if sedge_kit::icon_button_sized(ui, icons::CARET_DOUBLE_LEFT, "First page", 14.0, cur > 0, None).clicked() {
        tab.current_page = 0;
        tab.scroll_to_page = Some(0);
    }
}

fn show_view_mode_icons(app: &mut WeaveApp, tab_idx: usize, ui: &mut Ui) {
    let tab = &mut app.tabs[tab_idx];
    for (mode, icon, tip) in [
        (ViewMode::OrganizerGrid, icons::SQUARES_FOUR, "Page grid organizer"),
        (ViewMode::Facing, icons::BOOK_OPEN, "Facing pages"),
        (ViewMode::Continuous, icons::ROWS, "Continuous scroll"),
        (ViewMode::Single, icons::FILE, "Single page"),
    ] {
        let active = tab.view_mode == mode;
        let p = app.palette;
        let btn = egui::Button::new(RichText::new(icon).size(14.0).color(if active { p.accent } else { p.muted }))
            .fill(if active { sedge_kit::mix(p.accent_bg, p.header_bg, 0.75) } else { egui::Color32::TRANSPARENT })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(22.0, 20.0));
        if ui.add(btn).on_hover_text(tip).clicked() {
            tab.view_mode = mode;
        }
    }
}

fn show_zoom_controls(app: &mut WeaveApp, tab_idx: usize, ui: &mut Ui) {
    let tab = &mut app.tabs[tab_idx];
    let p = app.palette;
    let pct = (tab.zoom * 100.0).round() as u32;
    egui::ComboBox::from_id_salt("weave_zoom_preset")
        .selected_text(RichText::new(format!("{pct}%")).size(11.5))
        .width(62.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(matches!(tab.zoom_mode, ZoomMode::FitWidth), "Fit Width").clicked() {
                tab.zoom_mode = ZoomMode::FitWidth;
            }
            if ui.selectable_label(matches!(tab.zoom_mode, ZoomMode::FitPage), "Fit Page").clicked() {
                tab.zoom_mode = ZoomMode::FitPage;
            }
            ui.separator();
            for z in [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0] {
                if ui.selectable_label((tab.zoom - z).abs() < 0.02, format!("{}%", (z * 100.0) as u32)).clicked() {
                    tab.zoom_mode = ZoomMode::Custom(z);
                    tab.zoom = z;
                }
            }
        });
    if sedge_kit::icon_button_sized(ui, icons::PLUS, "Zoom in (Ctrl+=)", 13.0, tab.zoom < 4.0, None).clicked() {
        let next = (tab.zoom * 1.15).clamp(0.25, 4.0);
        tab.zoom_mode = ZoomMode::Custom(next);
        tab.zoom = next;
    }
    let mut z = tab.zoom;
    if zoom_slider(ui, &p, &mut z, 0.25..=4.0) {
        tab.zoom_mode = ZoomMode::Custom(z);
        tab.zoom = z;
    }
    if sedge_kit::icon_button_sized(ui, icons::MINUS, "Zoom out (Ctrl+-)", 13.0, tab.zoom > 0.25, None).clicked() {
        let next = (tab.zoom / 1.15).clamp(0.25, 4.0);
        tab.zoom_mode = ZoomMode::Custom(next);
        tab.zoom = next;
    }
    if ui
        .add(
            egui::Button::new(RichText::new(icons::ARROWS_OUT_LINE_HORIZONTAL).size(13.5).color(if matches!(tab.zoom_mode, ZoomMode::FitWidth) {
                p.accent
            } else {
                p.muted
            }))
            .frame(false),
        )
        .on_hover_text("Fit Width")
        .clicked()
    {
        tab.zoom_mode = ZoomMode::FitWidth;
    }
    if ui
        .add(
            egui::Button::new(RichText::new(icons::FRAME_CORNERS).size(13.5).color(if matches!(tab.zoom_mode, ZoomMode::FitPage) {
                p.accent
            } else {
                p.muted
            }))
            .frame(false),
        )
        .on_hover_text("Fit Page")
        .clicked()
    {
        tab.zoom_mode = ZoomMode::FitPage;
    }
}

fn zoom_slider(ui: &mut Ui, p: &sedge_kit::Palette, val: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(96.0, 20.0), Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let x0 = rect.left() + 6.0;
    let x1 = rect.right() - 6.0;
    let span = (x1 - x0).max(1.0);

    let mut changed = false;
    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let t = ((pos.x - x0) / span).clamp(0.0, 1.0);
        *val = min + t * (max - min);
        changed = true;
    }

    if ui.is_rect_visible(rect) {
        let t = ((*val - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
        let knob_x = x0 + t * span;
        let cy = rect.center().y;
        let track_rect = egui::Rect::from_min_max(egui::pos2(x0, cy - 2.0), egui::pos2(x1, cy + 2.0));
        let fill_rect = egui::Rect::from_min_max(egui::pos2(x0, cy - 2.0), egui::pos2(knob_x, cy + 2.0));
        ui.painter().rect_filled(track_rect, CornerRadius::same(2), sedge_kit::mix(p.header_bg, p.fg, 0.14));
        ui.painter().rect_filled(fill_rect, CornerRadius::same(2), p.accent_bg);

        let r = if resp.hovered() || resp.dragged() { 5.5 } else { 5.0 };
        let center = egui::pos2(knob_x, cy);
        ui.painter().circle_filled(center, r, p.fg);
        ui.painter().circle_stroke(center, r, Stroke::new(1.5, p.accent));
    }
    changed
}
