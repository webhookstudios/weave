//! Interactive PDF page canvas: scrolling, zooming, text selection, direct content editing,
//! form filling, QuickSign/digital signing, markup, shapes, redaction, and crop.

use std::sync::Arc;

use base64::Engine;
use egui::{Color32, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use weave_engine::measure::{Kind as MeasureKindEngine, NewMeasurement};
use weave_engine::{
    AddedContent, BoxSpec, Edit, FieldValue, LineEnding, Markup, NewAnnotation, NewField, PageBox, Shape, Style, text_box_at,
    typed_signature_shape,
};
use weave_forms::{Field, FieldKind};
use weave_render::{PageInfo, PageText};

use crate::render_cache::{PageKey, RenderCache, TextKey};
use crate::settings::{SignaturePayload, ViewMode, ZoomMode};
use crate::state::{
    ActiveTool, CanvasDrag, DocTab, EditTarget, InlineTextEdit, MeasureKind, ModalState, NewFieldKind, ShapeKind, TextSelection, WeaveApp,
};

struct PageDrawCtx<'a> {
    page: usize,
    info: &'a PageInfo,
    rect: Rect,
    zoom: f32,
}

#[derive(Default)]
struct CanvasOps {
    pending_edit: Option<Edit>,
    open_modal: Option<ModalState>,
    copy_text: Option<String>,
    toast: Option<(String, bool)>,
    jump_page: Option<usize>,
    new_tool: Option<ActiveTool>,
    select_newest_annot_on_page: Option<usize>,
}

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let pages_info = doc.info.pages.clone();
    if pages_info.is_empty() {
        return;
    }

    let p = app.palette;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::same(0)))
        .show(ui, |ui| {
            let avail = ui.available_size();
            handle_zoom_wheel(app, tab_idx, ui);
            let zoom = compute_zoom(&mut app.tabs[tab_idx], &pages_info, avail);
            let view_mode = app.tabs[tab_idx].view_mode;

            let mut ops = CanvasOps::default();
            match view_mode {
                ViewMode::Single => {
                    let cur = app.tabs[tab_idx].current_page.min(pages_info.len() - 1);
                    show_page_scroll(app, tab_idx, &[cur], &pages_info, zoom, &mut ops, ui);
                }
                ViewMode::Continuous => {
                    let indices: Vec<usize> = (0..pages_info.len()).collect();
                    show_page_scroll(app, tab_idx, &indices, &pages_info, zoom, &mut ops, ui);
                }
                ViewMode::Facing | ViewMode::Book => {
                    show_facing_scroll(app, tab_idx, &pages_info, zoom, view_mode == ViewMode::Book, &mut ops, ui);
                }
                ViewMode::OrganizerGrid => {}
            }
            apply_canvas_ops(app, tab_idx, ops, ui);
        });
}

fn handle_zoom_wheel(app: &mut WeaveApp, tab_idx: usize, ui: &Ui) {
    let (z_delta, ctrl_scroll) = ui.input(|i| {
        let ctrl = i.modifiers.ctrl || i.modifiers.command;
        let wheel = if ctrl {
            i.raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                    _ => None,
                })
                .sum::<f32>()
        } else {
            0.0
        };
        (i.zoom_delta(), wheel)
    });
    let tab = &mut app.tabs[tab_idx];
    if (z_delta - 1.0).abs() > 0.001 {
        let next = (tab.zoom * z_delta).clamp(0.25, 4.0);
        tab.zoom_mode = ZoomMode::Custom(next);
        tab.zoom = next;
    } else if ctrl_scroll.abs() > 0.01 {
        let factor = if ctrl_scroll > 0.0 { 1.08 } else { 1.0 / 1.08 };
        let next = (tab.zoom * factor).clamp(0.25, 4.0);
        tab.zoom_mode = ZoomMode::Custom(next);
        tab.zoom = next;
    }
}

fn compute_zoom(tab: &mut DocTab, pages: &[PageInfo], avail: Vec2) -> f32 {
    let pg = &pages[tab.current_page.min(pages.len() - 1)];
    let (pw, ph) = rotated_dims(pg, tab.view_rotation);
    let pad = 36.0;
    let factor = match tab.view_mode {
        ViewMode::Facing | ViewMode::Book => 2.0,
        _ => 1.0,
    };
    let z = match tab.zoom_mode {
        ZoomMode::Custom(z) => z,
        ZoomMode::FitWidth => ((avail.x - pad * 2.0).max(120.0) / (pw * factor)).clamp(0.25, 4.0),
        ZoomMode::FitPage => {
            let zx = (avail.x - pad * 2.0).max(120.0) / (pw * factor);
            let zy = (avail.y - pad * 2.0).max(120.0) / ph.max(1.0);
            zx.min(zy).clamp(0.25, 4.0)
        }
    };
    tab.zoom = z;
    z
}

fn rotated_dims(pg: &PageInfo, view_rot: i64) -> (f32, f32) {
    if view_rot.rem_euclid(180) == 90 {
        (pg.height.max(1.0), pg.width.max(1.0))
    } else {
        (pg.width.max(1.0), pg.height.max(1.0))
    }
}

fn show_page_scroll(
    app: &mut WeaveApp,
    tab_idx: usize,
    indices: &[usize],
    pages_info: &[PageInfo],
    zoom: f32,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let scroll_target = app.tabs[tab_idx].scroll_to_page.take();
    let doc_id = app.tabs[tab_idx].doc_id;
    let view_rot = app.tabs[tab_idx].view_rotation;
    let p = app.palette;

    let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let scroll = egui::ScrollArea::both()
        .id_salt(("weave_canvas", doc_id))
        .scroll(!ctrl_held);
    let out = scroll.show(ui, |ui| {
        let avail_w = ui.available_width();
        let viewport_rect = ui.clip_rect();
        let mut best_visible = None;
        let mut best_overlap = 0.0f32;

        ui.vertical(|ui| {
            ui.add_space(14.0);
            for &page in indices {
                let info = &pages_info[page];
                let (pw, ph) = rotated_dims(info, view_rot);
                let size = Vec2::new(pw * zoom, ph * zoom);
                let row_w = avail_w.max(size.x + 28.0);
                let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, size.y + 18.0), Sense::hover());
                let page_rect = Rect::from_center_size(row_rect.center(), size);

                if scroll_target == Some(page) {
                    ui.scroll_to_rect(row_rect, Some(egui::Align::TOP));
                }

                let overlap = page_rect.intersect(viewport_rect);
                if overlap.height() > best_overlap && overlap.width() > 0.0 {
                    best_overlap = overlap.height();
                    best_visible = Some(page);
                }

                if ui.is_rect_visible(page_rect.expand(120.0)) {
                    draw_single_page(app, tab_idx, page, page_rect, zoom, ops, ui);
                } else {
                    ui.painter().rect_filled(page_rect, CornerRadius::ZERO, p.card_bg);
                }
            }
            ui.add_space(18.0);
        });
        best_visible
    });
    if scroll_target.is_none()
        && let Some(vis) = out.inner
    {
        app.tabs[tab_idx].current_page = vis;
    }
}

