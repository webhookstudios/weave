//! Left navigation icon rail, docked sidebar panels, and optional right Properties Inspector.

use egui::{Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use sedge_kit::icons;
use weave_engine::{Edit, Markup, NewAnnotation, ReviewState, Shape, SignatureStatus, Style};

use crate::render_cache::ThumbKey;
use crate::settings::SidebarTab;
use crate::state::{CommentFilter, DocTab, ModalState, WeaveApp};

const RAIL_W: f32 = 42.0;

pub fn show(app: &mut WeaveApp, ui: &mut Ui) {
    if app.active_doc().is_none() {
        return;
    }
    show_rail(app, ui);
    if app.sidebar_open {
        show_pane(app, ui);
    }
    if app.inspector_open {
        show_inspector(app, ui);
    }
}

fn show_rail(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    egui::Panel::left("weave_nav_rail")
        .exact_size(RAIL_W)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(p.header_bg)
                .inner_margin(Margin::symmetric(4, 8))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                show_rail_ai_button(app, ui);
                let (sep_r, _) = ui.allocate_exact_size(Vec2::new(RAIL_W - 8.0, 8.0), Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(sep_r.min.x + 6.0, sep_r.center().y),
                        egui::Pos2::new(sep_r.max.x - 6.0, sep_r.center().y),
                    ],
                    Stroke::new(1.0, p.line),
                );
                for (tab, icon, tip) in [
                    (SidebarTab::Tools, icons::LIST_CHECKS, "All tools & quick workflows"),
                    (SidebarTab::FillSign, icons::SIGNATURE, "Fill & Sign"),
                    (SidebarTab::Forms, icons::TEXTBOX, "Prepare a form"),
                    (SidebarTab::Pages, icons::SQUARES_FOUR, "Pages thumbnails"),
                    (SidebarTab::Bookmarks, icons::BOOKMARK_SIMPLE, "Bookmarks outline"),
                    (SidebarTab::Comments, icons::CHAT_TEARDROP_TEXT, "Comments & annotations"),
                    (SidebarTab::Signatures, icons::SEAL_CHECK, "Secure Digital Signing & validation"),
                    (SidebarTab::Attachments, icons::PAPERCLIP, "Embedded attachments"),
                    (SidebarTab::Layers, icons::STACK, "Document layers"),
                    (SidebarTab::Search, icons::MAGNIFYING_GLASS, "Search text"),
                    (SidebarTab::Accessibility, icons::CHECK_CIRCLE, "Accessibility checker"),
                    (SidebarTab::Tags, icons::TAG, "Structure tags & reading order"),
                ] {
                    let active = app.sidebar_open && app.sidebar_tab == tab;
                    let fill = if active { p.accent_bg } else { egui::Color32::TRANSPARENT };
                    let fg = if active { p.accent_fg } else { p.muted };
                    let btn = egui::Button::new(RichText::new(icon).size(18.0).color(fg))
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::splat(32.0));
                    if ui.add(btn).on_hover_text(tip).clicked() {
                        if active {
                            app.sidebar_open = false;
                        } else {
                            app.sidebar_open = true;
                            app.sidebar_tab = tab;
                        }
                        app.settings.sidebar_open = app.sidebar_open;
                        app.settings.sidebar_tab = app.sidebar_tab;
                        app.settings.save(&app.paths.config);
                    }
                }
            });
        });
}

fn show_rail_ai_button(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let active = app.assistant_open;
    let fill = if active { p.accent_bg } else { egui::Color32::TRANSPARENT };
    let fg = if active { p.accent_fg } else { p.fg };
    let tip = if active { "Hide AI Assistant" } else { "AI Assistant" };
    let btn = egui::Button::new(RichText::new(icons::SPARKLE).size(18.0).color(fg))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::splat(32.0));
    if ui.add(btn).on_hover_text(tip).clicked() {
        app.assistant_open = !app.assistant_open;
        app.settings.assistant_open = app.assistant_open;
        app.settings.save(&app.paths.config);
    }
}

