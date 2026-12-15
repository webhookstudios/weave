//! PDF-native tools exposed to the Weave AI Assistant: read PDF pages, search text, inspect
//! editable text blocks, run accessibility checks, and apply approved edits in one Undo step.

use std::sync::Arc;

use serde_json::{Value, json};
use weave_a11y::{Options as A11yOptions, Status as A11yStatus};
use weave_engine::{
    Document, Edit, FieldValue, FormFieldKind, HeaderFooter, LabelStyle, Markup, NewAnnotation, NoteIcon, OverlayLook, Shape, Style, TabOrder,
    Watermark, rect_quad,
};
use weave_render::{Annotation, DocInfo, OutlineItem, PageInfo, PageRenderer, PageText, RenderConfig, RenderRequest, RequestKind};

use crate::state::WeaveApp;

const MAX_READ_BYTES: usize = 100_000;

/// Tool definitions in Anthropic format (chat-completions providers translate from this schema).
pub fn tools_schema() -> Value {
    json!([
        {
            "name": "read_document",
            "description": "Reads metadata, bookmarks, form fields, comments, tag status, and extracted text for a 1-based page range of the active PDF. Call before summarizing or proposing edits.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "from_page": {"type": "integer", "description": "First 1-based page number to read (default 1)."},
                    "to_page": {"type": "integer", "description": "Last 1-based page number to read (default 20)."}
                },
                "additionalProperties": false
            }
        },
        {
            "name": "search_document",
            "description": "Searches text across all pages of the active PDF and returns matching 1-based page numbers with context snippets.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Text to search for."},
                    "case_sensitive": {"type": "boolean", "description": "Match exact case (default false)."},
                    "max_matches": {"type": "integer", "description": "Maximum matches to return (default 30)."}
                },
                "required": ["query"],
                "additionalProperties": false
            }
        },
        {
            "name": "check_accessibility",
            "description": "Runs Weave's 32-rule PDF/UA & WCAG accessibility checker and returns failed/manual rules, findings, and <Figure> IDs.",
            "input_schema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "inspect_text_blocks",
            "description": "Lists editable paragraph text blocks (with 0-based `block` index and text) on a 1-based PDF page so you can propose `edit_text_block`.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "page": {"type": "integer", "description": "1-based page number."}
                },
                "required": ["page"],
                "additionalProperties": false
            }
        },
        {
            "name": "propose_changes",
            "description": "Proposes PDF changes for user approval (unless auto-apply is enabled). Each change has an explanation and ordered steps applied atomically as one Undo step.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "summary": {"type": "string", "description": "One concise sentence summarizing the proposal."},
                    "changes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "explanation": {"type": "string", "description": "Plain-language explanation of this change."},
                                "steps": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "action": {
                                                "type": "string",
                                                "description": "One of: add_note, highlight_text, mark_redaction, reply_comment, add_bookmark, set_properties, fill_field, rotate_pages, move_pages, delete_pages, insert_blank_page, add_watermark, add_header_footer, number_pages, set_alt_text, mark_decorative, auto_tag_text, auto_tag_forms, set_tab_order_structure, edit_text_block."
                                            },
                                            "params": {"type": "object"}
                                        },
                                        "required": ["action"]
                                    }
                                }
                            },
                            "required": ["explanation", "steps"]
                        }
                    }
                },
                "required": ["summary", "changes"],
                "additionalProperties": false
            }
        }
    ])
}

/// Runs a non-mutating inspection tool (`read_document`, `search_document`, `check_accessibility`, `inspect_text_blocks`).
pub fn run_read_tool(app: &WeaveApp, name: &str, input: &Value) -> Result<String, String> {
    let doc = app.active_doc().ok_or_else(|| "no PDF document is open".to_owned())?;
    run_read_tool_on_doc(doc, name, input)
}

pub fn run_read_tool_on_doc(doc: &Document, name: &str, input: &Value) -> Result<String, String> {
    match name {
        "read_document" => read_document_doc(doc, input),
        "search_document" => search_document_doc(doc, input),
        "check_accessibility" => check_accessibility_doc(doc),
        "inspect_text_blocks" => inspect_text_blocks_doc(doc, input),
        other => Err(format!("unknown tool {other}")),
    }
}

fn page_text_of(doc: &Document, page: usize) -> Option<Arc<PageText>> {
    let mut renderer = PageRenderer::new(doc.display.clone(), RenderConfig::default());
    let out = renderer.render(RenderRequest {
        page,
        kind: RequestKind::Text,
        scale: 1.0,
        ..Default::default()
    });
    out.text
}

