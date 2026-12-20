//! Root eframe application shell coordinating ribbon, backstage, sidebar, canvas, and modals.

use egui::{Color32, Context, CornerRadius, Key, Margin, RichText, Stroke, Vec2};

use crate::settings::{SidebarTab, ViewMode, ZoomMode};
use crate::state::{ActiveTool, WeaveApp};
use weave_engine::Edit;

pub const APP_ID: &str = "io.github.webhookstudios.Weave";

impl eframe::App for WeaveApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now_secs_ui = ctx.input(|i| i.time);
        self.render_cache.begin_frame();
        let s = &mut self.settings;
        if self.follower.poll(&ctx, &mut s.theme, &mut s.scheme, &mut s.accent) {
            self.apply_theme(&ctx);
        }
        self.poll_jobs(&ctx);
        crate::assistant::tick(self, &ctx);
        handle_shortcuts(self, &ctx);
        handle_dropped_files(self, &ctx);

        crate::ribbon::show(self, ui);
        if !self.backstage_open && self.active_doc().is_some() {
            crate::statusbar::show(self, ui);
        }
        if self.assistant_open {
            crate::assistant::show_panel(self, ui);
        }

        if self.backstage_open || self.active_doc().is_none() {
            crate::backstage::show(self, ui);
        } else {
            crate::sidebar::show(self, ui);
            let is_grid = self
                .active_tab
                .and_then(|i| self.tabs.get(i))
                .is_some_and(|t| t.view_mode == ViewMode::OrganizerGrid);
            if is_grid {
                crate::organizer::show(self, ui);
            } else {
                crate::canvas::show(self, ui);
            }
        }

        crate::dialogs::show(self, &ctx);
        show_toasts(self, &ctx);
        let s = &mut self.settings;
        if sedge_kit::shared::overlays(&ctx, &mut self.follower, &mut s.theme, &mut s.scheme, &mut s.accent).changed {
            self.apply_theme(&ctx);
        }
        sync_active_render_pool(self, &ctx);
        handle_close_request(self, &ctx);
    }
}

fn sync_active_render_pool(app: &mut WeaveApp, ctx: &Context) {
    let Some(id) = app.active_doc_id() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let gen_id = doc.edit_generation();
    app.render_cache.sync_pool(ctx, id, gen_id, &doc.renderer);
}

fn handle_dropped_files(app: &mut WeaveApp, ctx: &Context) {
    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    for file in dropped {
        app.open_path(file.path());
    }
}

fn handle_shortcuts(app: &mut WeaveApp, ctx: &Context) {
    if ctx.egui_wants_keyboard_input() {
        if ctx.input(|i| i.key_pressed(Key::Escape))
            && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
        {
            tab.editing = None;
            tab.active_form_field = None;
        }
        return;
    }

    let (ctrl, shift) = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
    if ctrl && ctx.input(|i| i.key_pressed(Key::O)) {
        app.open_file_dialog();
    } else if ctrl && shift && ctx.input(|i| i.key_pressed(Key::S)) {
        app.save_active_as();
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::S)) {
        app.save_active();
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::P)) {
        if app.active_doc().is_some_and(|d| d.allows_printing()) {
            app.start_print_modal();
        }
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::Z)) {
        if shift { app.redo() } else { app.undo() }
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::Y)) {
        app.redo();
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::F)) {
        app.sidebar_open = true;
        app.sidebar_tab = SidebarTab::Search;
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::W)) {
        if let Some(idx) = app.active_tab {
            app.request_close_tab(idx);
        }
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::C)) {
        copy_active_selection(app, ctx);
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
        nudge_zoom(app, 1.15);
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::Minus)) {
        nudge_zoom(app, 1.0 / 1.15);
    } else if ctrl && ctx.input(|i| i.key_pressed(Key::Num0)) {
        if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
            tab.zoom_mode = ZoomMode::Custom(1.0);
            tab.zoom = 1.0;
        }
    } else if ctx.input(|i| i.key_pressed(Key::PageDown)) {
        step_page(app, 1);
    } else if ctx.input(|i| i.key_pressed(Key::PageUp)) {
        step_page(app, -1);
    } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if app.modal.is_some() {
            app.modal = None;
        } else {
            if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
                tab.selected_annot = None;
            }
            app.tool = ActiveTool::SelectText;
        }
    } else if let Some((page, index)) = app.active_tab.and_then(|i| app.tabs.get(i)).and_then(|t| t.selected_annot)
        && let Some(doc_id) = app.active_doc_id()
    {
        if ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            if app.apply_edit(doc_id, Edit::DeleteAnnotation { page, index })
                && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
            {
                tab.selected_annot = None;
            }
        } else {
            let step = if shift { 10.0 } else { 2.0 };
            let (dx, dy) = ctx.input(|i| {
                if i.key_pressed(Key::ArrowLeft) {
                    (-step, 0.0)
                } else if i.key_pressed(Key::ArrowRight) {
                    (step, 0.0)
                } else if i.key_pressed(Key::ArrowUp) {
                    (0.0, step)
                } else if i.key_pressed(Key::ArrowDown) {
                    (0.0, -step)
                } else {
                    (0.0, 0.0)
                }
            });
            if (dx != 0.0 || dy != 0.0)
                && app.apply_edit(doc_id, Edit::MoveAnnotation { page, index, dx, dy })
            {
                ctx.request_repaint();
            }
        }
    }
}