fn show_pane(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    let resp = egui::Panel::left("weave_sidebar_pane")
        .default_size(app.sidebar_width)
        .size_range(210.0..=420.0)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar_bg)
                .inner_margin(Margin::same(10))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            let title = match app.sidebar_tab {
                SidebarTab::Tools => "All Tools",
                SidebarTab::FillSign => "Fill & Sign",
                SidebarTab::Forms => "Prepare a Form",
                SidebarTab::Pages => "Pages",
                SidebarTab::Bookmarks => "Bookmarks",
                SidebarTab::Comments => "Comments",
                SidebarTab::Signatures => "Secure Digital Signing",
                SidebarTab::Attachments => "Attachments",
                SidebarTab::Layers => "Layers",
                SidebarTab::Search => "Search",
                SidebarTab::Accessibility => "Accessibility",
                SidebarTab::Tags => "Tags",
            };
            ui.horizontal(|ui| {
                ui.label(sedge_kit::display(title, 16.5).color(p.fg));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("×").size(14.0).color(p.muted)).frame(false)).clicked() {
                        app.sidebar_open = false;
                        app.settings.sidebar_open = false;
                        app.settings.save(&app.paths.config);
                    }
                });
            });
            ui.separator();
            ui.add_space(4.0);
            let max_w = (ui.available_width() - 8.0).max(160.0);
            egui::ScrollArea::vertical().id_salt("weave_sidebar_scroll").show(ui, |ui| {
                ui.set_max_width(max_w);
                match app.sidebar_tab {
                SidebarTab::Tools => crate::tools_ui::show_tools_sidebar(app, ui),
                SidebarTab::FillSign => crate::tools_ui::show_fill_sign_sidebar(app, ui),
                SidebarTab::Forms => crate::tools_ui::show_forms_sidebar(app, ui),
                SidebarTab::Pages => show_pages_panel(app, ui),
                SidebarTab::Bookmarks => show_bookmarks_panel(app, ui),
                SidebarTab::Comments => show_comments_panel(app, ui),
                SidebarTab::Signatures => show_signatures_panel(app, ui),
                SidebarTab::Attachments => show_attachments_panel(app, ui),
                SidebarTab::Layers => show_layers_panel(app, ui),
                SidebarTab::Search => show_search_panel(app, ui),
                SidebarTab::Accessibility => crate::a11y_ui::show_a11y_sidebar(app, ui),
                SidebarTab::Tags => crate::a11y_ui::show_tags_sidebar(app, ui),
                }
            });
        });
    let w = resp.response.rect.width();
    if (w - app.sidebar_width).abs() > 2.0 {
        app.sidebar_width = w;
    }
}

