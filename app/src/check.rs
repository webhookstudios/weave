//! Automated engine smoke verification (`--self-check`) and core unit tests.

use std::path::Path;

use weave_a11y::{Options as A11yOptions, Rule, Status};
use weave_engine::compare::OfficeFormat;
use weave_engine::export::Exporter;
use weave_engine::{
    AddedText, BorderShape, Edit, FontFamily, Markup, NewAnnotation, OverlayLook, Protection, Session, Shape, SplitBy, Style, TextAlign,
};

pub fn run_self_check(report_path: Option<&Path>) -> Result<(), String> {
    let mut sess = Session::new();
    let pdf_a = sess.create_blank(612.0, 792.0, 2).map_err(|e| format!("create_blank: {e}"))?;
    let pdf_b = sess.create_blank(612.0, 792.0, 1).map_err(|e| format!("create_blank B: {e}"))?;

    let merged = sess
        .combine(&[("a.pdf".into(), pdf_a), ("b.pdf".into(), pdf_b)])
        .map_err(|e| format!("combine: {e}"))?;

    let id = sess
        .open("check.pdf", None, merged, None)
        .map_err(|e| format!("open: {e}"))?;

    exercise_text_and_pages(&mut sess, id)?;
    let a11y_html = exercise_accessibility(&mut sess, id)?;
    exercise_annotations_and_redaction(&mut sess, id)?;
    exercise_split_and_export(&sess, id)?;
    exercise_protection(&mut sess, id)?;

    if let Some(dest) = report_path {
        std::fs::write(dest, a11y_html).map_err(|e| format!("write report {}: {e}", dest.display()))?;
    }
    Ok(())
}

fn exercise_text_and_pages(sess: &mut Session, id: weave_engine::DocId) -> Result<(), String> {
    sess.apply(
        id,
        Edit::AddText {
            page: 0,
            text: AddedText {
                rect: [72.0, 720.0, 460.0, 700.0],
                text: "Weave self-check public heading and SECRET-TOKEN".into(),
                family: FontFamily::Helvetica,
                bold: true,
                italic: false,
                size: 16.0,
                color: [0.05, 0.08, 0.12],
                ink: None,
                align: TextAlign::Left,
                char_spacing: 0.0,
                aligns: Vec::new(),
            },
        },
    )
    .map_err(|e| format!("add text: {e}"))?;

    sess.apply(
        id,
        Edit::InsertBlankPage {
            at: 1,
            width: 612.0,
            height: 792.0,
        },
    )
    .map_err(|e| format!("insert blank page: {e}"))?;
    sess.apply(id, Edit::RotatePages { pages: vec![1], degrees: 90 })
        .map_err(|e| format!("rotate: {e}"))?;
    sess.apply(id, Edit::MovePages { pages: vec![1], to: 3 })
        .map_err(|e| format!("move page: {e}"))?;
    sess.apply(id, Edit::DeletePages { pages: vec![2] })
        .map_err(|e| format!("delete page: {e}"))?;
    Ok(())
}

fn exercise_accessibility(sess: &mut Session, id: weave_engine::DocId) -> Result<String, String> {
    sess.apply(id, Edit::AutoTagText).map_err(|e| format!("autotag: {e}"))?;

    let title_edit = sess
        .get(id)
        .ok_or_else(|| "missing doc".to_string())?
        .accessibility_fix(Rule::Title, Some("Weave Self Check"))?;
    sess.apply(id, title_edit).map_err(|e| format!("fix title: {e}"))?;

    let lang_edit = sess
        .get(id)
        .ok_or_else(|| "missing doc".to_string())?
        .accessibility_fix(Rule::PrimaryLanguage, Some("en-US"))?;
    sess.apply(id, lang_edit).map_err(|e| format!("fix language: {e}"))?;

    let tab_edit = sess
        .get(id)
        .ok_or_else(|| "missing doc".to_string())?
        .accessibility_fix(Rule::TabOrder, None)?;
    sess.apply(id, tab_edit).map_err(|e| format!("fix tab order: {e}"))?;

    let doc = sess.get(id).ok_or_else(|| "missing doc".to_string())?;
    let report = doc
        .accessibility_check(&A11yOptions::default())
        .ok_or_else(|| "accessibility_check returned None".to_string())?;

    for rule in [Rule::Title, Rule::PrimaryLanguage, Rule::TabOrder, Rule::TaggedPdf] {
        let st = report.result(rule).map(|r| r.status);
        if st != Some(Status::Passed) {
            return Err(format!("expected {} to pass, got {st:?}", rule.name()));
        }
    }
    Ok(weave_a11y::report_html(&report, &doc.name, "2026-12-14", "en", &weave_a11y::in_english))
}