fn read_document_doc(doc: &Document, input: &Value) -> Result<String, String> {
    let total = doc.info.pages.len();
    let from = input.get("from_page").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
    let to = input.get("to_page").and_then(Value::as_u64).unwrap_or(20).max(from as u64) as usize;
    let start_idx = from.saturating_sub(1).min(total);
    let end_idx = to.min(total);
    let lang = doc.initial_view().language.unwrap_or_else(|| "(unset)".to_owned());

    let mut out = format!(
        "File: {}\nPages: {total}\nTagged: {}\nStructure tags: {}\nLanguage: {lang}\n",
        doc.name,
        doc.info.tagged,
        doc.tags().len()
    );
    append_metadata(&mut out, &doc.info);
    append_outline(&mut out, &doc.info.outline);
    append_fields(&mut out, &doc.form);
    append_comments(&mut out, &doc.info.annotations);

    out.push_str("\n--- Page Text ---\n");
    for p in start_idx..end_idx {
        let label = doc.info.pages.get(p).map_or_else(|| (p + 1).to_string(), |info| info.label.clone());
        let text = page_text_of(doc, p).map(|pt| pt.plain_text()).unwrap_or_default();
        out.push_str(&format!("\n[Page {} (label {})]\n", p + 1, label));
        if text.trim().is_empty() {
            out.push_str("(no extractable text — run OCR or Inspect)\n");
        } else {
            out.push_str(&text);
            out.push('\n');
        }
        if out.len() >= MAX_READ_BYTES {
            break;
        }
    }
    if out.len() > MAX_READ_BYTES {
        let mut cut = MAX_READ_BYTES;
        while !out.is_char_boundary(cut) {
            cut = cut.saturating_sub(1);
        }
        out.truncate(cut);
        out.push_str("\n[truncated — call read_document with a later page range]");
    }
    Ok(out)
}

fn append_metadata(out: &mut String, info: &DocInfo) {
    for (label, val) in [
        ("Title", info.title.as_deref()),
        ("Author", info.author.as_deref()),
        ("Subject", info.subject.as_deref()),
        ("Keywords", info.keywords.as_deref()),
    ] {
        if let Some(v) = val.filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("{label}: {v}\n"));
        }
    }
}

fn append_outline(out: &mut String, items: &[OutlineItem]) {
    if items.is_empty() {
        return;
    }
    out.push_str("\n--- Bookmarks ---\n");
    fn walk(out: &mut String, items: &[OutlineItem], depth: usize, left: &mut usize) {
        for item in items {
            if *left == 0 {
                return;
            }
            *left -= 1;
            let indent = "  ".repeat(depth);
            let page = item.page.map_or_else(|| "-".to_owned(), |p| format!("p.{}", p + 1));
            out.push_str(&format!("{indent}- {} ({page})\n", item.title));
            walk(out, &item.children, depth + 1, left);
        }
    }
    let mut budget = 120usize;
    walk(out, items, 0, &mut budget);
}

fn append_fields(out: &mut String, fields: &[weave_engine::FormField]) {
    if fields.is_empty() {
        return;
    }
    out.push_str("\n--- Form Fields ---\n");
    for f in fields.iter().take(60) {
        let kind = match f.kind {
            FormFieldKind::Text => "text",
            FormFieldKind::CheckBox => "checkbox",
            FormFieldKind::Radio => "radio",
            FormFieldKind::PushButton => "button",
            FormFieldKind::Combo => "combo",
            FormFieldKind::List => "list",
            FormFieldKind::Signature => "signature",
        };
        out.push_str(&format!("- {} ({kind}): {}\n", f.name, f.value.join(", ")));
    }
}

fn append_comments(out: &mut String, annots: &[Annotation]) {
    if annots.is_empty() {
        return;
    }
    out.push_str("\n--- Comments ---\n");
    for a in annots.iter().take(60) {
        let who = a.author.as_deref().unwrap_or("Unknown");
        let text = a.contents.as_deref().unwrap_or("");
        out.push_str(&format!("- [p.{} idx:{}] {} by {who}: {text}\n", a.page + 1, a.index, a.subtype));
    }
}