fn show_pages_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let doc_gen = doc.edit_generation();
    let cur_page = app.tabs[tab_idx].current_page;
    let assemble = doc.allows_assembly();
    let page_meta: Vec<(f32, f32, String)> = doc.info.pages.iter().map(|p| (p.width, p.height, p.label.clone())).collect();
    let p = app.palette;

    let mut jump_to = None;
    let mut pending_edit: Option<Edit> = None;
    let mut insert_after: Option<usize> = None;
    let mut extract_page: Option<usize> = None;

    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(assemble, egui::Button::new("+ Blank")).clicked() {
            let (w, h) = page_meta.get(cur_page).map_or((612.0, 792.0), |(pw, ph, _)| (f64::from(*pw), f64::from(*ph)));
            pending_edit = Some(Edit::InsertBlankPage {
                at: cur_page + 1,
                width: w,
                height: h,
            });
        }
        if ui.add_enabled(assemble, egui::Button::new("+ PDF…")).clicked() {
            insert_after = Some(cur_page);
        }
        if ui.button("Grid").clicked() {
            app.tabs[tab_idx].view_mode = crate::settings::ViewMode::OrganizerGrid;
        }
    });
    ui.add_space(4.0);

    for (idx, (pw, ph, label)) in page_meta.iter().enumerate() {
        let selected = idx == cur_page;
        let max_w = (ui.available_width() - 28.0).clamp(90.0, 170.0);
        let aspect = (ph / pw.max(1.0)).clamp(0.4, 2.0);
        let thumb_size = Vec2::new(max_w, max_w * aspect);
        let scale = (max_w / pw.max(1.0)).clamp(0.1, 0.5);

        let frame = egui::Frame::new()
            .fill(if selected { sedge_kit::mix(p.accent_bg, p.sidebar_bg, 0.78) } else { p.card_bg })
            .stroke(Stroke::new(if selected { 1.6 } else { 1.0 }, if selected { p.accent } else { p.line }))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(6));
        let inner_resp = frame.show(ui, |ui| {
            ui.vertical_centered(|ui| {
                let (rect, img_resp) = ui.allocate_exact_size(thumb_size, Sense::click());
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
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("{}", idx + 1), egui::FontId::proportional(14.0), p.muted);
                }
                if img_resp.clicked() {
                    jump_to = Some(idx);
                }
                img_resp.context_menu(|ui| {
                    if ui.add_enabled(assemble, egui::Button::new("Rotate 90° CW")).clicked() {
                        pending_edit = Some(Edit::RotatePages {
                            pages: vec![idx],
                            degrees: 90,
                        });
                        ui.close();
                    }
                    if ui.add_enabled(assemble, egui::Button::new("Rotate 90° CCW")).clicked() {
                        pending_edit = Some(Edit::RotatePages {
                            pages: vec![idx],
                            degrees: -90,
                        });
                        ui.close();
                    }
                    if ui.add_enabled(assemble, egui::Button::new("Duplicate page")).clicked() {
                        pending_edit = Some(Edit::DuplicatePages {
                            pages: vec![idx],
                            at: Some(idx + 1),
                        });
                        ui.close();
                    }
                    if ui.add_enabled(assemble, egui::Button::new("Insert blank after")).clicked() {
                        pending_edit = Some(Edit::InsertBlankPage {
                            at: idx + 1,
                            width: *pw as f64,
                            height: *ph as f64,
                        });
                        ui.close();
                    }
                    if idx > 0 && ui.add_enabled(assemble, egui::Button::new("Move up")).clicked() {
                        pending_edit = Some(Edit::MovePages {
                            pages: vec![idx],
                            to: idx - 1,
                        });
                        ui.close();
                    }
                    if idx + 1 < page_meta.len() && ui.add_enabled(assemble, egui::Button::new("Move down")).clicked() {
                        pending_edit = Some(Edit::MovePages {
                            pages: vec![idx],
                            to: idx + 2,
                        });
                        ui.close();
                    }
                    if page_meta.len() > 1 && ui.add_enabled(assemble, egui::Button::new("Delete page")).clicked() {
                        pending_edit = Some(Edit::DeletePages { pages: vec![idx] });
                        ui.close();
                    }
                    if ui.add_enabled(assemble, egui::Button::new("Insert from PDF…")).clicked() {
                        insert_after = Some(idx);
                        ui.close();
                    }
                    if ui.button("Extract page").clicked() {
                        extract_page = Some(idx);
                        ui.close();
                    }
                });
                ui.add_space(3.0);
                ui.label(RichText::new(format!("Page {label}")).size(11.5).color(if selected { p.accent } else { p.muted }));
            });
        });
        let _ = inner_resp;
        ui.add_space(6.0);
    }

    if let Some(p_idx) = jump_to {
        app.tabs[tab_idx].current_page = p_idx;
        app.tabs[tab_idx].scroll_to_page = Some(p_idx);
    }
    if let Some(after) = insert_after {
        app.tabs[tab_idx].current_page = after;
        crate::ribbon::insert_pages_from_file(app);
    } else if let Some(p_idx) = extract_page {
        match app.session.extract(doc_id, &[p_idx]) {
            Ok(bytes) => {
                if let Ok(new_id) = app.session.open_new(format!("Page {}.pdf", p_idx + 1), bytes) {
                    app.tabs.push(DocTab::new(new_id, &app.settings));
                    app.active_tab = Some(app.tabs.len() - 1);
                }
            }
            Err(e) => app.toast(e.to_string(), true),
        }
    } else if let Some(edit) = pending_edit {
        app.apply_edit(doc_id, edit);
    }
}

fn show_bookmarks_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let cur_page = app.tabs[tab_idx].current_page;
    let Some(doc) = app.session.get(doc_id) else { return };
    let modify = doc.allows_modification();
    let outline = doc.info.outline.clone();

    ui.horizontal(|ui| {
        if ui.add_enabled(modify, egui::Button::new(format!("{} Add", icons::PLUS))).clicked() {
            app.modal = Some(ModalState::BookmarkAdd {
                page: cur_page,
                title: format!("Page {}", cur_page + 1),
            });
        }
        if ui
            .add_enabled(modify, egui::Button::new("From Headings"))
            .on_hover_text("Build bookmarks from tagged document headings")
            .clicked()
        {
            app.apply_edit(doc_id, Edit::BookmarksFromStructure);
        }
    });
    ui.add_space(6.0);

    if outline.is_empty() {
        ui.label(RichText::new("No bookmarks in this document.").size(12.5).color(app.palette.muted));
        return;
    }

    let mut jump = None;
    let mut delete_path = None;
    for (idx, item) in outline.iter().enumerate() {
        draw_outline_item(ui, item, vec![idx], modify, &mut jump, &mut delete_path);
    }
    if let Some(page) = jump {
        app.tabs[tab_idx].current_page = page;
        app.tabs[tab_idx].scroll_to_page = Some(page);
    }
    if let Some(path) = delete_path {
        app.apply_edit(doc_id, Edit::DeleteBookmark { path });
    }
}

