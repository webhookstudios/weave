# Weave

A cross-platform PDF workbench in the Sedge suite for Windows, macOS, and Linux, built in Rust.

## Features

- **Tabbed Ribbon Workspace**: Task-focused ribbon (`Home`, `Convert`, `Edit`, `Review`, `Forms`, `Protect`, `Accessibility`, `Page Layout`), Quick Access bar, collapsible toolbar, multi-document tabs, and Backstage `File` hub.
- **Merge, Organize & Page Management**:
  - Combine multiple PDFs, images, and text files (including already open tabs) with per-entry page ranges and drag/button ordering.
  - Visual Page Organizer Grid with multi-select (Click / Ctrl / Shift / Odd / Even), drag-and-drop reordering, Insert Blank Page, Insert From PDF, Replace Pages, Rotate CW/CCW/180°, Duplicate, Reverse, Extract, Split, and Delete.
- **Read, Edit & Convert**:
  - Edit existing text paragraphs and embedded images, add text boxes, images, whiteout covers, and clickable hyperlinks (including automatic URL detection).
  - Add watermarks, headers, footers, Bates numbers, backgrounds, page cropping, grayscale conversion, and PDF optimization.
  - Export to Word (`.docx`), PowerPoint (`.pptx`), RTF, HTML, Markdown, Plain Text, and PNG/JPEG/TIFF images, or extract embedded images.
- **OCR & Scan Enhancement**:
  - Offline ONNX optical text recognition (`ocrs`) with one-click verified model installation (plus Tesseract fallback and scan deskew/cleanup) creating searchable or editable PDFs.
- **Review, Forms & Signing**:
  - Highlight, underline, strikethrough, squiggly, sticky notes, callouts, typewriter, stamps, freehand ink/eraser, distance/perimeter/area measurements, PDF comparison, and XFDF export/import.
  - Fill interactive AcroForm/XFA forms or design text, checkbox, radio, dropdown, list, button, and signature fields.
  - QuickSign (`Draw`, `Type`, `Upload Image`), PKCS#12 (`.p12`/`.pfx`) digital certificate signing & validation, AES-256 encryption, permanent redaction, faux-redaction auditing, and hidden-data sanitization.
- **Accessibility Suite**:
  - Guided **Make Accessible** wizard (document title, primary language, OCR, auto-tagging text & form fields, structure tab order).
  - 32-rule **Accessibility Checker** with categorized findings, jump-to-page navigation, inline quick fixes, and self-contained HTML report export.
  - **Tags & Reading Order** panel to inspect, edit, reorder, set table summaries/headers, mark artifacts, and edit figure alternate text.
  - PDF/A-2b and PDF/A-3b verification and conversion.
- **Sedge AI Assistant**:
  - Docked AI panel supporting Claude, ChatGPT, Gemini, Kimi, local Ollama models, and custom OpenAI-compatible endpoints.
  - Reads pages, searches text, inspects text blocks, runs accessibility audits, and proposes annotated edits (`add_note`, `highlight_text`, `mark_redaction`, `add_bookmark`, `set_properties`, `fill_field`, `rotate_pages`, `number_pages`, `set_alt_text`, `auto_tag_text`) applied atomically as one Undo step.
- **Sedge Design Themes**: Light, Dark, and System modes with Linen, Crisp, and Warm schemes, shared accent syncing across Sedge apps (`~/.config/webhookstudios/theme.json`).

## Building

```bash
cargo test -p sedge-kit -p weave
cargo clippy -p sedge-kit -p weave --all-targets -- -D warnings
cargo build --release -p weave
./target/release/weave --self-check
./build-deb.sh
```

## License & Attribution

Licensed under MIT or Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
See [`NOTICE`](NOTICE) and [`ATTRIBUTION.md`](ATTRIBUTION.md) for upstream PdfCraft credits and third-party library notices.