fn show_facing_scroll(
    app: &mut WeaveApp,
    tab_idx: usize,
    pages_info: &[PageInfo],
    zoom: f32,
    book_cover: bool,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let scroll_target = app.tabs[tab_idx].scroll_to_page.take();
    let doc_id = app.tabs[tab_idx].doc_id;
    let view_rot = app.tabs[tab_idx].view_rotation;
    let mut spreads: Vec<Vec<usize>> = Vec::new();
    let mut i = 0;
    if book_cover && !pages_info.is_empty() {
        spreads.push(vec![0]);
        i = 1;
    }
    while i < pages_info.len() {
        if i + 1 < pages_info.len() {
            spreads.push(vec![i, i + 1]);
            i += 2;
        } else {
            spreads.push(vec![i]);
            i += 1;
        }
    }

    let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
    egui::ScrollArea::both()
        .id_salt(("weave_facing", doc_id))
        .scroll(!ctrl_held)
        .show(ui, |ui| {
        let avail_w = ui.available_width();
        ui.vertical(|ui| {
            ui.add_space(14.0);
            for pair in spreads {
                let total_w: f32 = pair.iter().map(|&p| rotated_dims(&pages_info[p], view_rot).0 * zoom).sum::<f32>() + 12.0;
                let max_h: f32 = pair.iter().map(|&p| rotated_dims(&pages_info[p], view_rot).1 * zoom).fold(100.0, f32::max);
                let row_w = avail_w.max(total_w + 28.0);
                let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, max_h + 18.0), Sense::hover());
                if scroll_target.is_some_and(|t| pair.contains(&t)) {
                    ui.scroll_to_rect(row_rect, Some(egui::Align::TOP));
                }
                let mut x = row_rect.center().x - total_w / 2.0;
                for page in pair {
                    let (pw, ph) = rotated_dims(&pages_info[page], view_rot);
                    let size = Vec2::new(pw * zoom, ph * zoom);
                    let rect = Rect::from_min_size(egui::pos2(x, row_rect.center().y - size.y / 2.0), size);
                    if ui.is_rect_visible(rect.expand(120.0)) {
                        draw_single_page(app, tab_idx, page, rect, zoom, ops, ui);
                    }
                    x += size.x + 12.0;
                }
            }
        });
    });
}

fn draw_single_page(
    app: &mut WeaveApp,
    tab_idx: usize,
    page: usize,
    rect: Rect,
    zoom: f32,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let doc_gen = doc.edit_generation();
    let info = doc.info.pages[page].clone();
    let p = app.palette;

    // Shadow & white sheet
    ui.painter().rect_filled(rect.translate(Vec2::new(2.0, 3.0)), CornerRadius::ZERO, Color32::from_black_alpha(36));
    ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::WHITE);

    let dpi_bucket = RenderCache::quantize_dpi(zoom * 72.0 * ui.ctx().pixels_per_point());
    let key = PageKey {
        doc_id,
        generation: doc_gen,
        page,
        dpi_bucket,
    };
    let tex_id = match app.render_cache.request_page(key) {
        Some(t) => Some(t.id()),
        None => app.render_cache.fallback_page(doc_id, doc_gen, page).map(egui::TextureHandle::id),
    };

    if let Some(id) = tex_id {
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else if let Some(err) = app.render_cache.page_error(doc_id, doc_gen, page) {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, err, egui::FontId::proportional(13.0), Color32::RED);
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("Rendering page {}…", page + 1),
            egui::FontId::proportional(13.0),
            p.muted,
        );
    }
    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, p.line), egui::StrokeKind::Outside);

    // Lazily fetch text layer if tool needs it or search hits exist on this page
    let needs_text = matches!(
        app.tool,
        ActiveTool::SelectText
            | ActiveTool::Highlight
            | ActiveTool::Underline
            | ActiveTool::Strikeout
            | ActiveTool::Squiggly
    ) || app.tabs[tab_idx].search_hits.iter().any(|h| h.page == page);
    let page_text = if needs_text {
        app.render_cache.request_text(TextKey {
            doc_id,
            generation: doc_gen,
            page,
        })
    } else {
        app.render_cache.get_text_cached(doc_id, doc_gen, page)
    };

    let pdx = PageDrawCtx {
        page,
        info: &info,
        rect,
        zoom,
    };
    draw_search_overlays(app, tab_idx, page, rect, zoom, page_text.as_deref(), ui);
    draw_selection_overlay(app, tab_idx, page, rect, zoom, page_text.as_deref(), ui);
    // The page-wide click area goes in first, so form fields, text blocks and
    // movable marks registered after it sit on top and get their own clicks.
    handle_page_input(app, tab_idx, &pdx, page_text.as_deref(), ops, ui);
    draw_form_overlays(app, tab_idx, page, &info, rect, ops, ui);
    draw_edit_overlays(app, tab_idx, &pdx, ops, ui);
    draw_movable_annots(app, tab_idx, &pdx, ops, ui);
}