fn draw_outline_item(
    ui: &mut Ui,
    item: &weave_render::OutlineItem,
    path: Vec<usize>,
    modify: bool,
    jump: &mut Option<usize>,
    delete_path: &mut Option<Vec<usize>>,
) {
    let label = if let Some(p) = item.page {
        format!("{}  (p.{})", item.title, p + 1)
    } else {
        item.title.clone()
    };
    if item.children.is_empty() {
        ui.horizontal(|ui| {
            let r = ui.add(egui::Label::new(RichText::new(label).size(12.5)).sense(Sense::click()));
            if r.clicked()
                && let Some(p) = item.page
            {
                *jump = Some(p);
            }
            if modify
                && ui.add(egui::Button::new(RichText::new("×").size(12.0)).frame(false)).clicked()
            {
                *delete_path = Some(path.clone());
            }
        });
    } else {
        egui::CollapsingHeader::new(label).id_salt(&path).default_open(item.open).show(ui, |ui| {
            if let Some(p) = item.page
                && ui.small_button(format!("Go to page {}", p + 1)).clicked()
            {
                *jump = Some(p);
            }
            for (ci, child) in item.children.iter().enumerate() {
                let mut cp = path.clone();
                cp.push(ci);
                draw_outline_item(ui, child, cp, modify, jump, delete_path);
            }
        });
    }
}

fn show_comments_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let filter = app.tabs[tab_idx].comment_filter;
    let annots = doc.info.annotations.clone();
    let annot_allowed = doc.allows_annotation();
    let p = app.palette;

    ui.horizontal_wrapped(|ui| {
        for (f, lbl) in [
            (CommentFilter::All, "All"),
            (CommentFilter::Highlights, "Markup"),
            (CommentFilter::Notes, "Notes"),
            (CommentFilter::Shapes, "Shapes"),
            (CommentFilter::Stamps, "Stamps"),
        ] {
            if sedge_kit::pill_small(ui, filter == f, lbl).clicked() {
                app.tabs[tab_idx].comment_filter = f;
            }
        }
    });
    ui.add_space(6.0);

    let filtered: Vec<_> = annots
        .iter()
        .filter(|a| !a.grouped && a.subtype != "Widget" && a.subtype != "Link" && a.subtype != "Popup")
        .filter(|a| match filter {
            CommentFilter::All => true,
            CommentFilter::Highlights => matches!(a.subtype.as_str(), "Highlight" | "Underline" | "StrikeOut" | "Squiggly"),
            CommentFilter::Notes => matches!(a.subtype.as_str(), "Text" | "FreeText"),
            CommentFilter::Shapes => matches!(a.subtype.as_str(), "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" | "Ink"),
            CommentFilter::Stamps => a.subtype == "Stamp",
        })
        .collect();

    if filtered.is_empty() {
        ui.label(RichText::new("No matching comments.").size(12.5).color(p.muted));
        return;
    }

    let mut jump = None;
    let mut pending_edit: Option<Edit> = None;
    let mut selected = app.tabs[tab_idx].selected_annot;

    for a in filtered {
        let is_sel = selected == Some((a.page, a.index));
        let frame = egui::Frame::new()
            .fill(if is_sel { sedge_kit::mix(p.accent_bg, p.card_bg, 0.78) } else { p.card_bg })
            .stroke(Stroke::new(1.0, if is_sel { p.accent } else { p.line }))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Label::new(RichText::new(format!("{} · p.{}", a.subtype, a.page + 1)).size(12.0).strong().color(p.accent)).sense(Sense::click()))
                    .clicked()
                {
                    jump = Some(a.page);
                    selected = Some((a.page, a.index));
                }
                if let Some(auth) = &a.author {
                    ui.label(RichText::new(auth).size(11.0).color(p.muted));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if annot_allowed
                        && !a.locked
                        && ui.add(egui::Button::new(RichText::new(icons::TRASH).size(12.5)).frame(false)).clicked()
                    {
                        pending_edit = Some(Edit::DeleteAnnotation {
                            page: a.page,
                            index: a.index,
                        });
                    }
                });
            });
            if let Some(text) = &a.contents
                && !text.trim().is_empty()
            {
                ui.label(RichText::new(text).size(12.0));
            }
            if is_sel && annot_allowed {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut app.tabs[tab_idx].reply_draft);
                    if ui.small_button("Reply").clicked() && !app.tabs[tab_idx].reply_draft.trim().is_empty() {
                        pending_edit = Some(Edit::ReplyToAnnotation {
                            page: a.page,
                            index: a.index,
                            text: std::mem::take(&mut app.tabs[tab_idx].reply_draft),
                            author: app.settings.author_name.clone(),
                        });
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Status:").size(11.0).color(p.muted));
                    for st in [ReviewState::Accepted, ReviewState::Rejected, ReviewState::Completed] {
                        if ui.small_button(st.name()).clicked() {
                            pending_edit = Some(Edit::SetAnnotationStatus {
                                page: a.page,
                                index: a.index,
                                state: st,
                                author: app.settings.author_name.clone(),
                            });
                        }
                    }
                });
            }
        });
        ui.add_space(5.0);
    }

    app.tabs[tab_idx].selected_annot = selected;
    if let Some(page) = jump {
        app.tabs[tab_idx].current_page = page;
        app.tabs[tab_idx].scroll_to_page = Some(page);
    }
    if let Some(edit) = pending_edit {
        app.apply_edit(doc_id, edit);
    }
}