fn search_document_doc(doc: &Document, input: &Value) -> Result<String, String> {
    let query = input.get("query").and_then(Value::as_str).unwrap_or("").trim();
    if query.is_empty() {
        return Err("`query` is required".to_owned());
    }
    let case_sensitive = input.get("case_sensitive").and_then(Value::as_bool).unwrap_or(false);
    let max_matches = input.get("max_matches").and_then(Value::as_u64).unwrap_or(30).clamp(1, 100) as usize;

    let mut matches = Vec::new();
    for page in 0..doc.info.pages.len() {
        if matches.len() >= max_matches {
            break;
        }
        let Some(pt) = page_text_of(doc, page) else { continue };
        for range in pt.find_opts_limited(query, case_sensitive, false, max_matches - matches.len()) {
            let ctx_start = range.start.saturating_sub(24);
            let ctx_end = (range.end + 24).min(pt.glyphs.len());
            let snippet = pt.text_of(ctx_start..ctx_end).replace('\n', " ");
            matches.push(json!({ "page": page + 1, "snippet": snippet }));
            if matches.len() >= max_matches {
                break;
            }
        }
    }
    Ok(Value::Array(matches).to_string())
}

fn check_accessibility_doc(doc: &Document) -> Result<String, String> {
    let report = doc
        .accessibility_check(&A11yOptions::default())
        .ok_or_else(|| "this document couldn't be checked for accessibility".to_owned())?;
    let mut rules = Vec::new();
    for r in &report.results {
        if matches!(r.status, A11yStatus::Failed | A11yStatus::Manual) {
            let findings: Vec<Value> = r
                .findings
                .iter()
                .take(20)
                .map(|f| {
                    json!({
                        "page": f.page.map(|p| p + 1),
                        "message": f.message,
                        "object": f.object.map(|o| o.num),
                    })
                })
                .collect();
            rules.push(json!({
                "rule": r.rule.name(),
                "status": r.status.label(),
                "findings": findings,
            }));
        }
    }
    let figures: Vec<Value> = doc
        .figures()
        .into_iter()
        .take(40)
        .map(|f| json!({ "figure": f.obj.num, "page": f.page.map(|p| p + 1), "alt": f.alt }))
        .collect();
    Ok(json!({
        "failed": report.count(A11yStatus::Failed),
        "manual": report.count(A11yStatus::Manual),
        "passed": report.count(A11yStatus::Passed),
        "issues": rules,
        "figures": figures,
    })
    .to_string())
}

fn inspect_text_blocks_doc(doc: &Document, input: &Value) -> Result<String, String> {
    let page = one_based_page(input, "page", doc.info.pages.len())?;
    let blocks: Vec<Value> = doc
        .text_blocks(page)
        .into_iter()
        .enumerate()
        .take(80)
        .map(|(i, b)| json!({ "block": i, "text": b.editor_text, "size_pt": b.size }))
        .collect();
    Ok(json!({ "page": page + 1, "blocks": blocks }).to_string())
}

/// Guards against parameters naming filesystem paths so an external model can never probe local files.
pub fn reaches_out(params: &Value) -> bool {
    match params {
        Value::Object(map) => map.iter().any(|(k, v)| {
            let k = k.to_ascii_lowercase();
            (v.is_string() && ["path", "file", "folder"].iter().any(|w| k.ends_with(w))) || reaches_out(v)
        }),
        Value::Array(items) => items.iter().any(reaches_out),
        _ => false,
    }
}

/// Applies all approved proposal steps as a single atomic Undo batch on the active document.
pub fn apply_proposal(app: &mut WeaveApp, input: &Value) -> Value {
    let Some(doc_id) = app.active_doc_id() else {
        return json!({ "applied": false, "problems": [{"error": "no PDF document is open"}] });
    };
    let author = if app.settings.author_name.trim().is_empty() {
        "Weave Assistant".to_owned()
    } else {
        app.settings.author_name.clone()
    };
    let (batch_res, mut problems) = match app.session.get(doc_id) {
        Some(doc) => collect_proposal_edits(doc, input, &author),
        None => return json!({ "applied": false, "problems": [{"error": "active PDF missing"}] }),
    };
    let Some(edit) = batch_res else {
        return json!({ "applied": false, "problems": problems });
    };
    let applied = app.apply_edit(doc_id, edit);
    if !applied {
        problems.push(json!({ "action": "apply", "error": "document rejected one or more changes" }));
    }
    if problems.is_empty() {
        json!({ "applied": applied })
    } else {
        json!({ "applied": applied, "problems": problems })
    }
}