fn draw_movable_annots(
    app: &mut WeaveApp,
    tab_idx: usize,
    pdx: &PageDrawCtx<'_>,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let interactive = matches!(
        app.tool,
        ActiveTool::SelectText
            | ActiveTool::QuickSign(_)
            | ActiveTool::FillMark(_)
            | ActiveTool::FillDate
            | ActiveTool::Stamp(_)
            | ActiveTool::EditContent
    );
    if !interactive {
        return;
    }
    let (page, info, rect, zoom) = (pdx.page, pdx.info, pdx.rect, pdx.zoom);
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    if !doc.allows_annotation() {
        return;
    }
    let items: Vec<(usize, [f64; 4])> = doc
        .info
        .annotations
        .iter()
        .filter(|a| {
            a.page == page
                && !a.grouped
                && matches!(
                    a.subtype.as_str(),
                    "Stamp" | "Ink" | "FreeText" | "Text" | "Square" | "Circle" | "Line" | "PolyLine" | "Polygon"
                )
        })
        .map(|a| (a.index, a.rect.map(f64::from)))
        .collect();

    let accent = app.palette.accent;
    for (idx, urect) in items {
        let sr = user_rect_to_screen(info, rect, urect);
        let hit = sr.expand(4.0);
        let selected = app.tabs[tab_idx].selected_annot == Some((page, idx));

        let resp = ui.interact(hit, ui.make_persistent_id(("mv_annot", doc_id, page, idx)), Sense::click_and_drag());
        if resp.hovered() && !resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            if !selected {
                ui.painter().rect_stroke(
                    sr,
                    CornerRadius::same(2),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 140)),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if resp.clicked() {
            app.tabs[tab_idx].selected_annot = Some((page, idx));
            app.tabs[tab_idx].text_selection = None;
        }
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            app.tabs[tab_idx].selected_annot = Some((page, idx));
            app.tabs[tab_idx].text_selection = None;
            app.tabs[tab_idx].drag_state = Some(CanvasDrag::MoveAnnot {
                page,
                index: idx,
                start_screen: [pos.x, pos.y],
                cur_screen: [pos.x, pos.y],
            });
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
            && let Some(CanvasDrag::MoveAnnot { page: dp, index: di, cur_screen, start_screen, .. }) = &mut app.tabs[tab_idx].drag_state
            && *dp == page
            && *di == idx
        {
            *cur_screen = [pos.x, pos.y];
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let preview = sr.translate(Vec2::new(pos.x - start_screen[0], pos.y - start_screen[1]));
            ui.painter().rect_stroke(preview, CornerRadius::same(2), Stroke::new(1.5, accent), egui::StrokeKind::Outside);
        }
        if resp.drag_stopped()
            && matches!(app.tabs[tab_idx].drag_state, Some(CanvasDrag::MoveAnnot { page: dp, index: di, .. }) if dp == page && di == idx)
            && let Some(CanvasDrag::MoveAnnot { start_screen, cur_screen, .. }) = app.tabs[tab_idx].drag_state.take()
        {
            let a = screen_to_user(info, rect, zoom, Pos2::new(start_screen[0], start_screen[1]));
            let b = screen_to_user(info, rect, zoom, Pos2::new(cur_screen[0], cur_screen[1]));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            if dx.abs() > 0.5 || dy.abs() > 0.5 {
                ops.pending_edit = Some(Edit::MoveAnnotation { page, index: idx, dx, dy });
            }
        }

        // After the move area, so the delete and resize handles win where they overlap it.
        if selected {
            draw_selected_annot_controls(app, tab_idx, doc_id, pdx, idx, urect, sr, ops, ui);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_selected_annot_controls(
    app: &mut WeaveApp,
    tab_idx: usize,
    doc_id: weave_engine::DocId,
    pdx: &PageDrawCtx<'_>,
    idx: usize,
    urect: [f64; 4],
    sr: Rect,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let (page, info, rect, zoom) = (pdx.page, pdx.info, pdx.rect, pdx.zoom);
    let accent = app.palette.accent;
    ui.painter().rect_stroke(sr, CornerRadius::same(2), Stroke::new(1.6, accent), egui::StrokeKind::Outside);

    let del_rect = Rect::from_center_size(Pos2::new(sr.right(), sr.top()), Vec2::splat(16.0));
    let del_resp = ui.interact(del_rect, ui.make_persistent_id(("del_annot", doc_id, page, idx)), Sense::click());
    ui.painter().circle_filled(del_rect.center(), 8.0, Color32::from_rgb(205, 52, 52));
    ui.painter().text(del_rect.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(12.0), Color32::WHITE);
    if del_resp.on_hover_text("Delete mark (Del)").clicked() {
        app.tabs[tab_idx].selected_annot = None;
        ops.pending_edit = Some(Edit::DeleteAnnotation { page, index: idx });
        return;
    }

    let handle_rect = Rect::from_center_size(sr.right_bottom(), Vec2::splat(11.0));
    let r_resp = ui.interact(handle_rect, ui.make_persistent_id(("rsz_annot", doc_id, page, idx)), Sense::drag());
    ui.painter().rect_filled(handle_rect, CornerRadius::same(2), accent);
    if r_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if r_resp.drag_started()
        && let Some(pos) = r_resp.interact_pointer_pos()
    {
        app.tabs[tab_idx].drag_state = Some(CanvasDrag::ResizeAnnot {
            page,
            index: idx,
            orig_rect: urect,
            start_screen: [pos.x, pos.y],
            cur_screen: [pos.x, pos.y],
        });
    }
    if r_resp.dragged()
        && let Some(pos) = r_resp.interact_pointer_pos()
        && let Some(CanvasDrag::ResizeAnnot { page: dp, index: di, cur_screen, .. }) = &mut app.tabs[tab_idx].drag_state
        && *dp == page
        && *di == idx
    {
        *cur_screen = [pos.x, pos.y];
        let preview = Rect::from_min_max(sr.left_top(), Pos2::new((pos.x).max(sr.left() + 14.0), (pos.y).max(sr.top() + 10.0)));
        ui.painter().rect_stroke(preview, CornerRadius::same(2), Stroke::new(1.5, accent), egui::StrokeKind::Outside);
    }
    if r_resp.drag_stopped()
        && matches!(app.tabs[tab_idx].drag_state, Some(CanvasDrag::ResizeAnnot { page: dp, index: di, .. }) if dp == page && di == idx)
        && let Some(CanvasDrag::ResizeAnnot { orig_rect, start_screen, cur_screen, .. }) = app.tabs[tab_idx].drag_state.take()
    {
        let a = screen_to_user(info, rect, zoom, Pos2::new(start_screen[0], start_screen[1]));
        let b = screen_to_user(info, rect, zoom, Pos2::new(cur_screen[0], cur_screen[1]));
        let min_x = orig_rect[0];
        let max_y = orig_rect[3];
        let new_x1 = (orig_rect[2] + (b[0] - a[0])).max(min_x + 18.0);
        let new_y0 = (orig_rect[1] + (b[1] - a[1])).min(max_y - 12.0);
        ops.pending_edit = Some(Edit::ResizeAnnotation {
            page,
            index: idx,
            rect: [min_x, new_y0, new_x1, max_y],
        });
    }
}

fn draw_search_overlays(
    app: &WeaveApp,
    tab_idx: usize,
    page: usize,
    rect: Rect,
    zoom: f32,
    pt: Option<&PageText>,
    ui: &Ui,
) {
    let Some(pt) = pt else { return };
    for (idx, hit) in app.tabs[tab_idx].search_hits.iter().enumerate() {
        if hit.page != page {
            continue;
        }
        let active = idx == app.tabs[tab_idx].active_hit;
        let fill = if active {
            Color32::from_rgba_unmultiplied(235, 160, 20, 110)
        } else {
            Color32::from_rgba_unmultiplied(245, 220, 40, 80)
        };
        for r in pt.line_rects(hit.glyph_range.clone()) {
            let sr = view_rect_to_screen(rect, zoom, r);
            ui.painter().rect_filled(sr, CornerRadius::same(2), fill);
        }
    }
}

fn draw_selection_overlay(
    app: &WeaveApp,
    tab_idx: usize,
    page: usize,
    rect: Rect,
    zoom: f32,
    pt: Option<&PageText>,
    ui: &Ui,
) {
    let Some(sel) = &app.tabs[tab_idx].text_selection else { return };
    if sel.page != page {
        return;
    }
    let Some(pt) = pt else { return };
    let (a, b) = (sel.start.min(sel.end), sel.start.max(sel.end));
    let ac = app.palette.accent_bg;
    let fill = Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 85);
    for r in pt.line_rects(a..b.saturating_add(1).min(pt.glyphs.len())) {
        let sr = view_rect_to_screen(rect, zoom, r);
        ui.painter().rect_filled(sr, CornerRadius::same(2), fill);
    }
}

fn draw_form_overlays(
    app: &mut WeaveApp,
    tab_idx: usize,
    page: usize,
    info: &PageInfo,
    rect: Rect,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    if !doc.allows_form_filling() && !app.tabs[tab_idx].highlight_fields {
        return;
    }
    let fields: Vec<Field> = doc.form.iter().cloned().collect();
    let can_fill = doc.allows_form_filling();
    let highlight = app.tabs[tab_idx].highlight_fields;

    for field in &fields {
        for (wi, widget) in field.widgets.iter().enumerate() {
            if widget.page != Some(page) || widget.hidden {
                continue;
            }
            let sr = user_rect_to_screen(info, rect, widget.rect);
            if highlight {
                ui.painter().rect_filled(sr, CornerRadius::same(2), Color32::from_rgba_unmultiplied(45, 115, 220, 26));
                ui.painter().rect_stroke(sr, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_unmultiplied(45, 115, 220, 120)), egui::StrokeKind::Inside);
            }
            if !can_fill || widget.read_only || app.tool != ActiveTool::SelectText {
                continue;
            }
            let resp = ui.interact(sr, ui.make_persistent_id(("field", &field.name, wi)), Sense::click());
            if resp.clicked() {
                app.tabs[tab_idx].selected_field = Some(field.name.clone());
                match field.kind {
                    FieldKind::CheckBox => {
                        let on = field.widget_on(wi);
                        ops.pending_edit = Some(Edit::SetFieldValue {
                            name: field.name.clone(),
                            value: FieldValue::Check(!on),
                        });
                    }
                    FieldKind::Radio => {
                        ops.pending_edit = Some(Edit::SetFieldValue {
                            name: field.name.clone(),
                            value: FieldValue::Widget(wi),
                        });
                    }
                    FieldKind::Text | FieldKind::Combo | FieldKind::List => {
                        let cur = field.display_value();
                        app.tabs[tab_idx].active_form_field = Some((field.name.clone(), cur));
                    }
                    FieldKind::Signature => {
                        ops.open_modal = Some(ModalState::DigitalSign {
                            mode: crate::state::SignMode::Normal,
                            page,
                            rect: Some(widget.rect),
                            selected_sig: app.settings.saved_signatures.first().map(|s| s.id),
                            quick_text: app.settings.author_name.clone(),
                            lock_into_page: app.settings.lock_fill_sign_on_save,
                            p12_path: String::new(),
                            password: String::new(),
                            reason: "Approval".into(),
                            location: String::new(),
                            contact: String::new(),
                            certify: None,
                            visible: true,
                            error: None,
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    if let Some((fname, mut draft)) = app.tabs[tab_idx].active_form_field.clone()
        && let Some(field) = fields.iter().find(|f| f.name == fname)
        && let Some(widget) = field.widgets.iter().find(|w| w.page == Some(page))
    {
        let sr = user_rect_to_screen(info, rect, widget.rect);
        let area = egui::Area::new(ui.make_persistent_id(("form_edit", &fname)))
            .fixed_pos(sr.min)
            .order(egui::Order::Foreground);
        let mut commit = false;
        let mut cancel = false;
        area.show(ui.ctx(), |ui| {
            let resp = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(sr.width().max(90.0)));
            resp.request_focus();
            if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                commit = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
        });
        if cancel {
            app.tabs[tab_idx].active_form_field = None;
        } else if commit {
            ops.pending_edit = Some(Edit::SetFieldValue {
                name: fname,
                value: FieldValue::Text(draft),
            });
            app.tabs[tab_idx].active_form_field = None;
        } else {
            app.tabs[tab_idx].active_form_field = Some((fname, draft));
        }
    }
}

fn draw_edit_overlays(
    app: &mut WeaveApp,
    tab_idx: usize,
    pdx: &PageDrawCtx<'_>,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let (page, info, rect, zoom) = (pdx.page, pdx.info, pdx.rect, pdx.zoom);
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    if app.tool == ActiveTool::EditContent {
        let blocks = doc.text_blocks(page);
        let accent = app.palette.accent;
        for (bi, blk) in blocks.iter().enumerate() {
            let sr = user_rect_to_screen(info, rect, blk.rect);
            let resp = ui.interact(sr, ui.make_persistent_id(("txt_blk", page, bi)), Sense::click());
            let stroke = if resp.hovered() {
                Stroke::new(1.5, accent)
            } else {
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 120))
            };
            ui.painter().rect_stroke(sr, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            if resp.clicked() {
                app.tabs[tab_idx].editing = Some(InlineTextEdit {
                    target: EditTarget::Block { page, block: bi },
                    text: blk.editor_text.clone(),
                    rect_view: [sr.min.x, sr.min.y, sr.max.x, sr.max.y],
                });
            }
        }
        let added_items: Vec<_> = doc.added().iter().enumerate().filter(|(_, a)| a.page == page).collect();
        for (ai, item) in added_items {
            let r = match &item.content {
                AddedContent::Text(t) => t.rect,
                AddedContent::Image(im) => im.rect,
            };
            let sr = display_rect_to_screen(info, rect, zoom, r);
            let resp = ui.interact(sr, ui.make_persistent_id(("added_item", page, ai)), Sense::click());
            let selected = app.tabs[tab_idx].selected_added == Some((page, ai));
            ui.painter().rect_stroke(
                sr,
                CornerRadius::same(2),
                Stroke::new(if selected { 1.8 } else { 1.0 }, accent),
                egui::StrokeKind::Inside,
            );
            if resp.clicked() {
                app.tabs[tab_idx].selected_added = Some((page, ai));
                if let AddedContent::Text(t) = &item.content {
                    app.tabs[tab_idx].editing = Some(InlineTextEdit {
                        target: EditTarget::AddedText { page, index: ai },
                        text: t.text.clone(),
                        rect_view: [sr.min.x, sr.min.y, sr.max.x, sr.max.y],
                    });
                }
            }
        }
    }

    if let Some(mut ed) = app.tabs[tab_idx].editing.clone() {
        let on_page = match ed.target {
            EditTarget::Block { page: p, .. } | EditTarget::AddedText { page: p, .. } => p == page,
        };
        if on_page {
            let area = egui::Area::new(ui.make_persistent_id(("inline_edit", page)))
                .fixed_pos(Pos2::new(ed.rect_view[0], ed.rect_view[1]))
                .order(egui::Order::Foreground);
            let mut done = false;
            let mut cancel = false;
            area.show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(app.palette.popover_bg)
                    .stroke(Stroke::new(1.5, app.palette.accent))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let w = (ed.rect_view[2] - ed.rect_view[0]).clamp(180.0, 520.0);
                        ui.add(egui::TextEdit::multiline(&mut ed.text).desired_width(w).desired_rows(3));
                        ui.horizontal(|ui| {
                            if sedge_kit::suggested_button(ui, "Apply").clicked() {
                                done = true;
                            }
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
            });
            if cancel {
                app.tabs[tab_idx].editing = None;
            } else if done {
                match ed.target {
                    EditTarget::Block { page: p, block } => {
                        ops.pending_edit = Some(Edit::EditTextBlock {
                            page: p,
                            block,
                            text: ed.text,
                            style: Default::default(),
                        });
                    }
                    EditTarget::AddedText { page: p, index } => {
                        if let Some(AddedContent::Text(mut t)) = doc
                            .added()
                            .iter()
                            .filter(|a| a.page == p)
                            .nth(index)
                            .map(|a| a.content.clone())
                        {
                            t.text = ed.text;
                            ops.pending_edit = Some(Edit::UpdateContent {
                                page: p,
                                index,
                                content: AddedContent::Text(t),
                            });
                        }
                    }
                }
                app.tabs[tab_idx].editing = None;
            } else {
                app.tabs[tab_idx].editing = Some(ed);
            }
        }
    }
}

fn handle_page_input(
    app: &mut WeaveApp,
    tab_idx: usize,
    pdx: &PageDrawCtx<'_>,
    pt: Option<&PageText>,
    ops: &mut CanvasOps,
    ui: &mut Ui,
) {
    let (page, info, rect, zoom) = (pdx.page, pdx.info, pdx.rect, pdx.zoom);
    if app.tool == ActiveTool::Hand || app.tabs[tab_idx].editing.is_some() {
        return;
    }
    let resp = ui.interact(rect, ui.make_persistent_id(("page_canvas", page)), Sense::click_and_drag());
    let author = app.settings.author_name.clone();
    let color = app.markup_color.map(f64::from);

    // Draw live drag preview
    if let Some(drag) = &app.tabs[tab_idx].drag_state {
        match drag {
            CanvasDrag::Box { page: dp, start, end } if *dp == page => {
                let r = Rect::from_two_pos(Pos2::new(start[0], start[1]), Pos2::new(end[0], end[1]));
                let col = if app.tool == ActiveTool::RedactMark {
                    Color32::from_rgb(220, 45, 45)
                } else {
                    app.palette.accent
                };
                ui.painter().rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40));
                ui.painter().rect_stroke(r, CornerRadius::same(2), Stroke::new(1.5, col), egui::StrokeKind::Inside);
            }
            CanvasDrag::Ink { page: dp, points } if *dp == page => {
                let pts: Vec<Pos2> = points.iter().map(|p| Pos2::new(p[0], p[1])).collect();
                if pts.len() >= 2 {
                    ui.painter().line(pts, Stroke::new(app.stroke_width as f32 * zoom, Color32::from_rgb((app.markup_color[0] * 255.0) as u8, (app.markup_color[1] * 255.0) as u8, (app.markup_color[2] * 255.0) as u8)));
                }
            }
            _ => {}
        }
    }

    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        app.tabs[tab_idx].current_page = page;
        let user_pt = screen_to_user(info, rect, zoom, pos);
        match app.tool {
            ActiveTool::StickyNote => {
                ops.open_modal = Some(ModalState::StickyNoteInput {
                    page,
                    at_user: user_pt,
                    text: String::new(),
                });
            }
            ActiveTool::TypeText | ActiveTool::AddTextBox => {
                ops.open_modal = Some(ModalState::TypeTextInput {
                    page,
                    at_user: user_pt,
                    is_box: app.tool == ActiveTool::AddTextBox,
                    text: String::new(),
                    font_size: app.text_size,
                });
            }
            ActiveTool::Callout => {
                let shape = Shape::Callout {
                    rect: [user_pt[0] + 40.0, user_pt[1] + 24.0, user_pt[0] + 190.0, user_pt[1] + 72.0],
                    knee: [user_pt[0] + 24.0, user_pt[1] + 48.0],
                    point: user_pt,
                    font_size: 11.0,
                    ending: LineEnding::OpenArrow,
                };
                let style = Style::default_for(&shape);
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: "Note".into(),
                    author: author.clone(),
                }));
            }
            ActiveTool::Stamp(kind) => {
                let (sw, sh) = kind.size();
                let r = [user_pt[0] - sw * 0.5, user_pt[1] - sh * 0.5, user_pt[0] + sw * 0.5, user_pt[1] + sh * 0.5];
                let shape = Shape::Stamp {
                    rect: r,
                    stamp: kind,
                    by: Some(app.session.stamp_by_line(&author)),
                };
                let style = Style::default_for(&shape);
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: String::new(),
                    author: author.clone(),
                }));
            }
            ActiveTool::FillMark(mark) => {
                let rect = mark.rect_at(user_pt, info.rotation.into());
                let shape = Shape::Mark { rect, mark };
                let style = Style::default_for(&shape);
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: String::new(),
                    author: author.clone(),
                }));
            }
            ActiveTool::FillDate => {
                let date_text = app.session.today_text(None, None).unwrap_or_else(|_| "2026-12-14".into());
                let rect = weave_engine::text_box_at(info.rotation.into(), user_pt, 96.0, 18.0)
                    .unwrap_or([user_pt[0], user_pt[1] - 18.0, user_pt[0] + 96.0, user_pt[1]]);
                let shape = Shape::Typewriter {
                    rect,
                    font_size: app.text_size,
                };
                let style = Style::default_for(&shape);
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: date_text,
                    author: author.clone(),
                }));
            }
            ActiveTool::QuickSign(sig_id) => {
                place_quicksign(app, page, info, user_pt, sig_id, ops);
            }
            _ => {
                app.tabs[tab_idx].text_selection = None;
            }
        }
    }

    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        app.tabs[tab_idx].current_page = page;
        if matches!(
            app.tool,
            ActiveTool::SelectText | ActiveTool::Highlight | ActiveTool::Underline | ActiveTool::Strikeout | ActiveTool::Squiggly
        ) {
            if let Some(pt) = pt
                && let Some(idx) = nearest_glyph(pt, screen_to_view(rect, zoom, pos))
            {
                app.tabs[tab_idx].drag_state = Some(CanvasDrag::SelectText { page, anchor: idx });
                app.tabs[tab_idx].text_selection = Some(TextSelection {
                    page,
                    start: idx,
                    end: idx,
                });
            }
        } else if app.tool == ActiveTool::Ink {
            app.tabs[tab_idx].drag_state = Some(CanvasDrag::Ink {
                page,
                points: vec![[pos.x, pos.y]],
            });
        } else if is_box_drag_tool(app.tool) {
            app.tabs[tab_idx].drag_state = Some(CanvasDrag::Box {
                page,
                start: [pos.x, pos.y],
                end: [pos.x, pos.y],
            });
        }
    }

    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        match &mut app.tabs[tab_idx].drag_state {
            Some(CanvasDrag::SelectText { page: dp, anchor }) if *dp == page => {
                if let Some(pt) = pt
                    && let Some(idx) = nearest_glyph(pt, screen_to_view(rect, zoom, pos))
                {
                    app.tabs[tab_idx].text_selection = Some(TextSelection {
                        page,
                        start: *anchor,
                        end: idx,
                    });
                }
            }
            Some(CanvasDrag::Ink { page: dp, points }) if *dp == page => {
                points.push([pos.x, pos.y]);
            }
            Some(CanvasDrag::Box { page: dp, end, .. }) if *dp == page => {
                *end = [pos.x, pos.y];
            }
            _ => {}
        }
    }

    if resp.drag_stopped() {
        let drag = app.tabs[tab_idx].drag_state.take();
        finish_drag(app, tab_idx, page, info, rect, zoom, pt, drag, ops);
    }

    resp.context_menu(|ui| {
        if let Some(sel) = app.tabs[tab_idx].text_selection.clone()
            && sel.page == page
            && let Some(pt) = pt
        {
            let range = sel.start.min(sel.end)..(sel.start.max(sel.end) + 1).min(pt.glyphs.len());
            if ui.button("Copy Text").clicked() {
                ops.copy_text = Some(pt.text_of(range.clone()));
                ui.close();
            }
            for (kind, lbl) in [
                (Markup::Highlight, "Highlight"),
                (Markup::Underline, "Underline"),
                (Markup::StrikeOut, "Strikethrough"),
            ] {
                if ui.button(lbl).clicked() {
                    let quads = selection_quads(info, pt, range.clone());
                    if !quads.is_empty() {
                        let shape = Shape::TextMarkup { kind, quads };
                        let style = Style::default_for(&shape);
                        ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                            page,
                            shape,
                            style,
                            contents: String::new(),
                            author: author.clone(),
                        }));
                    }
                    ui.close();
                }
            }
            if ui.button("Mark for Redaction").clicked() {
                let quads = selection_quads(info, pt, range);
                if !quads.is_empty() {
                    let shape = Shape::Redact {
                        quads,
                        overlay: String::new(),
                        look: Default::default(),
                    };
                    let style = Style::default_for(&shape);
                    ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                        page,
                        shape,
                        style,
                        contents: String::new(),
                        author: author.clone(),
                    }));
                }
                ui.close();
            }
            ui.separator();
        }
        if ui.button("Rotate Page 90° CW").clicked() {
            ops.pending_edit = Some(Edit::RotatePages {
                pages: vec![page],
                degrees: 90,
            });
            ui.close();
        }
        if ui.button("Fit Page Width").clicked() {
            app.tabs[tab_idx].zoom_mode = ZoomMode::FitWidth;
            ui.close();
        }
        let _ = color;
    });
}