fn show_signatures_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let cur_page = app.tabs[tab_idx].current_page;
    let Some(doc) = app.session.get(doc_id) else { return };
    let sigs = doc.signatures.clone();
    let modify = doc.allows_modification();
    let p = app.palette;

    ui.horizontal(|ui| {
        if ui
            .add_enabled(modify, egui::Button::new(format!("{} Secure Digital Sign…", icons::SHIELD_CHECK)))
            .clicked()
        {
            app.modal = Some(ModalState::DigitalSign {
                mode: crate::state::SignMode::Certificate,
                page: cur_page,
                rect: Some([72.0, 72.0, 272.0, 142.0]),
                selected_sig: app.settings.saved_signatures.first().map(|s| s.id),
                quick_text: app.settings.author_name.clone(),
                lock_into_page: false,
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
        if ui.button("Validate").clicked() {
            let trusted = app.session.trusted_certificates().to_vec();
            app.session.set_trusted_certificates(trusted);
            app.render_cache.invalidate_doc(doc_id);
            app.toast("Revalidated document signatures", false);
        }
    });
    ui.add_space(6.0);

    if sigs.is_empty() {
        ui.label(RichText::new("No digital signature fields in this document.").size(12.5).color(p.muted));
        return;
    }

    let mut jump = None;
    for sig in sigs.iter() {
        sedge_kit::section_card(ui, &sig.field, |ui| {
            let badge = if !sig.signed {
                "Unsigned"
            } else {
                match sig.status {
                    SignatureStatus::Valid => "Valid",
                    SignatureStatus::Unknown => "Unverified Identity",
                    SignatureStatus::Invalid => "Invalid",
                }
            };
            ui.label(RichText::new(badge).strong().color(if sig.status == SignatureStatus::Valid { p.accent } else { p.fg }));
            if let Some(signer) = &sig.signer {
                ui.label(RichText::new(format!("Signer: {signer}")).size(12.0));
            }
            if let Some(date) = &sig.date {
                ui.label(RichText::new(format!("Date: {date}")).size(11.5).color(p.muted));
            }
            if let Some(reason) = &sig.reason {
                ui.label(RichText::new(format!("Reason: {reason}")).size(11.5).color(p.muted));
            }
            if let Some(page) = sig.page
                && ui.small_button(format!("Show on page {}", page + 1)).clicked()
            {
                jump = Some(page);
            }
        });
        ui.add_space(6.0);
    }
    if let Some(page) = jump {
        app.tabs[tab_idx].current_page = page;
        app.tabs[tab_idx].scroll_to_page = Some(page);
    }
}

fn show_attachments_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let modify = doc.allows_modification();
    let attachments = doc.info.attachments.clone();
    let p = app.palette;

    if ui.add_enabled(modify, egui::Button::new(format!("{} Attach File…", icons::PLUS))).clicked()
        && let Some(path) = rfd::FileDialog::new().pick_file()
        && let Ok(bytes) = std::fs::read(&path)
    {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file.bin".into());
        app.apply_edit(
            doc_id,
            Edit::AddAttachment {
                name,
                bytes,
                description: None,
                mime: None,
            },
        );
    }
    ui.add_space(6.0);
    if attachments.is_empty() {
        ui.label(RichText::new("No attachments.").size(12.5).color(p.muted));
        return;
    }

    let mut del_key = None;
    for att in attachments {
        sedge_kit::section_card(ui, "", |ui| {
            ui.label(RichText::new(&att.name).strong().size(12.5));
            if let Some(sz) = att.size {
                ui.label(RichText::new(format!("{sz} bytes")).size(11.5).color(p.muted));
            }
            ui.horizontal(|ui| {
                if ui.small_button("Save As…").clicked()
                    && let Ok(data) = app
                        .session
                        .get(doc_id)
                        .map(|d| weave_render::attachment_data(&d.bytes, d.password.as_deref(), &att))
                        .unwrap_or_else(|| Err("Unavailable".into()))
                    && let Some(dest) = rfd::FileDialog::new().set_file_name(&att.name).save_file()
                {
                    let _ = crate::state::write_atomic_file(&dest, &data);
                }
                if modify
                    && let weave_render::AttachmentSource::Document { ref key } = att.source
                    && ui.small_button("Delete").clicked()
                {
                    del_key = Some(key.clone());
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(key) = del_key {
        app.apply_edit(doc_id, Edit::DeleteAttachment { key });
    }
}

fn show_layers_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let layers = doc.info.layers.clone();
    let p = app.palette;

    if layers.is_empty() {
        ui.label(RichText::new("This document has no optional layers.").size(12.5).color(p.muted));
        return;
    }
    if ui.small_button("Reset to Initial Visibility").clicked() && app.session.reset_layers(doc_id) {
        app.render_cache.invalidate_doc(doc_id);
    }
    ui.add_space(6.0);
    let mut toggle = None;
    for (idx, layer) in layers.iter().enumerate() {
        let mut vis = layer.visible;
        if ui.checkbox(&mut vis, &layer.name).changed() {
            toggle = Some((idx, vis));
        }
    }
    if let Some((idx, vis)) = toggle
        && app.session.set_layer_visible(doc_id, idx, vis)
    {
        app.render_cache.invalidate_doc(doc_id);
    }
}

fn show_search_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let modify = app.session.get(doc_id).is_some_and(|d| d.allows_modification());
    let p = app.palette;

    ui.horizontal(|ui| {
        let te = ui.add(egui::TextEdit::singleline(&mut app.tabs[tab_idx].search_query).hint_text("Search text…").desired_width(150.0));
        if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            app.run_search();
        }
        if ui.button("Find").clicked() {
            app.run_search();
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.tabs[tab_idx].search_case, "Match case");
        ui.checkbox(&mut app.tabs[tab_idx].search_whole_word, "Whole words");
    });
    if ui.small_button(format!("{} Embedded Search Index & Folder Search…", icons::MAGNIFYING_GLASS)).clicked() {
        app.start_search_index_modal();
    }

    let hits_len = app.tabs[tab_idx].search_hits.len();
    if hits_len > 0 {
        ui.label(RichText::new(format!("{hits_len} match(es)")).size(12.0).color(p.accent));
        if modify && ui.small_button("Mark All Matches for Redaction").clicked() {
            mark_search_hits_redaction(app, tab_idx);
        }
    }
    ui.add_space(6.0);
    let mut jump_hit = None;
    for (idx, hit) in app.tabs[tab_idx].search_hits.iter().enumerate() {
        let active = idx == app.tabs[tab_idx].active_hit;
        let frame = egui::Frame::new()
            .fill(if active { sedge_kit::mix(p.accent_bg, p.card_bg, 0.8) } else { p.card_bg })
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(6));
        frame.show(ui, |ui| {
            let lbl = ui.add(egui::Label::new(RichText::new(format!("p.{}: {}", hit.page + 1, hit.snippet)).size(11.5)).sense(Sense::click()));
            if lbl.clicked() {
                jump_hit = Some((idx, hit.page));
            }
        });
        ui.add_space(3.0);
    }
    if let Some((idx, page)) = jump_hit {
        app.tabs[tab_idx].active_hit = idx;
        app.tabs[tab_idx].current_page = page;
        app.tabs[tab_idx].scroll_to_page = Some(page);
    }
}

fn mark_search_hits_redaction(app: &mut WeaveApp, tab_idx: usize) {
    let doc_id = app.tabs[tab_idx].doc_id;
    let hits = app.tabs[tab_idx].search_hits.clone();
    let Some(doc) = app.session.get(doc_id) else { return };
    let pages_info = doc.info.pages.clone();
    let mut renderer = weave_render::PageRenderer::new(doc.display.clone(), Default::default());
    let mut edits = Vec::new();
    for hit in hits {
        let Some(info) = pages_info.get(hit.page) else { continue };
        let res = renderer.render(weave_render::RenderRequest {
            page: hit.page,
            kind: weave_render::RequestKind::Text,
            scale: 1.0,
            ..Default::default()
        });
        let Some(pt) = res.text else { continue };
        let quads: Vec<[f64; 8]> = pt
            .line_rects(hit.glyph_range)
            .into_iter()
            .map(|r| {
                let a = info.view_to_user(r[0], r[1]);
                let b = info.view_to_user(r[2], r[3]);
                weave_engine::rect_quad([a[0].min(b[0]) as f64, a[1].min(b[1]) as f64, a[0].max(b[0]) as f64, a[1].max(b[1]) as f64])
            })
            .collect();
        if !quads.is_empty() {
            let shape = Shape::Redact {
                quads,
                overlay: String::new(),
                look: Default::default(),
            };
            let style = Style::default_for(&shape);
            edits.push(Edit::AddAnnotation(NewAnnotation {
                page: hit.page,
                shape,
                style,
                contents: String::new(),
                author: app.settings.author_name.clone(),
            }));
        }
    }
    if !edits.is_empty() {
        let _ = Markup::Highlight;
        app.apply_edit(
            doc_id,
            Edit::Batch {
                label: "Mark search matches for redaction".into(),
                edits,
            },
        );
    }
}

fn show_inspector(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let p = app.palette;

    let doc_name = doc.name.clone();
    let pages_len = doc.info.pages.len();
    let ann_count = doc.info.annotations.len();
    let field_count = doc.form.len();
    let sig_count = doc.signatures.len();
    let sel_annot = app.tabs[tab_idx].selected_annot;
    let sel_added = app.tabs[tab_idx].selected_added;
    let sel_field = app.tabs[tab_idx].selected_field.clone();

    egui::Panel::right("weave_inspector")
        .default_size(248.0)
        .size_range(210.0..=340.0)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar_bg)
                .inner_margin(Margin::same(12))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            ui.label(sedge_kit::display("Properties", 17.0).color(p.fg));
            ui.separator();
            ui.add_space(6.0);
            sedge_kit::section_card(ui, "Document", |ui| {
                ui.label(RichText::new(&doc_name).strong().size(12.5));
                ui.label(RichText::new(format!("{pages_len} pages · {ann_count} comments · {field_count} fields · {sig_count} sigs")).size(11.5).color(p.muted));
            });
            ui.add_space(8.0);
            if let Some((pg, idx)) = sel_annot {
                sedge_kit::section_card(ui, &format!("Comment (p.{}, #{idx})", pg + 1), |ui| {
                    if ui.button("Delete Comment").clicked() {
                        app.apply_edit(doc_id, Edit::DeleteAnnotation { page: pg, index: idx });
                        app.tabs[tab_idx].selected_annot = None;
                    }
                });
            } else if let Some((pg, idx)) = sel_added {
                sedge_kit::section_card(ui, &format!("Added Item (p.{}, #{idx})", pg + 1), |ui| {
                    if ui.button("Delete Item").clicked() {
                        app.apply_edit(doc_id, Edit::DeleteContent { page: pg, index: idx });
                        app.tabs[tab_idx].selected_added = None;
                    }
                });
            } else if let Some(name) = sel_field {
                sedge_kit::section_card(ui, &format!("Form Field: {name}"), |ui| {
                    if ui.button("Delete Field").clicked() {
                        app.apply_edit(doc_id, Edit::DeleteField { name });
                        app.tabs[tab_idx].selected_field = None;
                    }
                });
            } else {
                sedge_kit::section_card(ui, "Active Tool", |ui| {
                    ui.label(RichText::new(app.tool.label()).strong());
                    ui.label(RichText::new("Select an item on the page to inspect or delete it.").size(11.5).color(p.muted));
                });
            }
        });
}
