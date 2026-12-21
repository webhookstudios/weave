//! Accessibility Suite: Checker sidebar, Tags structure tree & reading-order editor,
//! Make Accessible guided wizard, Figure Alternate Text editor, and HTML report exporter.

use egui::{Color32, RichText, Ui, Vec2};
use weave_a11y::{Category, Rule, RuleResult, Status, TagInfo, TagPlacement, TagProperty};
use weave_cos::ObjRef;
use weave_engine::{Edit, TabOrder};

use crate::settings::SidebarTab;
use crate::state::{ModalState, TagDraft, WeaveApp, write_atomic_file};

enum A11yAction {
    JumpPage(usize),
    AutoFix(Rule),
    OpenWizard,
    OpenOcr,
    OpenAltText,
    OpenSecurity,
    OpenBookmarks,
    ApplyEdit(Box<Edit>),
}

pub fn show_a11y_sidebar(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    if app.tabs[tab_idx].a11y_report.is_none()
        && let Some(doc) = app.session.get(doc_id)
    {
        app.tabs[tab_idx].a11y_report = doc.accessibility_check(&weave_a11y::Options::default());
    }

    ui.horizontal_wrapped(|ui| {
        if sedge_kit::suggested_button(ui, "Run Check").clicked() {
            app.run_a11y_check();
        }
        if ui.button("Make Accessible…").clicked() {
            app.start_make_accessible_modal();
        }
        if ui.button("Export HTML").clicked() {
            export_a11y_report_html(app);
        }
    });
    ui.add_space(6.0);

    let Some(report) = app.tabs.get(tab_idx).and_then(|t| t.a11y_report.clone()) else {
        ui.label("Accessibility check unavailable for this document.");
        return;
    };

    show_report_summary(app, &report, ui);
    ui.add_space(6.0);

    let mut action: Option<A11yAction> = None;
    for cat in Category::ALL {
        let cat_results: Vec<&RuleResult> = report.in_category(cat).collect();
        let failed = cat_results.iter().filter(|r| r.status == Status::Failed).count();
        let header = if failed > 0 {
            format!("{} ({failed} failed)", cat.label())
        } else {
            cat.label().to_string()
        };
        egui::CollapsingHeader::new(RichText::new(header).strong())
            .default_open(failed > 0)
            .show(ui, |ui| {
                for res in cat_results {
                    render_rule_row(app, res, ui, &mut action);
                }
            });
    }

    if let Some(act) = action {
        handle_a11y_action(app, doc_id, act);
    }
}

fn show_report_summary(app: &WeaveApp, report: &weave_a11y::Report, ui: &mut Ui) {
    let p = app.palette;
    let failed = report.count(Status::Failed);
    let manual = report.count(Status::Manual);
    let passed = report.count(Status::Passed);
    sedge_kit::section_card(ui, "", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{failed} failed")).strong().color(if failed > 0 {
                Color32::from_rgb(200, 56, 50)
            } else {
                p.accent
            }));
            ui.label(RichText::new(format!("· {manual} manual")).color(p.muted));
            ui.label(RichText::new(format!("· {passed} passed")).color(p.accent));
        });
    });
}

fn status_badge(p: &sedge_kit::Palette, status: Status) -> (&'static str, Color32) {
    match status {
        Status::Passed => ("PASS", p.accent),
        Status::Failed => ("FAIL", Color32::from_rgb(200, 56, 50)),
        Status::Manual => ("MANUAL", Color32::from_rgb(196, 138, 32)),
        Status::Skipped => ("SKIP", p.muted),
    }
}