fn is_box_drag_tool(tool: ActiveTool) -> bool {
    matches!(
        tool,
        ActiveTool::Shape(_)
            | ActiveTool::RedactMark
            | ActiveTool::Whiteout
            | ActiveTool::AddLink
            | ActiveTool::CreateField(_)
            | ActiveTool::DigitalSignArea
            | ActiveTool::CropBox
            | ActiveTool::Measure(_)
    )
}

#[allow(clippy::too_many_arguments)]
fn finish_drag(
    app: &mut WeaveApp,
    tab_idx: usize,
    page: usize,
    info: &PageInfo,
    rect: Rect,
    zoom: f32,
    pt: Option<&PageText>,
    drag: Option<CanvasDrag>,
    ops: &mut CanvasOps,
) {
    let Some(drag) = drag else { return };
    let author = app.settings.author_name.clone();
    let color = app.markup_color.map(f64::from);

    match drag {
        CanvasDrag::SelectText { .. } => {
            let kind = match app.tool {
                ActiveTool::Highlight => Some(Markup::Highlight),
                ActiveTool::Underline => Some(Markup::Underline),
                ActiveTool::Strikeout => Some(Markup::StrikeOut),
                ActiveTool::Squiggly => Some(Markup::Squiggly),
                _ => None,
            };
            if let (Some(kind), Some(sel), Some(pt)) = (kind, &app.tabs[tab_idx].text_selection, pt) {
                let range = sel.start.min(sel.end)..(sel.start.max(sel.end) + 1).min(pt.glyphs.len());
                let quads = selection_quads(info, pt, range);
                if !quads.is_empty() {
                    let shape = Shape::TextMarkup { kind, quads };
                    let mut style = Style::default_for(&shape);
                    if kind == Markup::Highlight {
                        style.color = color;
                    }
                    ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                        page,
                        shape,
                        style,
                        contents: String::new(),
                        author,
                    }));
                }
                app.tabs[tab_idx].text_selection = None;
            }
        }
        CanvasDrag::Ink { points, .. } => {
            if points.len() >= 2 {
                let stroke: Vec<[f64; 2]> = points.iter().map(|p| screen_to_user(info, rect, zoom, Pos2::new(p[0], p[1]))).collect();
                let shape = Shape::Ink { strokes: vec![stroke] };
                let mut style = Style::default_for(&shape);
                style.color = color;
                style.width = app.stroke_width;
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: String::new(),
                    author,
                }));
            }
        }
        CanvasDrag::Box { start, end, .. } => {
            if (end[0] - start[0]).abs() < 4.0 && (end[1] - start[1]).abs() < 4.0 {
                return;
            }
            let p0 = screen_to_user(info, rect, zoom, Pos2::new(start[0], start[1]));
            let p1 = screen_to_user(info, rect, zoom, Pos2::new(end[0], end[1]));
            let r = [p0[0].min(p1[0]), p0[1].min(p1[1]), p0[0].max(p1[0]), p0[1].max(p1[1])];
            commit_box_tool(app, page, p0, p1, r, ops);
        }
        CanvasDrag::MoveAnnot { .. } | CanvasDrag::ResizeAnnot { .. } => {}
    }
}