fn copy_active_selection(app: &mut WeaveApp, ctx: &Context) {
    let Some(tab_idx) = app.active_tab else { return };
    let Some(sel) = app.tabs[tab_idx].text_selection.clone() else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    if !doc.allows_copying() {
        app.toast("Copying text is restricted by document permissions", true);
        return;
    }
    if let Some(pt) = app.render_cache.get_text_cached(doc_id, doc.edit_generation(), sel.page) {
        let range = sel.start.min(sel.end)..(sel.start.max(sel.end) + 1).min(pt.glyphs.len());
        ctx.copy_text(pt.text_of(range));
        app.toast("Copied selected text", false);
    }
}

fn nudge_zoom(app: &mut WeaveApp, factor: f32) {
    if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
        let next = (tab.zoom * factor).clamp(0.25, 4.0);
        tab.zoom_mode = ZoomMode::Custom(next);
        tab.zoom = next;
    }
}

fn step_page(app: &mut WeaveApp, delta: isize) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let max_p = doc.info.pages.len().saturating_sub(1);
    let cur = app.tabs[tab_idx].current_page as isize;
    let next = (cur + delta).clamp(0, max_p as isize) as usize;
    app.tabs[tab_idx].current_page = next;
    app.tabs[tab_idx].scroll_to_page = Some(next);
}

fn show_toasts(app: &mut WeaveApp, ctx: &Context) {
    let now = app.now_secs_ui;
    app.toasts.retain(|t| t.expires_at > now);
    if app.toasts.is_empty() {
        return;
    }
    let p = app.palette;
    egui::Area::new(egui::Id::unique("weave_toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -40.0))
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for t in &app.toasts {
                    let stroke = if t.is_error { Color32::from_rgb(210, 60, 60) } else { p.accent };
                    egui::Frame::new()
                        .fill(p.popover_bg)
                        .stroke(Stroke::new(1.2, stroke))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&t.message).size(12.5).color(p.fg));
                        });
                }
            });
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

fn handle_close_request(app: &mut WeaveApp, ctx: &Context) {
    if ctx.input(|i| i.viewport().close_requested()) {
        let rect = ctx.input(|i| i.viewport().inner_rect);
        if let Some(r) = rect {
            app.settings.width = r.width();
            app.settings.height = r.height();
            app.settings.save(&app.paths.config);
        }
        if !app.quit_confirmed
            && let Some(dirty_idx) = app.tabs.iter().position(|t| app.session.get(t.doc_id).is_some_and(|d| d.dirty))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            app.request_close_tab(dirty_idx);
        }
    }
}