fn render_rule_row(app: &WeaveApp, res: &RuleResult, ui: &mut Ui, action: &mut Option<A11yAction>) {
    let p = app.palette;
    let (badge, color) = status_badge(&p, res.status);
    ui.horizontal(|ui| {
        ui.label(RichText::new(badge).size(10.5).strong().color(color));
        ui.label(RichText::new(res.rule.name()).size(12.5))
            .on_hover_text(res.rule.explanation());
    });
    if res.status == Status::Failed || res.status == Status::Manual {
        if let Some(fix_label) = quick_fix_label(res.rule)
            && res.status == Status::Failed
        {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                if ui.small_button(fix_label).clicked() {
                    *action = Some(action_for_rule(res.rule));
                }
            });
        }
        if !res.findings.is_empty() {
            egui::CollapsingHeader::new(RichText::new(format!("{} detail(s)", res.findings.len())).size(11.5).color(p.muted))
                .id_salt(("a11y_rule_findings", res.rule.id()))
                .show(ui, |ui| {
                    for f in res.findings.iter().take(40) {
                        if let Some(page) = f.page {
                            if ui.small_button(&f.message).clicked() {
                                *action = Some(A11yAction::JumpPage(page));
                            }
                        } else {
                            ui.label(RichText::new(&f.message).size(11.5).color(p.muted));
                        }
                    }
                });
        }
    }
    ui.add_space(2.0);
}

fn quick_fix_label(rule: Rule) -> Option<&'static str> {
    match rule {
        Rule::Title => Some("Fix Title"),
        Rule::PrimaryLanguage => Some("Set Language…"),
        Rule::TabOrder => Some("Fix Tab Order"),
        Rule::TaggedPdf | Rule::TaggedContent => Some("Auto-Tag Text"),
        Rule::TaggedFormFields => Some("Tag Form Fields"),
        Rule::ImageOnly => Some("Run OCR…"),
        Rule::FiguresAltText => Some("Edit Alt Text…"),
        Rule::PermissionFlag => Some("Edit Security…"),
        Rule::Bookmarks => Some("Open Bookmarks"),
        _ => None,
    }
}

fn action_for_rule(rule: Rule) -> A11yAction {
    match rule {
        Rule::Title | Rule::TabOrder => A11yAction::AutoFix(rule),
        Rule::PrimaryLanguage => A11yAction::OpenWizard,
        Rule::TaggedPdf | Rule::TaggedContent => A11yAction::ApplyEdit(Box::new(Edit::AutoTagDocument)),
        Rule::TaggedFormFields => A11yAction::ApplyEdit(Box::new(Edit::AutoTagFormFields)),
        Rule::ImageOnly => A11yAction::OpenOcr,
        Rule::FiguresAltText => A11yAction::OpenAltText,
        Rule::PermissionFlag => A11yAction::OpenSecurity,
        Rule::Bookmarks => A11yAction::OpenBookmarks,
        _ => A11yAction::OpenWizard,
    }
}

fn handle_a11y_action(app: &mut WeaveApp, doc_id: weave_engine::DocId, act: A11yAction) {
    match act {
        A11yAction::JumpPage(page) => {
            if let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i)) {
                tab.current_page = page;
                tab.scroll_to_page = Some(page);
            }
        }
        A11yAction::AutoFix(rule) => {
            let edit_res = app.session.get(doc_id).map(|d| d.accessibility_fix(rule, None));
            match edit_res {
                Some(Ok(edit)) => {
                    app.apply_edit(doc_id, edit);
                    app.run_a11y_check();
                }
                Some(Err(e)) => app.toast(e, true),
                None => {}
            }
        }
        A11yAction::ApplyEdit(edit) => {
            if app.apply_edit(doc_id, *edit) {
                app.run_a11y_check();
            }
        }
        A11yAction::OpenWizard => app.start_make_accessible_modal(),
        A11yAction::OpenOcr => app.start_ocr_modal(),
        A11yAction::OpenAltText => app.start_alt_text_modal(),
        A11yAction::OpenSecurity => app.start_security_modal(),
        A11yAction::OpenBookmarks => {
            app.sidebar_open = true;
            app.sidebar_tab = SidebarTab::Bookmarks;
        }
    }
}