fn commit_box_tool(app: &WeaveApp, page: usize, p0: [f64; 2], p1: [f64; 2], r: [f64; 4], ops: &mut CanvasOps) {
    let author = app.settings.author_name.clone();
    let color = app.markup_color.map(f64::from);
    match app.tool {
        ActiveTool::Shape(kind) => {
            let shape = match kind {
                ShapeKind::Rectangle => Shape::Rectangle { rect: r },
                ShapeKind::Oval => Shape::Oval { rect: r },
                ShapeKind::Line => Shape::Line {
                    from: p0,
                    to: p1,
                    start: LineEnding::None,
                    end: LineEnding::None,
                },
                ShapeKind::Arrow => Shape::Line {
                    from: p0,
                    to: p1,
                    start: LineEnding::None,
                    end: LineEnding::OpenArrow,
                },
                ShapeKind::Cloud => Shape::Polygon {
                    vertices: vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]],
                    cloud: true,
                },
            };
            let mut style = Style::default_for(&shape);
            style.color = color;
            style.width = app.stroke_width;
            ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                page,
                shape,
                style,
                contents: String::new(),
                author,
            }));
        }
        ActiveTool::RedactMark => {
            let shape = Shape::Redact {
                quads: vec![weave_engine::rect_quad(r)],
                overlay: String::new(),
                look: Default::default(),
            };
            let style = Style::default_for(&shape);
            ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                page,
                shape,
                style,
                contents: String::new(),
                author,
            }));
        }
        ActiveTool::Whiteout => {
            let shape = Shape::Rectangle { rect: r };
            let mut style = Style::default_for(&shape);
            style.color = [1.0, 1.0, 1.0];
            style.fill = Some([1.0, 1.0, 1.0]);
            ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                page,
                shape,
                style,
                contents: String::new(),
                author,
            }));
        }
        ActiveTool::AddLink => {
            ops.open_modal = Some(ModalState::LinkInput {
                page,
                rect_user: r,
                url: "https://".into(),
                dest_page: 1,
                is_url: true,
            });
        }
        ActiveTool::CreateField(fk) => {
            let kind = match fk {
                NewFieldKind::Text => NewField::Text { multiline: false },
                NewFieldKind::Date => NewField::Date,
                NewFieldKind::CheckBox => NewField::CheckBox,
                NewFieldKind::Radio => NewField::Radio {
                    group: None,
                    export: "Choice1".into(),
                },
                NewFieldKind::Combo => NewField::Combo {
                    options: vec!["Option 1".into(), "Option 2".into()],
                    editable: false,
                },
                NewFieldKind::List => NewField::List {
                    options: vec!["Item 1".into(), "Item 2".into()],
                    multi: false,
                },
                NewFieldKind::Button => NewField::Button {
                    caption: "Submit".into(),
                },
                NewFieldKind::Image => NewField::Image,
                NewFieldKind::Signature => NewField::Signature,
            };
            ops.pending_edit = Some(Edit::AddField {
                page,
                rect: r,
                kind,
                name: None,
            });
        }
        ActiveTool::DigitalSignArea => {
            ops.open_modal = Some(ModalState::DigitalSign {
                mode: crate::state::SignMode::Certificate,
                page,
                rect: Some(r),
                selected_sig: app.settings.saved_signatures.first().map(|s| s.id),
                quick_text: app.settings.author_name.clone(),
                lock_into_page: app.settings.lock_fill_sign_on_save,
                p12_path: String::new(),
                password: String::new(),
                reason: "Approval".into(),
                location: String::new(),
                contact: String::new(),
                certify: None,
                visible: true,
                error: None,
            });
        }
        ActiveTool::CropBox => {
            ops.pending_edit = Some(Edit::SetPageBox {
                pages: vec![page],
                which: PageBox::Crop,
                spec: BoxSpec::Rect(r),
            });
        }
        ActiveTool::Measure(mk) => {
            let (kind, pts) = match mk {
                MeasureKind::Distance => (MeasureKindEngine::Distance, vec![p0, p1]),
                MeasureKind::Perimeter => (MeasureKindEngine::Perimeter, vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]]),
                MeasureKind::Area => (MeasureKindEngine::Area, vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]]),
            };
            let style = Style {
                color,
                width: 1.5,
                ..Style::default()
            };
            ops.pending_edit = Some(Edit::AddMeasurement(NewMeasurement {
                page,
                kind,
                points: pts,
                scale: app.measure_scale.clone(),
                style,
                label: String::new(),
                author,
            }));
        }
        _ => {}
    }
}