fn collect_proposal_edits(doc: &Document, input: &Value, author: &str) -> (Option<Edit>, Vec<Value>) {
    let summary = input.get("summary").and_then(Value::as_str).unwrap_or("AI Assistant edits").to_owned();
    let mut edits = Vec::new();
    let mut problems = Vec::new();

    for (c_idx, change) in input["changes"].as_array().into_iter().flatten().enumerate() {
        for step in change["steps"].as_array().into_iter().flatten() {
            let action = step.get("action").or_else(|| step.get("command")).and_then(Value::as_str).unwrap_or_default();
            let params = step.get("params").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
            if reaches_out(&params) {
                problems.push(json!({ "change": c_idx, "action": action, "error": "file or folder paths are not allowed" }));
                continue;
            }
            match build_step_edits(doc, action, &params, author) {
                Ok(mut list) => edits.append(&mut list),
                Err(err) => problems.push(json!({ "change": c_idx, "action": action, "error": err })),
            }
        }
    }

    let edit = if edits.is_empty() {
        None
    } else if edits.len() == 1 {
        Some(edits.remove(0))
    } else {
        Some(Edit::Batch { label: summary, edits })
    };
    (edit, problems)
}

fn one_based_page(params: &Value, key: &str, total: usize) -> Result<usize, String> {
    let p = params
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("`{key}` (1-based page number) is required"))? as usize;
    if p == 0 || p > total {
        return Err(format!("page {p} is out of range (1..={total})"));
    }
    Ok(p - 1)
}

fn page_list(params: &Value, total: usize) -> Result<Vec<usize>, String> {
    let arr = params.get("pages").and_then(Value::as_array).ok_or("`pages` array is required")?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let p = item.as_u64().ok_or("each item in `pages` must be a 1-based integer")? as usize;
        if p == 0 || p > total {
            return Err(format!("page {p} is out of range (1..={total})"));
        }
        out.push(p - 1);
    }
    if out.is_empty() {
        return Err("`pages` cannot be empty".to_owned());
    }
    Ok(out)
}

fn build_step_edits(doc: &Document, action: &str, params: &Value, author: &str) -> Result<Vec<Edit>, String> {
    let total = doc.info.pages.len();
    match action {
        "add_note" | "highlight_text" | "mark_redaction" | "reply_comment" => build_markup_step(doc, action, params, total, author),
        "add_bookmark" | "set_properties" | "fill_field" | "edit_text_block" => build_doc_step(doc, action, params, total),
        "rotate_pages" | "move_pages" | "delete_pages" | "insert_blank_page" | "add_watermark" | "add_header_footer" | "number_pages" => {
            build_page_step(doc, action, params, total)
        }
        "set_alt_text" | "mark_decorative" | "auto_tag_text" | "auto_tag_forms" | "set_tab_order_structure" => build_a11y_step(doc, action, params, total),
        other => Err(format!("{other} isn't a supported action")),
    }
}

fn build_markup_step(doc: &Document, action: &str, params: &Value, total: usize, author: &str) -> Result<Vec<Edit>, String> {
    match action {
        "add_note" => build_add_note(doc, params, total, author).map(|e| vec![e]),
        "highlight_text" => build_text_quad_annot(doc, params, total, author, false).map(|e| vec![e]),
        "mark_redaction" => build_text_quad_annot(doc, params, total, author, true).map(|e| vec![e]),
        "reply_comment" => {
            let page = one_based_page(params, "page", total)?;
            let index = params.get("index").and_then(Value::as_u64).ok_or("`index` (annotation index) is required")? as usize;
            let text = params.get("text").and_then(Value::as_str).ok_or("`text` is required")?.to_owned();
            Ok(vec![Edit::ReplyToAnnotation {
                page,
                index,
                text,
                author: author.to_owned(),
            }])
        }
        _ => Err("unknown markup action".into()),
    }
}