pub fn show_tags_sidebar(app: &mut WeaveApp, ui: &mut Ui) {
    let Some(tab_idx) = app.active_tab else { return };
    let doc_id = app.tabs[tab_idx].doc_id;
    let Some(doc) = app.session.get(doc_id) else { return };
    let modify = doc.allows_modification();
    let tags = doc.tags();

    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(modify, egui::Button::new("Auto-Tag")).clicked() {
            if app.apply_edit(doc_id, Edit::AutoTagDocument) {
                app.run_a11y_check();
            }
            return;
        }
        if ui.add_enabled(modify, egui::Button::new("Tag Forms")).clicked() {
            if app.apply_edit(doc_id, Edit::AutoTagFormFields) {
                app.run_a11y_check();
            }
            return;
        }
        if ui.add_enabled(modify, egui::Button::new("Alt Text…")).clicked() {
            app.start_alt_text_modal();
        }
    });
    ui.add_space(6.0);

    if tags.is_empty() {
        ui.label(RichText::new("No structure tags yet. Run Auto-Tag Text to generate a tagged reading order tree.").color(app.palette.muted));
        return;
    }

    let mut select_tag: Option<(usize, Option<usize>)> = None;
    let selected_obj = app.tabs[tab_idx].selected_tag;
    egui::ScrollArea::vertical().id_salt("weave_tags_tree").max_height(260.0).show(ui, |ui| {
        for (i, t) in tags.iter().take(400).enumerate() {
            let is_sel = selected_obj == Some(t.object);
            ui.horizontal(|ui| {
                ui.add_space((t.depth as f32 * 10.0).min(100.0));
                let mut text = format!("<{}>", t.kind);
                if let Some(p) = t.page {
                    text.push_str(&format!(" p.{}", p + 1));
                }
                if let Some(alt) = &t.alt
                    && !alt.is_empty()
                {
                    let short: String = alt.chars().take(18).collect();
                    text.push_str(&format!(" — {short}"));
                }
                if ui.selectable_label(is_sel, text).clicked() {
                    select_tag = Some((i, t.page));
                }
            });
        }
    });

    if let Some((i, jump_page)) = select_tag
        && let Some(t) = tags.get(i)
    {
        app.tabs[tab_idx].selected_tag = Some(t.object);
        app.tabs[tab_idx].tag_draft = draft_from_tag(t);
        if let Some(p) = jump_page {
            app.tabs[tab_idx].current_page = p;
            app.tabs[tab_idx].scroll_to_page = Some(p);
        }
    }

    if let Some(sel) = app.tabs[tab_idx].selected_tag
        && let Some(pos) = tags.iter().position(|t| t.object == sel)
    {
        show_selected_tag_editor(app, tab_idx, doc_id, &tags, pos, modify, ui);
    }
}

fn draft_from_tag(t: &TagInfo) -> TagDraft {
    TagDraft {
        kind: t.kind.clone(),
        title: t.title.clone().unwrap_or_default(),
        alt: t.alt.clone().unwrap_or_default(),
        actual_text: t.actual_text.clone().unwrap_or_default(),
        language: t.language.clone().unwrap_or_default(),
        summary: t.summary.clone().unwrap_or_default(),
        scope: t.scope.clone().unwrap_or_default(),
    }
}

fn sibling_neighbors(tags: &[TagInfo], idx: usize) -> (Option<ObjRef>, Option<ObjRef>) {
    let parent = tags[idx].parent;
    let prev = tags[..idx].iter().rev().find(|t| t.parent == parent).map(|t| t.object);
    let next = tags[idx + 1..].iter().find(|t| t.parent == parent).map(|t| t.object);
    (prev, next)
}