fn place_quicksign(app: &WeaveApp, page: usize, info: &PageInfo, user_pt: [f64; 2], sig_id: u64, ops: &mut CanvasOps) {
    let Some(sig) = app.saved_signature(sig_id) else {
        ops.toast = Some(("Signature no longer exists".into(), true));
        return;
    };
    let author = app.settings.author_name.clone();
    match &sig.payload {
        SignaturePayload::Typed { text, color } => {
            if let Some(shape) = typed_signature_shape(user_pt, text, 28.0, i64::from(info.rotation)) {
                let mut style = Style::default_for(&shape);
                style.color = color.map(f64::from);
                ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                    page,
                    shape,
                    style,
                    contents: String::new(),
                    author,
                }));
            }
        }
        SignaturePayload::Drawn { strokes, color } => {
            let mapped: Vec<Vec<[f64; 2]>> = strokes
                .iter()
                .map(|st| {
                    st.iter()
                        .map(|p| [user_pt[0] + f64::from(p[0]) * 140.0, user_pt[1] + f64::from(0.5 - p[1]) * 56.0])
                        .collect()
                })
                .collect();
            let shape = Shape::Signature { strokes: mapped };
            let mut style = Style::default_for(&shape);
            style.color = color.map(f64::from);
            ops.pending_edit = Some(Edit::AddAnnotation(NewAnnotation {
                page,
                shape,
                style,
                contents: String::new(),
                author,
            }));
        }
        SignaturePayload::Image { png_base64, width, height } => {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(png_base64) {
                if let Ok(sig_img) = weave_engine::SignatureImage::from_bytes(&bytes)
                    && let Some(edit) = sig_img.edit(page, info, user_pt, sig.is_initials, &author)
                {
                    ops.pending_edit = Some(edit);
                } else {
                    let aspect = (*height as f64 / (*width).max(1) as f64).clamp(0.15, 2.0);
                    let w = 140.0;
                    let h = w * aspect;
                    let rect = [user_pt[0], user_pt[1] - h * 0.5, user_pt[0] + w, user_pt[1] + h * 0.5];
                    let file = weave_engine::MarkFile {
                        name: "signature.png".into(),
                        bytes: Arc::new(bytes),
                        page: 0,
                    };
                    ops.pending_edit = Some(Edit::AddCustomStamp {
                        page,
                        rect,
                        name: if sig.is_initials { "Initials" } else { "Signature" }.into(),
                        file,
                        author,
                        line: None,
                    });
                }
            }
        }
    }
    if ops.pending_edit.is_some() {
        ops.new_tool = Some(ActiveTool::SelectText);
        ops.select_newest_annot_on_page = Some(page);
        ops.toast = Some(("Signature placed — drag to reposition, or Save to lock in".into(), false));
    }
    let _ = text_box_at;
}