fn build_doc_step(doc: &Document, action: &str, params: &Value, total: usize) -> Result<Vec<Edit>, String> {
    match action {
        "add_bookmark" => {
            let title = params.get("title").and_then(Value::as_str).ok_or("`title` is required")?.to_owned();
            let page = one_based_page(params, "page", total)?;
            Ok(vec![Edit::AddBookmark {
                parent: Vec::new(),
                index: usize::MAX,
                title,
                page,
                left: None,
                top: None,
            }])
        }
        "set_properties" => build_set_properties(doc, params),
        "fill_field" => build_fill_field(doc, params).map(|e| vec![e]),
        "edit_text_block" => {
            let page = one_based_page(params, "page", total)?;
            let block = params.get("block").and_then(Value::as_u64).ok_or("`block` index is required")? as usize;
            let text = params.get("text").and_then(Value::as_str).ok_or("`text` is required")?.to_owned();
            Ok(vec![Edit::EditTextBlock {
                page,
                block,
                text,
                style: Default::default(),
            }])
        }
        _ => Err("unknown document action".into()),
    }
}

fn build_page_step(doc: &Document, action: &str, params: &Value, total: usize) -> Result<Vec<Edit>, String> {
    match action {
        "rotate_pages" => {
            let pages = page_list(params, total)?;
            let degrees = params.get("degrees").and_then(Value::as_i64).ok_or("`degrees` (90, -90, 180) is required")?;
            Ok(vec![Edit::RotatePages { pages, degrees }])
        }
        "move_pages" => {
            let pages = page_list(params, total)?;
            let to_1 = params.get("to").and_then(Value::as_u64).ok_or("`to` (1-based target position) is required")? as usize;
            let to = to_1.saturating_sub(1).min(total);
            Ok(vec![Edit::MovePages { pages, to }])
        }
        "delete_pages" => Ok(vec![Edit::DeletePages { pages: page_list(params, total)? }]),
        "insert_blank_page" => build_insert_blank(doc, params, total).map(|e| vec![e]),
        "add_watermark" => {
            let text = params.get("text").and_then(Value::as_str).ok_or("`text` is required")?.to_owned();
            let pages = if params.get("pages").is_some() { page_list(params, total)? } else { (0..total).collect() };
            Ok(vec![Edit::AddWatermark {
                pages,
                settings: Watermark {
                    text,
                    opacity: 0.3,
                    rotation: 45.0,
                    font_size: 48.0,
                    color: [0.5, 0.5, 0.5],
                    behind: true,
                    ..Watermark::default()
                },
                replace: true,
                file: None,
            }])
        }
        "add_header_footer" => build_header_footer_step(params, total),
        "number_pages" => build_number_pages(params, total).map(|e| vec![e]),
        _ => Err("unknown page action".into()),
    }
}

fn build_a11y_step(doc: &Document, action: &str, params: &Value, total: usize) -> Result<Vec<Edit>, String> {
    let _ = doc;
    match action {
        "set_alt_text" => {
            let figure = params.get("figure").and_then(Value::as_u64).ok_or("`figure` object number is required")? as u32;
            let alt = params.get("alt").and_then(Value::as_str).map(str::to_owned);
            Ok(vec![Edit::SetAltText { figure, alt }])
        }
        "mark_decorative" => {
            let figure = params.get("figure").and_then(Value::as_u64).ok_or("`figure` object number is required")? as u32;
            Ok(vec![Edit::MarkDecorative { figure }])
        }
        "auto_tag_text" => Ok(vec![Edit::AutoTagDocument]),
        "auto_tag_forms" => Ok(vec![Edit::AutoTagFormFields]),
        "set_tab_order_structure" => Ok(vec![Edit::SetTabOrder {
            pages: (0..total).collect(),
            order: TabOrder::Structure,
        }]),
        _ => Err("unknown accessibility action".into()),
    }
}

fn build_add_note(doc: &Document, params: &Value, total: usize, author: &str) -> Result<Edit, String> {
    let page = one_based_page(params, "page", total)?;
    let contents = params.get("text").and_then(Value::as_str).ok_or("`text` is required")?.to_owned();
    let info = doc.info.pages.get(page);
    let default_x = info.map_or(540.0, |p| (f64::from(p.width) - 54.0).max(36.0));
    let default_y = info.map_or(720.0, |p| (f64::from(p.height) - 54.0).max(36.0));
    let x = params.get("x").and_then(Value::as_f64).unwrap_or(default_x);
    let y = params.get("y").and_then(Value::as_f64).unwrap_or(default_y);
    let shape = Shape::Note { at: [x, y], icon: NoteIcon::Note };
    let style = Style::default_for(&shape);
    Ok(Edit::AddAnnotation(NewAnnotation {
        page,
        shape,
        style,
        contents,
        author: author.to_owned(),
    }))
}