fn show_selected_tag_editor(
    app: &mut WeaveApp,
    tab_idx: usize,
    doc_id: weave_engine::DocId,
    tags: &[TagInfo],
    pos: usize,
    modify: bool,
    ui: &mut Ui,
) {
    let tag = &tags[pos];
    let (prev_sib, next_sib) = sibling_neighbors(tags, pos);
    let mut pending_edit: Option<Edit> = None;

    ui.add_space(6.0);
    sedge_kit::section_card(ui, &format!("Tag <{}> (#{})", tag.kind, tag.object.num), |ui| {
        ui.horizontal(|ui| {
            if ui.add_enabled(modify && prev_sib.is_some(), egui::Button::new("↑ Move Up")).clicked()
                && let Some(anchor) = prev_sib
            {
                pending_edit = Some(Edit::MoveTag {
                    object: tag.object,
                    anchor,
                    placement: TagPlacement::Before,
                });
            }
            if ui.add_enabled(modify && next_sib.is_some(), egui::Button::new("↓ Move Down")).clicked()
                && let Some(anchor) = next_sib
            {
                pending_edit = Some(Edit::MoveTag {
                    object: tag.object,
                    anchor,
                    placement: TagPlacement::After,
                });
            }
        });

        let draft = &mut app.tabs[tab_idx].tag_draft;
        ui.horizontal(|ui| {
            ui.label("Type:");
            ui.add(egui::TextEdit::singleline(&mut draft.kind).desired_width(90.0));
            if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                pending_edit = Some(Edit::SetTagProperty {
                    object: tag.object,
                    property: TagProperty::Type,
                    value: non_empty(&draft.kind),
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Title:");
            ui.add(egui::TextEdit::singleline(&mut draft.title).desired_width(125.0));
            if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                pending_edit = Some(Edit::SetTagProperty {
                    object: tag.object,
                    property: TagProperty::Title,
                    value: non_empty(&draft.title),
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Alt:");
            ui.add(egui::TextEdit::singleline(&mut draft.alt).desired_width(130.0));
            if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                pending_edit = Some(Edit::SetTagProperty {
                    object: tag.object,
                    property: TagProperty::AlternateText,
                    value: non_empty(&draft.alt),
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Actual:");
            ui.add(egui::TextEdit::singleline(&mut draft.actual_text).desired_width(115.0));
            if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                pending_edit = Some(Edit::SetTagProperty {
                    object: tag.object,
                    property: TagProperty::ActualText,
                    value: non_empty(&draft.actual_text),
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Lang:");
            ui.add(egui::TextEdit::singleline(&mut draft.language).desired_width(80.0));
            if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                pending_edit = Some(Edit::SetTagProperty {
                    object: tag.object,
                    property: TagProperty::Language,
                    value: non_empty(&draft.language),
                });
            }
        });
        if tag.kind == "Table" {
            ui.horizontal(|ui| {
                ui.label("Summary:");
                ui.add(egui::TextEdit::singleline(&mut draft.summary).desired_width(110.0));
                if ui.add_enabled(modify, egui::Button::new("Set")).clicked() {
                    pending_edit = Some(Edit::SetTagProperty {
                        object: tag.object,
                        property: TagProperty::Summary,
                        value: non_empty(&draft.summary),
                    });
                }
            });
            if ui.add_enabled(modify, egui::Button::new("Layout Table to Blocks")).clicked() {
                pending_edit = Some(Edit::LayoutTableToBlocks { object: tag.object });
            }
        }
        if tag.kind == "TH" {
            ui.horizontal(|ui| {
                ui.label("Scope:");
                for sc in ["Row", "Column", "Both"] {
                    if ui.selectable_label(draft.scope == sc, sc).clicked() && modify {
                        draft.scope = sc.to_string();
                        pending_edit = Some(Edit::SetTagProperty {
                            object: tag.object,
                            property: TagProperty::Scope,
                            value: Some(sc.to_string()),
                        });
                    }
                }
            });
        }
        if ui.add_enabled(modify, egui::Button::new("Mark as Artifact")).clicked() {
            pending_edit = Some(Edit::MarkTagArtifact { object: tag.object });
        }
        if let Some(doc) = app.session.get(doc_id)
            && let Ok(items) = doc.tag_content(tag.object)
            && !items.is_empty()
        {
            let text: String = items.iter().map(|it| it.text.as_str()).collect::<Vec<_>>().join(" ");
            let preview: String = text.trim().chars().take(120).collect();
            if !preview.is_empty() {
                ui.label(RichText::new(format!("Text: {preview}")).size(11.0).color(app.palette.muted));
            }
        }
    });

    if let Some(edit) = pending_edit {
        app.apply_edit(doc_id, edit);
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn show_make_accessible_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(ModalState::MakeAccessible {
        mut title,
        mut language,
        mut set_title,
        mut set_language,
        mut autotag_text,
        mut autotag_forms,
        mut fix_tab_order,
        mut last_summary,
    }) = app.modal.take()
    else {
        return;
    };

    let mut close = false;
    let mut apply = false;
    let mut open_ocr = false;
    let mut open_alt = false;
    let mut run_check = false;
    let langs = ["en-US", "en-GB", "es-ES", "fr-FR", "de-DE", "ja-JP", "zh-CN"];

    egui::Window::new("Make Accessible")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(470.0)
        .show(ctx, |ui| {
            ui.label("Prepare this PDF for screen readers and accessibility standards:");
            ui.add_space(6.0);
            ui.checkbox(&mut set_title, "Set document title & display title in window bar");
            if set_title {
                ui.horizontal(|ui| {
                    ui.label("Title:");
                    ui.add(egui::TextEdit::singleline(&mut title).desired_width(340.0));
                });
            }
            ui.checkbox(&mut set_language, "Set primary document language");
            if set_language {
                ui.horizontal(|ui| {
                    ui.label("Language:");
                    egui::ComboBox::from_id_salt("a11y_lang_preset")
                        .selected_text(&language)
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for l in langs {
                                if ui.selectable_label(language == l, l).clicked() {
                                    language = l.to_string();
                                }
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut language).desired_width(110.0));
                });
            }
            ui.add_space(4.0);
            ui.checkbox(&mut autotag_text, "Auto-tag document text for reading order");
            ui.checkbox(&mut autotag_forms, "Auto-tag interactive form fields");
            ui.checkbox(&mut fix_tab_order, "Set tab order to Follow Document Structure");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Recognize Scanned Text (OCR)…").clicked() {
                    open_ocr = true;
                }
                if ui.button("Edit Figure Alt Text…").clicked() {
                    open_alt = true;
                }
            });
            if let Some(summary) = &last_summary {
                ui.add_space(4.0);
                ui.label(RichText::new(summary).size(12.0).color(app.palette.accent));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if sedge_kit::suggested_button(ui, "Apply Selected Fixes").clicked() {
                    apply = true;
                }
                if ui.button("Run Full Check").clicked() {
                    run_check = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if open_ocr {
        app.start_ocr_modal();
        return;
    }
    if open_alt {
        app.start_alt_text_modal();
        return;
    }
    if apply && let Some(id) = app.active_doc_id() {
        let mut applied = Vec::new();
        if set_title && let Some(Ok(edit)) = app.session.get(id).map(|d| d.accessibility_fix(Rule::Title, Some(&title)))
            && app.apply_edit(id, edit)
        {
            applied.push("title");
        }
        if set_language && let Some(Ok(edit)) = app.session.get(id).map(|d| d.accessibility_fix(Rule::PrimaryLanguage, Some(&language)))
            && app.apply_edit(id, edit)
        {
            applied.push("language");
        }
        if autotag_text && app.apply_edit(id, Edit::AutoTagDocument) {
            applied.push("document tags");
        }
        if autotag_forms && app.apply_edit(id, Edit::AutoTagFormFields) {
            applied.push("form tags");
        }
        if fix_tab_order {
            let pages: Vec<usize> = app.session.get(id).map(|d| (0..d.info.pages.len()).collect()).unwrap_or_default();
            if !pages.is_empty() && app.apply_edit(id, Edit::SetTabOrder { pages, order: TabOrder::Structure }) {
                applied.push("tab order");
            }
        }
        last_summary = Some(if applied.is_empty() {
            "No changes needed or edits were skipped.".to_string()
        } else {
            format!("Applied: {}.", applied.join(", "))
        });
    }
    if run_check {
        app.run_a11y_check();
        return;
    }
    if !close {
        app.modal = Some(ModalState::MakeAccessible {
            title,
            language,
            set_title,
            set_language,
            autotag_text,
            autotag_forms,
            fix_tab_order,
            last_summary,
        });
    }
}

pub fn show_alt_text_modal(app: &mut WeaveApp, ctx: &egui::Context) {
    let Some(ModalState::AltTextEditor { mut index, mut draft }) = app.modal.take() else {
        return;
    };
    let Some(doc_id) = app.active_doc_id() else { return };
    let figs = app.session.get(doc_id).map(|d| d.figures()).unwrap_or_default();
    if !figs.is_empty() {
        index = index.min(figs.len() - 1);
    }

    let mut close = false;
    let mut save = false;
    let mut decorative = false;
    let mut next_idx: Option<usize> = None;
    let mut auto_tag = false;

    egui::Window::new("Set Figure Alternate Text")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .max_width(450.0)
        .show(ctx, |ui| {
            if figs.is_empty() {
                ui.label("No <Figure> structure tags were found in this document.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if sedge_kit::suggested_button(ui, "Auto-Tag Text").clicked() {
                        auto_tag = true;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                return;
            }
            let fig = &figs[index];
            let page_lbl = fig.page.map_or_else(|| "Unknown".into(), |p| format!("Page {}", p + 1));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Figure {} of {}", index + 1, figs.len())).strong());
                ui.label(format!("· {page_lbl}"));
                let has_alt = fig.alt.as_deref().is_some_and(|s| !s.trim().is_empty());
                ui.label(RichText::new(if has_alt { "Has alt text" } else { "Missing alt text" }).color(if has_alt {
                    app.palette.accent
                } else {
                    Color32::from_rgb(200, 56, 50)
                }));
            });
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(&mut draft)
                    .hint_text("Describe the image for screen readers")
                    .desired_rows(4)
                    .desired_width(420.0),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(index > 0, egui::Button::new(format!("{} Prev", sedge_kit::icons::CARET_LEFT))).clicked() {
                    next_idx = Some(index - 1);
                }
                if ui.add_enabled(index + 1 < figs.len(), egui::Button::new(format!("Next {}", sedge_kit::icons::CARET_RIGHT))).clicked() {
                    next_idx = Some(index + 1);
                }
                if sedge_kit::suggested_button(ui, "Save Alt Text").clicked() {
                    save = true;
                }
                if ui.button("Mark Decorative").clicked() {
                    decorative = true;
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });

    if auto_tag {
        app.apply_edit(doc_id, Edit::AutoTagDocument);
    } else if save && let Some(fig) = figs.get(index) {
        let alt = non_empty(&draft);
        app.apply_edit(doc_id, Edit::SetAltText { figure: fig.obj.num, alt });
    } else if decorative && let Some(fig) = figs.get(index) {
        app.apply_edit(doc_id, Edit::MarkDecorative { figure: fig.obj.num });
        draft.clear();
    }

    if let Some(ni) = next_idx
        && let Some(fig) = figs.get(ni)
    {
        index = ni;
        draft = fig.alt.clone().unwrap_or_default();
        if let Some(p) = fig.page
            && let Some(tab) = app.active_tab.and_then(|i| app.tabs.get_mut(i))
        {
            tab.current_page = p;
            tab.scroll_to_page = Some(p);
        }
    }

    if !close {
        app.modal = Some(ModalState::AltTextEditor { index, draft });
    }
}

pub fn export_a11y_report_html(app: &mut WeaveApp) {
    let Some(doc) = app.active_doc() else { return };
    let report = app
        .active_tab
        .and_then(|i| app.tabs.get(i))
        .and_then(|t| t.a11y_report.clone())
        .or_else(|| doc.accessibility_check(&weave_a11y::Options::default()));
    let Some(report) = report else {
        app.toast("Accessibility report unavailable for this document", true);
        return;
    };
    let doc_name = doc.name.clone();
    let default_out = format!("{}-accessibility-report.html", doc_name.trim_end_matches(".pdf"));
    let Some(dest) = rfd::FileDialog::new()
        .set_file_name(&default_out)
        .add_filter("HTML Report", &["html"])
        .save_file()
    else {
        return;
    };
    let date = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let html = weave_a11y::report_html(&report, &doc_name, &date, "en", &weave_a11y::in_english);
    match write_atomic_file(&dest, html.as_bytes()) {
        Ok(()) => app.toast("Saved accessibility HTML report", false),
        Err(e) => app.toast(format!("Could not save report: {e}"), true),
    }
}