fn apply_canvas_ops(app: &mut WeaveApp, tab_idx: usize, ops: CanvasOps, ui: &Ui) {
    let doc_id = app.tabs[tab_idx].doc_id;
    if let Some(txt) = ops.copy_text {
        ui.ctx().copy_text(txt);
        app.toast("Copied selected text", false);
    }
    if let Some(edit) = ops.pending_edit
        && app.apply_edit(doc_id, edit)
        && let Some(pg) = ops.select_newest_annot_on_page
        && let Some(doc) = app.session.get(doc_id)
        && let Some(last) = doc.info.annotations.iter().filter(|a| a.page == pg).map(|a| a.index).max()
    {
        app.tabs[tab_idx].selected_annot = Some((pg, last));
    }
    if let Some(modal) = ops.open_modal {
        app.modal = Some(modal);
    }
    if let Some((msg, err)) = ops.toast {
        app.toast(msg, err);
    }
    if let Some(page) = ops.jump_page {
        app.tabs[tab_idx].current_page = page;
        app.tabs[tab_idx].scroll_to_page = Some(page);
    }
    if let Some(tool) = ops.new_tool {
        app.tool = tool;
    }
}

fn screen_to_view(rect: Rect, zoom: f32, pos: Pos2) -> [f32; 2] {
    [(pos.x - rect.left()) / zoom.max(1e-3), (pos.y - rect.top()) / zoom.max(1e-3)]
}