fn exercise_annotations_and_redaction(sess: &mut Session, id: weave_engine::DocId) -> Result<(), String> {
    let highlight_style = Style {
        color: [1.0, 0.9, 0.2],
        opacity: 0.5,
        width: 1.0,
        fill: None,
        border_color: None,
        border_shape: BorderShape::default(),
        fill_opacity: None,
        text_opacity: None,
    };
    sess.apply(
        id,
        Edit::AddAnnotation(NewAnnotation {
            page: 0,
            shape: Shape::TextMarkup {
                kind: Markup::Highlight,
                quads: vec![[72.0, 722.0, 220.0, 722.0, 72.0, 702.0, 220.0, 702.0]],
            },
            style: highlight_style,
            contents: "Check highlight".into(),
            author: "Weave".into(),
        }),
    )
    .map_err(|e| format!("highlight: {e}"))?;

    let style = Style {
        color: [0.0, 0.0, 0.0],
        opacity: 1.0,
        width: 1.0,
        fill: Some([0.0, 0.0, 0.0]),
        border_color: None,
        border_shape: BorderShape::default(),
        fill_opacity: None,
        text_opacity: None,
    };
    sess.apply(
        id,
        Edit::AddAnnotation(NewAnnotation {
            page: 0,
            shape: Shape::Redact {
                quads: vec![[70.0, 725.0, 500.0, 725.0, 70.0, 695.0, 500.0, 695.0]],
                overlay: "REDACTED".into(),
                look: OverlayLook::default(),
            },
            style,
            contents: "Redact test".into(),
            author: "Weave".into(),
        }),
    )
    .map_err(|e| format!("mark redact: {e}"))?;

    sess.apply(id, Edit::ApplyRedactions { pages: None })
        .map_err(|e| format!("apply redactions: {e}"))?;

    let doc = sess.get(id).ok_or_else(|| "missing doc".to_string())?;
    let _findings = doc.audit_redactions()?;
    let mut exporter = Exporter::new(doc);
    let text = exporter.text(0)?;
    if text.contains("SECRET-TOKEN") {
        return Err("redacted token still present in extracted page text".into());
    }
    Ok(())
}

fn exercise_split_and_export(sess: &Session, id: weave_engine::DocId) -> Result<(), String> {
    let parts = sess.split(id, &SplitBy::PageCount(1)).map_err(|e| format!("split: {e}"))?;
    if parts.is_empty() {
        return Err("split produced 0 parts".into());
    }
    let doc = sess.get(id).ok_or_else(|| "missing doc".to_string())?;
    let mut exporter = Exporter::new(doc);
    let png = exporter.png(0, 144.0)?;
    if !png.starts_with(b"\x89PNG") {
        return Err("exported image does not start with PNG signature".into());
    }
    let docx = doc.export_office(OfficeFormat::Docx);
    if !docx.starts_with(b"PK") {
        return Err("exported docx does not start with ZIP PK header".into());
    }
    Ok(())
}

fn exercise_protection(sess: &mut Session, id: weave_engine::DocId) -> Result<(), String> {
    let prot = Protection {
        open_password: Some("weave-check".into()),
        ..Default::default()
    };
    sess.apply(id, Edit::Protect(prot)).map_err(|e| format!("protect: {e}"))?;
    let saved = sess.save_bytes(id).map_err(|e| format!("save_bytes: {e}"))?;
    sess.check_save(id, &saved).map_err(|e| format!("check_save: {e}"))?;

    let mut verify_sess = Session::new();
    let reopened = verify_sess
        .open("reopened.pdf", None, saved, Some("weave-check"))
        .map_err(|e| format!("reopen protected pdf: {e}"))?;
    if verify_sess.get(reopened).is_none() {
        return Err("reopened protected document missing from session".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_cache::RenderCache;
    use crate::settings::{OcrPrefs, Settings};
    use crate::state::write_atomic_file;

    #[test]
    fn self_check_pipeline_succeeds() {
        run_self_check(None).expect("self-check pipeline should pass end to end");
    }

    #[test]
    fn quantize_dpi_snaps_into_buckets() {
        assert_eq!(RenderCache::quantize_dpi(90.0), 96);
        assert_eq!(RenderCache::quantize_dpi(2000.0), 396);
        assert_eq!(RenderCache::quantize_dpi(10.0), 24);
    }

    #[test]
    fn settings_json_roundtrip_preserves_fields() {
        let s = Settings {
            author_name: "Test Reviewer".into(),
            ribbon_collapsed: true,
            ocr: OcrPrefs {
                dpi: 200.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let json = serde_json::to_string(&s).expect("serialize settings");
        let parsed: Settings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.author_name, "Test Reviewer");
        assert!(parsed.ribbon_collapsed);
        assert!((parsed.ocr.dpi - 200.0).abs() < 0.01);
    }

    #[test]
    fn atomic_file_write_roundtrip() {
        let dir = std::env::temp_dir().join(format!("weave-test-{}", std::process::id()));
        let target = dir.join("sample.txt");
        write_atomic_file(&target, b"weave-ok").expect("write atomic file");
        let read_back = std::fs::read(&target).expect("read back");
        assert_eq!(read_back, b"weave-ok");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