fn text_quads_on_page(info: &PageInfo, pt: &PageText, range: std::ops::Range<usize>) -> Vec<[f64; 8]> {
    pt.line_rects(range)
        .into_iter()
        .map(|r| {
            let a = info.view_to_user(r[0], r[1]);
            let b = info.view_to_user(r[2], r[3]);
            rect_quad([a[0].min(b[0]) as f64, a[1].min(b[1]) as f64, a[0].max(b[0]) as f64, a[1].max(b[1]) as f64])
        })
        .collect()
}

fn build_text_quad_annot(doc: &Document, params: &Value, total: usize, author: &str, redact: bool) -> Result<Edit, String> {
    let page = one_based_page(params, "page", total)?;
    let needle = params.get("text").and_then(Value::as_str).ok_or("`text` to match is required")?;
    let note = params.get("note").and_then(Value::as_str).unwrap_or("").to_owned();
    let pt = page_text_of(doc, page).ok_or_else(|| format!("page {} has no text layer", page + 1))?;
    let ranges = pt.find(needle);
    let first = ranges.first().ok_or_else(|| format!("could not find {needle:?} on page {}", page + 1))?;
    let page_info = doc.info.pages.get(page).ok_or("page info unavailable")?;
    let quads = text_quads_on_page(page_info, &pt, first.clone());
    if quads.is_empty() {
        return Err("could not locate bounding quads for matched text".to_owned());
    }
    let shape = if redact {
        Shape::Redact {
            quads,
            overlay: note.clone(),
            look: OverlayLook::default(),
        }
    } else {
        let kind = match params.get("kind").and_then(Value::as_str).unwrap_or("highlight") {
            "underline" => Markup::Underline,
            "strikeout" => Markup::StrikeOut,
            "squiggly" => Markup::Squiggly,
            _ => Markup::Highlight,
        };
        Shape::TextMarkup { kind, quads }
    };
    let style = Style::default_for(&shape);
    Ok(Edit::AddAnnotation(NewAnnotation {
        page,
        shape,
        style,
        contents: note,
        author: author.to_owned(),
    }))
}

fn build_set_properties(doc: &Document, params: &Value) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::new();
    for (param_key, pdf_key) in [
        ("title", "Title"),
        ("author", "Author"),
        ("subject", "Subject"),
        ("keywords", "Keywords"),
    ] {
        if let Some(val) = params.get(param_key).and_then(Value::as_str) {
            edits.push(Edit::SetInfo {
                key: pdf_key.to_owned(),
                value: val.to_owned(),
            });
        }
    }
    let lang = params.get("language").and_then(Value::as_str).map(str::to_owned);
    let disp_title = params.get("display_title").and_then(Value::as_bool);
    if lang.is_some() || disp_title.is_some() {
        let mut iv = doc.initial_view();
        if let Some(l) = lang {
            iv.language = Some(l);
        }
        if let Some(dt) = disp_title {
            iv.display_title = dt;
        }
        edits.push(Edit::SetInitialView(Box::new(iv)));
    }
    if edits.is_empty() {
        return Err("provide title, author, subject, keywords, language, or display_title".to_owned());
    }
    Ok(edits)
}

fn build_fill_field(doc: &Document, params: &Value) -> Result<Edit, String> {
    let name = params.get("name").and_then(Value::as_str).ok_or("`name` is required")?.to_owned();
    let raw = params.get("value").ok_or("`value` is required")?;
    let kind = doc.form.iter().find(|f| f.name == name).map(|f| f.kind);
    let value = match (raw, kind) {
        (Value::Bool(b), _) => FieldValue::Check(*b),
        (Value::Array(arr), _) => FieldValue::Choice(arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()),
        (Value::String(s), Some(FormFieldKind::Radio)) => FieldValue::Radio(Some(s.clone())),
        (Value::String(s), Some(FormFieldKind::Combo | FormFieldKind::List)) => FieldValue::Choice(vec![s.clone()]),
        (Value::String(s), _) => FieldValue::Text(s.clone()),
        _ => return Err("`value` must be a string, boolean, or string array".to_owned()),
    };
    Ok(Edit::SetFieldValue { name, value })
}

fn build_insert_blank(doc: &Document, params: &Value, total: usize) -> Result<Edit, String> {
    let at_1 = params.get("at").and_then(Value::as_u64).unwrap_or((total + 1) as u64).max(1) as usize;
    let at = at_1.saturating_sub(1).min(total);
    let (w, h) = doc.info.pages.first().map_or((612.0, 792.0), |p| (f64::from(p.width), f64::from(p.height)));
    Ok(Edit::InsertBlankPage { at, width: w, height: h })
}