fn screen_to_user(info: &PageInfo, rect: Rect, zoom: f32, pos: Pos2) -> [f64; 2] {
    let v = screen_to_view(rect, zoom, pos);
    let u = info.view_to_user(v[0], v[1]);
    [f64::from(u[0]), f64::from(u[1])]
}

fn view_rect_to_screen(rect: Rect, zoom: f32, r: [f32; 4]) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.left() + r[0] * zoom, rect.top() + r[1] * zoom),
        Pos2::new(rect.left() + r[2] * zoom, rect.top() + r[3] * zoom),
    )
}

fn user_rect_to_screen(info: &PageInfo, rect: Rect, r: [f64; 4]) -> Rect {
    let a = info.user_to_view(r[0] as f32, r[1] as f32);
    let b = info.user_to_view(r[2] as f32, r[3] as f32);
    let zoom_x = rect.width() / info.width.max(1e-3);
    let zoom_y = rect.height() / info.height.max(1e-3);
    Rect::from_min_max(
        Pos2::new(rect.left() + a[0].min(b[0]) * zoom_x, rect.top() + a[1].min(b[1]) * zoom_y),
        Pos2::new(rect.left() + a[0].max(b[0]) * zoom_x, rect.top() + a[1].max(b[1]) * zoom_y),
    )
}

fn display_rect_to_screen(info: &PageInfo, rect: Rect, zoom: f32, r: [f64; 4]) -> Rect {
    let x0 = rect.left() + r[0] as f32 * zoom;
    let x1 = rect.left() + r[2] as f32 * zoom;
    let y0 = rect.top() + (info.height - r[3] as f32) * zoom;
    let y1 = rect.top() + (info.height - r[1] as f32) * zoom;
    Rect::from_min_max(Pos2::new(x0.min(x1), y0.min(y1)), Pos2::new(x0.max(x1), y0.max(y1)))
}

fn nearest_glyph(pt: &PageText, v: [f32; 2]) -> Option<usize> {
    if pt.glyphs.is_empty() {
        return None;
    }
    let mut best = 0;
    let mut best_d = f32::MAX;
    for (i, g) in pt.glyphs.iter().enumerate() {
        let cx = (g.rect[0] + g.rect[2]) * 0.5;
        let cy = (g.rect[1] + g.rect[3]) * 0.5;
        let d = (cx - v[0]).powi(2) + (cy - v[1]).powi(2) * 4.0;
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    Some(best)
}

fn selection_quads(info: &PageInfo, pt: &PageText, range: std::ops::Range<usize>) -> Vec<[f64; 8]> {
    pt.line_rects(range)
        .into_iter()
        .map(|r| {
            let a = info.view_to_user(r[0], r[1]);
            let b = info.view_to_user(r[2], r[3]);
            weave_engine::rect_quad([
                f64::from(a[0].min(b[0])),
                f64::from(a[1].min(b[1])),
                f64::from(a[0].max(b[0])),
                f64::from(a[1].max(b[1])),
            ])
        })
        .collect()
}