fn build_header_footer_step(params: &Value, total: usize) -> Result<Vec<Edit>, String> {
    let footer_center = params
        .get("footer_center")
        .and_then(Value::as_str)
        .unwrap_or("Page <<1>> of <<n>>")
        .to_owned();
    let header_center = params.get("header_center").and_then(Value::as_str).unwrap_or("").to_owned();
    let pages = if params.get("pages").is_some() { page_list(params, total)? } else { (0..total).collect() };
    Ok(vec![Edit::AddHeaderFooter {
        pages,
        settings: HeaderFooter {
            text: [
                String::new(),
                header_center,
                String::new(),
                String::new(),
                footer_center,
                String::new(),
            ],
            font_size: 9.0,
            color: [0.2, 0.2, 0.2],
            ..HeaderFooter::default()
        },
        replace: true,
    }])
}

fn build_number_pages(params: &Value, total: usize) -> Result<Edit, String> {
    let from = one_based_page(params, "from", total)?;
    let to = one_based_page(params, "to", total)?.max(from);
    let style = match params.get("style").and_then(Value::as_str).unwrap_or("decimal") {
        "roman_lower" => LabelStyle::LowerRoman,
        "roman_upper" => LabelStyle::UpperRoman,
        "alpha_lower" => LabelStyle::LowerAlpha,
        "alpha_upper" => LabelStyle::UpperAlpha,
        _ => LabelStyle::Decimal,
    };
    let prefix = params.get("prefix").and_then(Value::as_str).unwrap_or("").to_owned();
    let start = params.get("start").and_then(Value::as_u64).unwrap_or(1).max(1) as u32;
    Ok(Edit::NumberPages {
        from,
        to,
        style,
        prefix,
        first: start,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use weave_engine::Session;

    #[test]
    fn reaches_out_blocks_paths() {
        assert!(reaches_out(&json!({"file_path": "/etc/passwd"})));
        assert!(reaches_out(&json!({"nested": [{"target_folder": "/tmp"}]})));
        assert!(!reaches_out(&json!({"page": 1, "text": "Review notes"})));
    }

    #[test]
    fn tools_schema_is_valid() {
        let schema = tools_schema();
        let arr = schema.as_array().expect("tools array");
        assert_eq!(arr.len(), 5);
        assert!(arr.iter().any(|t| t["name"] == "read_document"));
        assert!(arr.iter().any(|t| t["name"] == "propose_changes"));
    }

    #[test]
    fn read_and_apply_proposal_end_to_end() {
        let mut sess = Session::new();
        let pdf = sess.create_blank(612.0, 792.0, 2).expect("blank pdf");
        let id = sess.open("sample.pdf", None, pdf, None).expect("open pdf");

        let read_out = run_read_tool_on_doc(sess.get(id).expect("doc"), "read_document", &json!({"from_page": 1, "to_page": 2}))
            .expect("read_document");
        assert!(read_out.contains("Pages: 2"));

        let proposal = json!({
            "summary": "Set title, language, bookmark, note, and structure tab order",
            "changes": [
                {
                    "explanation": "Set PDF title and language",
                    "steps": [
                        {"action": "set_properties", "params": {"title": "AI Proposal Doc", "language": "en-US", "display_title": true}}
                    ]
                },
                {
                    "explanation": "Add bookmark, note, and tab order",
                    "steps": [
                        {"action": "add_bookmark", "params": {"title": "Overview", "page": 1}},
                        {"action": "add_note", "params": {"page": 1, "text": "Check summary"}},
                        {"action": "set_tab_order_structure", "params": {}}
                    ]
                }
            ]
        });

        let (batch, problems) = collect_proposal_edits(sess.get(id).expect("doc"), &proposal, "Tester");
        assert!(problems.is_empty(), "unexpected problems: {problems:?}");
        sess.apply(id, batch.expect("batch edit")).expect("apply batch");

        let doc = sess.get(id).expect("doc");
        assert_eq!(doc.info_value("Title").as_deref(), Some("AI Proposal Doc"));
        assert_eq!(doc.initial_view().language.as_deref(), Some("en-US"));
        assert_eq!(doc.info.outline.len(), 1);
        assert_eq!(doc.info.annotations.len(), 1);
    }
}
