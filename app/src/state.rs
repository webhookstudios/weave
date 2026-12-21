//! Application state, multi-tab document lifecycle, edits, and background jobs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use egui::Context;
use sedge_kit::Palette;
use weave_engine::export::ImageFormat;
use weave_engine::{
    DocId, Document, Edit, Protection, Session, SignatureInfo,
    compare::Comparison,
    ocr::OcrPage,
    pdfa,
};
use weave_render::OpenError;

use crate::render_cache::RenderCache;
use crate::settings::{Paths, SavedSignature, Settings, SidebarTab, ViewMode, ZoomMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonTab {
    Home,
    Convert,
    Edit,
    Review,
    Forms,
    Protect,
    Accessibility,
    PageLayout,
}

impl RibbonTab {
    pub const ALL: [Self; 8] = [
        Self::Home,
        Self::Convert,
        Self::Edit,
        Self::Review,
        Self::Forms,
        Self::Protect,
        Self::Accessibility,
        Self::PageLayout,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Convert => "Convert",
            Self::Edit => "Edit",
            Self::Review => "Review",
            Self::Forms => "Forms",
            Self::Protect => "Protect",
            Self::Accessibility => "Accessibility",
            Self::PageLayout => "Page Layout",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Rectangle,
    Oval,
    Line,
    Arrow,
    Cloud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureKind {
    Distance,
    Perimeter,
    Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewFieldKind {
    Text,
    Date,
    CheckBox,
    Radio,
    Combo,
    List,
    Button,
    Image,
    Signature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolLaunch {
    OrganizePages,
    AddComments,
    PrepareForm,
    EditPdf,
    ProtectPdf,
    FillSign,
    CombineFiles,
    RedactPdf,
    ScanOcr,
    CompressPdf,
    AddStamp,
    UseCertificate,
    PrintProduction,
    MeasureObjects,
    CompareFiles,
    GuidedActions,
    PrepareAccessibility,
    ApplyStandards,
    SearchIndex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTool {
    Hand,
    SelectText,
    EditContent,
    TypeText,
    AddTextBox,
    Highlight,
    Underline,
    Strikeout,
    Squiggly,
    StickyNote,
    Callout,
    Shape(ShapeKind),
    Ink,
    Eraser,
    Stamp(weave_engine::StampKind),
    Measure(MeasureKind),
    AddLink,
    CreateField(NewFieldKind),
    QuickSign(u64),
    FillMark(weave_engine::FillMark),
    FillDate,
    DigitalSignArea,
    RedactMark,
    Whiteout,
    CropBox,
}

impl ActiveTool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hand => "Hand",
            Self::SelectText => "Select Text",
            Self::EditContent => "Edit Content",
            Self::TypeText => "Type Text",
            Self::AddTextBox => "Text Box",
            Self::Highlight => "Highlight",
            Self::Underline => "Underline",
            Self::Strikeout => "Strikeout",
            Self::Squiggly => "Squiggly",
            Self::StickyNote => "Sticky Note",
            Self::Callout => "Callout",
            Self::Shape(ShapeKind::Rectangle) => "Rectangle",
            Self::Shape(ShapeKind::Oval) => "Oval",
            Self::Shape(ShapeKind::Line) => "Line",
            Self::Shape(ShapeKind::Arrow) => "Arrow",
            Self::Shape(ShapeKind::Cloud) => "Cloud",
            Self::Ink => "Draw",
            Self::Eraser => "Eraser",
            Self::Stamp(_) => "Stamp",
            Self::Measure(MeasureKind::Distance) => "Distance",
            Self::Measure(MeasureKind::Perimeter) => "Perimeter",
            Self::Measure(MeasureKind::Area) => "Area",
            Self::AddLink => "Add Link",
            Self::CreateField(_) => "Add Field",
            Self::QuickSign(_) => "QuickSign",
            Self::FillMark(m) => m.label(),
            Self::FillDate => "Date",
            Self::DigitalSignArea => "Digital Signature",
            Self::RedactMark => "Mark Redaction",
            Self::Whiteout => "Whiteout",
            Self::CropBox => "Crop Pages",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TextSelection {
    pub page: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub page: usize,
    pub glyph_range: std::ops::Range<usize>,
    pub snippet: String,
}

#[derive(Clone, Debug)]
pub enum EditTarget {
    Block { page: usize, block: usize },
    AddedText { page: usize, index: usize },
}

#[derive(Clone, Debug)]
pub struct InlineTextEdit {
    pub target: EditTarget,
    pub text: String,
    pub rect_view: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct TagDraft {
    pub kind: String,
    pub title: String,
    pub alt: String,
    pub actual_text: String,
    pub language: String,
    pub summary: String,
    pub scope: String,
}

pub struct DocTab {
    pub doc_id: DocId,
    pub view_mode: ViewMode,
    pub zoom_mode: ZoomMode,
    pub zoom: f32,
    pub current_page: usize,
    pub scroll_to_page: Option<usize>,
    pub view_rotation: i64,
    pub selected_pages: BTreeSet<usize>,
    pub text_selection: Option<TextSelection>,
    pub editing: Option<InlineTextEdit>,
    pub selected_annot: Option<(usize, usize)>,
    pub selected_added: Option<(usize, usize)>,
    pub selected_field: Option<String>,
    pub search_query: String,
    pub search_case: bool,
    pub search_whole_word: bool,
    pub search_hits: Vec<SearchHit>,
    pub active_hit: usize,
    pub highlight_fields: bool,
    pub active_form_field: Option<(String, String)>,
    pub comment_filter: CommentFilter,
    pub reply_draft: String,
    pub drag_state: Option<CanvasDrag>,
    pub organizer_drag: Option<usize>,
    pub a11y_report: Option<weave_a11y::Report>,
    pub selected_tag: Option<weave_cos::ObjRef>,
    pub tag_draft: TagDraft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentFilter {
    All,
    Highlights,
    Notes,
    Shapes,
    Stamps,
}

#[derive(Clone, Debug)]
pub enum CanvasDrag {
    SelectText { page: usize, anchor: usize },
    Box { page: usize, start: [f32; 2], end: [f32; 2] },
    Ink { page: usize, points: Vec<[f32; 2]> },
    MoveAnnot {
        page: usize,
        index: usize,
        start_screen: [f32; 2],
        cur_screen: [f32; 2],
    },
    ResizeAnnot {
        page: usize,
        index: usize,
        orig_rect: [f64; 4],
        start_screen: [f32; 2],
        cur_screen: [f32; 2],
    },
}

impl DocTab {
    pub fn new(doc_id: DocId, settings: &Settings) -> Self {
        Self {
            doc_id,
            view_mode: settings.default_view,
            zoom_mode: settings.default_zoom,
            zoom: 1.0,
            current_page: 0,
            scroll_to_page: None,
            view_rotation: 0,
            selected_pages: BTreeSet::new(),
            text_selection: None,
            editing: None,
            selected_annot: None,
            selected_added: None,
            selected_field: None,
            search_query: String::new(),
            search_case: false,
            search_whole_word: false,
            search_hits: Vec::new(),
            active_hit: 0,
            highlight_fields: true,
            active_form_field: None,
            comment_filter: CommentFilter::All,
            reply_draft: String::new(),
            drag_state: None,
            organizer_drag: None,
            a11y_report: None,
            selected_tag: None,
            tag_draft: TagDraft::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackstageSection {
    Start,
    Create,
    Export,
    Properties,
    Preferences,
    Shortcuts,
    Credits,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub expires_at: f64,
}

#[derive(Clone, Debug)]
pub struct CombineEntry {
    pub path: PathBuf,
    pub name: String,
    pub range: String,
    pub pages: Option<usize>,
    pub in_memory: Option<Arc<Vec<u8>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Docx,
    Pptx,
    Rtf,
    Html,
    Markdown,
    PlainText,
    Images,
    ExtractImages,
}

impl ExportKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Docx => "Word (.docx)",
            Self::Pptx => "PowerPoint (.pptx)",
            Self::Rtf => "Rich Text (.rtf)",
            Self::Html => "HTML (.html)",
            Self::Markdown => "Markdown (.md)",
            Self::PlainText => "Plain Text (.txt)",
            Self::Images => "Page Images (PNG/JPEG/TIFF)",
            Self::ExtractImages => "Extract Embedded Images",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ModalState {
    PasswordPrompt {
        path: Option<PathBuf>,
        name: String,
        bytes: Arc<Vec<u8>>,
        password: String,
        error: Option<String>,
    },
    NewBlank {
        preset: usize,
        width_pt: f64,
        height_pt: f64,
        pages: usize,
    },
    Combine {
        items: Vec<CombineEntry>,
        output_name: String,
    },
    Export {
        kind: ExportKind,
        dpi: f64,
        image_format: ImageFormat,
        page_range: String,
    },
    Split {
        mode: SplitMode,
        every_n: usize,
        parts_n: usize,
        custom_ranges: String,
    },
    Ocr {
        range_mode: OcrRangeMode,
        custom_range: String,
        output_editable: bool,
        engine: usize,
        dpi: f32,
        skip_text: bool,
        auto_rotate: bool,
        deskew: bool,
        denoise: bool,
        binarize: bool,
    },
    QuickSignManager {
        tab: QuickSignTab,
        label: String,
        is_initials: bool,
        typed_text: String,
        strokes: Vec<Vec<[f32; 2]>>,
        cur_stroke: Vec<[f32; 2]>,
        color: [f32; 3],
        uploaded_png: Option<(Vec<u8>, u32, u32)>,
        error: Option<String>,
    },
    DigitalSign {
        mode: SignMode,
        page: usize,
        rect: Option<[f64; 4]>,
        selected_sig: Option<u64>,
        quick_text: String,
        lock_into_page: bool,
        p12_path: String,
        password: String,
        reason: String,
        location: String,
        contact: String,
        certify: Option<u8>,
        visible: bool,
        error: Option<String>,
    },
    Security {
        open_pw: String,
        owner_pw: String,
        require_open: bool,
        require_perms: bool,
        printing: usize,
        changes: usize,
        copy: bool,
        accessibility: bool,
        error: Option<String>,
    },
    UnlockOwner {
        password: String,
        error: Option<String>,
    },
    Watermark {
        text: String,
        opacity: f32,
        rotation: f32,
        font_size: f32,
        color: [f32; 3],
        behind: bool,
        range: String,
    },
    HeaderFooter {
        text: [String; 6],
        font_size: f32,
        color: [f32; 3],
        shrink: bool,
        start_number: u32,
        range: String,
    },
    Background {
        color: [f32; 3],
        opacity: f32,
        range: String,
    },
    Crop {
        top: f64,
        bottom: f64,
        left: f64,
        right: f64,
        all_pages: bool,
    },
    Optimize {
        target_dpi: f32,
        drop_metadata: bool,
        drop_bookmarks: bool,
        drop_attachments: bool,
        last_report: Option<(usize, usize, usize)>,
    },
    RedactAudit {
        findings: Vec<weave_audit::AuditFinding>,
        error: Option<String>,
    },
    Compare {
        other_path: String,
        result: Option<Comparison>,
        error: Option<String>,
    },
    Preflight {
        level: usize,
        issues: Vec<weave_preflight::Issue>,
        a11y_report: Option<weave_a11y::Report>,
    },
    MakeAccessible {
        title: String,
        language: String,
        set_title: bool,
        set_language: bool,
        autotag_text: bool,
        autotag_forms: bool,
        fix_tab_order: bool,
        last_summary: Option<String>,
    },
    AltTextEditor {
        index: usize,
        draft: String,
    },
    Print {
        range: String,
        copies: u32,
        grayscale: bool,
        raster: bool,
        dpi: f64,
        status: Option<String>,
    },
    Properties,
    StickyNoteInput {
        page: usize,
        at_user: [f64; 2],
        text: String,
    },
    TypeTextInput {
        page: usize,
        at_user: [f64; 2],
        is_box: bool,
        text: String,
        font_size: f64,
    },
    LinkInput {
        page: usize,
        rect_user: [f64; 4],
        url: String,
        dest_page: usize,
        is_url: bool,
    },
    CloseConfirm {
        tab_index: usize,
    },
    BookmarkAdd {
        page: usize,
        title: String,
    },
    StampPalette,
    RemoveHidden {
        counts: Vec<(weave_engine::Hidden, usize)>,
        selected: [bool; 9],
    },
    FindRedact {
        query: String,
        case_sensitive: bool,
        whole_word: bool,
        match_count: Option<usize>,
        status: Option<String>,
    },
    PrintProduction {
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
    },
    MeasureScale {
        units_per_inch: f64,
        unit: String,
        precision: u8,
        status: Option<String>,
    },
    GuidedActions {
        selected_idx: usize,
        custom_steps: Vec<weave_engine::actions::Step>,
        add_step_idx: usize,
        log: Vec<String>,
        error: Option<String>,
    },
    SearchIndex {
        query: String,
        stats: Option<(usize, usize, usize)>,
        hits: Vec<(usize, usize)>,
        folder_query: String,
        folder_hits: Vec<(PathBuf, String, Vec<usize>)>,
        status: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitMode {
    EveryN,
    Parts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcrRangeMode {
    All,
    Current,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickSignTab {
    Draw,
    Type,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignMode {
    Normal,
    Certificate,
}

pub enum JobKind {
    Ocr {
        doc_id: DocId,
        generation: u64,
        pages: Vec<OcrPage>,
        editable: bool,
    },
    OcrModelDownload,
    Combine {
        name: String,
        bytes: Arc<Vec<u8>>,
    },
    ExportOffice {
        path: PathBuf,
        bytes: Vec<u8>,
    },
    ExportImages {
        dir: PathBuf,
        count: usize,
    },
    Optimize {
        doc_id: DocId,
        bytes: Arc<Vec<u8>>,
        orig_len: usize,
        merged: usize,
    },
    GuidedActionDoc {
        doc_id: DocId,
        bytes: Arc<Vec<u8>>,
        log: Vec<String>,
    },
    GuidedActionBatch {
        out_dir: PathBuf,
        results: Vec<(String, Result<Vec<String>, String>)>,
    },
    FolderSearch {
        hits: Vec<(PathBuf, String, Vec<usize>)>,
        scanned: usize,
    },
}

pub struct BackgroundJob {
    pub label: String,
    pub rx: mpsc::Receiver<Result<JobKind, String>>,
}

pub struct WeaveApp {
    pub paths: Paths,
    pub settings: Settings,
    pub palette: Palette,
    pub session: Session,
    pub tabs: Vec<DocTab>,
    pub active_tab: Option<usize>,
    pub backstage_open: bool,
    pub backstage_section: BackstageSection,
    pub ribbon_tab: RibbonTab,
    pub ribbon_collapsed: bool,
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub sidebar_width: f32,
    pub inspector_open: bool,
    pub assistant_open: bool,
    pub tool: ActiveTool,
    pub markup_color: [f32; 3],
    pub stroke_width: f64,
    pub text_size: f64,
    pub text_family: weave_engine::FontFamily,
    pub text_bold: bool,
    pub text_italic: bool,
    pub render_cache: RenderCache,
    pub toasts: Vec<Toast>,
    pub modal: Option<ModalState>,
    pub jobs: Vec<BackgroundJob>,
    pub now_secs_ui: f64,
    pub quit_confirmed: bool,
    pub measure_scale: weave_engine::measure::Scale,
    pub pending_tool: Option<ToolLaunch>,
    /// Keeps Weave in the shared Sedge look (webhookstudios/theme.json).
    pub follower: sedge_kit::shared::Follower,
}

impl WeaveApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_files: Vec<PathBuf>) -> Self {
        let paths = Paths::get();
        let existed = paths.config.exists();
        let mut settings = Settings::load(&paths.config);
        const ID: &str = "io.github.webhookstudios.Weave";
        if !settings.apply_to_all && sedge_kit::shared::load_follow(ID).is_none() {
            sedge_kit::shared::save_follow(ID, "Weave", false); // turned off in an older Weave
        }
        let follower = sedge_kit::shared::Follower::new(ID, "Weave", &mut settings.theme, &mut settings.scheme, &mut settings.accent, existed);
        sedge_kit::install_fonts(&cc.egui_ctx);
        let system_dark = cc.egui_ctx.system_theme().is_some_and(|t| t == egui::Theme::Dark);
        let palette = Palette::resolve(&settings.theme, &settings.scheme, &settings.accent, system_dark);
        sedge_kit::apply(&cc.egui_ctx, &palette);

        let mut app = Self {
            paths,
            ribbon_collapsed: settings.ribbon_collapsed,
            sidebar_open: settings.sidebar_open,
            sidebar_tab: settings.sidebar_tab,
            sidebar_width: settings.sidebar_width.clamp(210.0, 420.0),
            assistant_open: settings.assistant_open,
            settings,
            palette,
            session: Session::new(),
            tabs: Vec::new(),
            active_tab: None,
            backstage_open: true,
            backstage_section: BackstageSection::Start,
            ribbon_tab: RibbonTab::Home,
            inspector_open: false,
            tool: ActiveTool::SelectText,
            markup_color: [1.0, 0.9, 0.2],
            stroke_width: 2.0,
            text_size: 12.0,
            text_family: weave_engine::FontFamily::Helvetica,
            text_bold: false,
            text_italic: false,
            render_cache: RenderCache::new(),
            toasts: Vec::new(),
            modal: None,
            jobs: Vec::new(),
            now_secs_ui: 0.0,
            quit_confirmed: false,
            measure_scale: weave_engine::measure::Scale::default(),
            pending_tool: None,
            follower,
        };

        for path in initial_files {
            app.open_path(&path);
        }
        app
    }

    pub fn apply_theme(&mut self, ctx: &Context) {
        let system_dark = ctx.system_theme().is_some_and(|t| t == egui::Theme::Dark);
        self.palette = Palette::resolve(&self.settings.theme, &self.settings.scheme, &self.settings.accent, system_dark);
        sedge_kit::apply(ctx, &self.palette);
        self.settings.save(&self.paths.config);
    }

    pub fn toast(&mut self, message: impl Into<String>, is_error: bool) {
        let msg = message.into();
        self.toasts.push(Toast {
            message: msg,
            is_error,
            expires_at: self.now_secs_ui + if is_error { 6.0 } else { 3.5 },
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn active_doc_id(&self) -> Option<DocId> {
        self.active_tab.and_then(|i| self.tabs.get(i)).map(|t| t.doc_id)
    }

    pub fn active_doc(&self) -> Option<&Document> {
        self.active_doc_id().and_then(|id| self.session.get(id))
    }

    pub fn open_path(&mut self, path: &Path) {
        if let Some(existing) = self.tabs.iter().position(|t| {
            self.session
                .get(t.doc_id)
                .and_then(|d| d.path.as_deref())
                .is_some_and(|p| Path::new(p) == path)
        }) {
            self.active_tab = Some(existing);
            self.backstage_open = false;
            return;
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => Arc::new(b),
            Err(e) => {
                self.toast(format!("Could not read {}: {e}", path.display()), true);
                return;
            }
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Document.pdf".to_string());
        let path_str = path.to_string_lossy().into_owned();
        let is_pdf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

        if is_pdf {
            self.open_pdf_bytes(name, Some(path_str), bytes, None);
        } else {
            match self.session.convert_to_pdf(&name, &bytes) {
                Ok((_, pdf_bytes)) => {
                    let pdf_name = format!("{}.pdf", name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s));
                    match self.session.open_new(pdf_name, pdf_bytes) {
                        Ok(id) => self.push_tab(id, Some(path)),
                        Err(e) => self.toast(format!("Could not open {name}: {e}"), true),
                    }
                }
                Err(e) => self.toast(format!("Could not convert {name}: {e}"), true),
            }
        }
    }

    pub fn open_pdf_bytes(&mut self, name: String, path: Option<String>, bytes: Arc<Vec<u8>>, password: Option<&str>) {
        match self.session.open(name.clone(), path.clone(), bytes.clone(), password) {
            Ok(id) => {
                let path_ref = path.as_deref().map(Path::new);
                self.push_tab(id, path_ref);
            }
            Err(OpenError::NeedsPassword | OpenError::WrongPassword) => {
                let err = password.map(|_| "Incorrect password. Please try again.".to_string());
                self.modal = Some(ModalState::PasswordPrompt {
                    path: path.map(PathBuf::from),
                    name,
                    bytes,
                    password: String::new(),
                    error: err,
                });
            }
            Err(e) => self.toast(format!("Could not open {name}: {e}"), true),
        }
    }

    fn push_tab(&mut self, id: DocId, path: Option<&Path>) {
        if let Some(p) = path {
            let now = self.session.now_secs();
            self.settings.record_recent(p, now);
            self.settings.save(&self.paths.config);
        }
        let tab = DocTab::new(id, &self.settings);
        self.tabs.push(tab);
        self.active_tab = Some(self.tabs.len() - 1);
        self.backstage_open = false;
        if let Some(tool) = self.pending_tool.take() {
            self.launch_tool(tool);
        }
    }

    pub fn create_blank_pdf(&mut self, width_pt: f64, height_pt: f64, pages: usize) {
        match self.session.create_blank(width_pt, height_pt, pages.max(1)) {
            Ok(bytes) => match self.session.open_new("Untitled.pdf", bytes) {
                Ok(id) => self.push_tab(id, None),
                Err(e) => self.toast(format!("Could not open blank document: {e}"), true),
            },
            Err(e) => self.toast(format!("Could not create blank PDF: {e}"), true),
        }
    }

    pub fn create_from_images_dialog(&mut self) {
        let Some(files) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "gif", "webp"])
            .pick_files()
        else {
            return;
        };
        let mut images = Vec::new();
        for f in files {
            if let Ok(data) = std::fs::read(&f) {
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                images.push((name, data));
            }
        }
        if images.is_empty() {
            return;
        }
        match self.session.create_from_images(&images) {
            Ok(bytes) => match self.session.open_new("Images.pdf", bytes) {
                Ok(id) => self.push_tab(id, None),
                Err(e) => self.toast(format!("Open failed: {e}"), true),
            },
            Err(e) => self.toast(format!("Create from images failed: {e}"), true),
        }
    }

    pub fn open_file_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("PDF & Supported Files", &["pdf", "png", "jpg", "jpeg", "txt"])
            .pick_files()
        {
            for path in files {
                self.open_path(&path);
            }
        }
    }

    pub fn save_active(&mut self) -> bool {
        let Some(id) = self.active_doc_id() else { return false };
        let existing_path = self.session.get(id).and_then(|d| d.path.clone());
        match existing_path {
            Some(p) => self.save_doc_to(id, Path::new(&p)),
            None => self.save_active_as(),
        }
    }

    pub fn save_active_as(&mut self) -> bool {
        let Some(id) = self.active_doc_id() else { return false };
        let default_name = self
            .session
            .get(id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "Document.pdf".to_string());
        let Some(dest) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF Document", &["pdf"])
            .save_file()
        else {
            return false;
        };
        self.save_doc_to(id, &dest)
    }

    pub fn save_doc_to(&mut self, id: DocId, dest: &Path) -> bool {
        if self.settings.lock_fill_sign_on_save
            && self.session.apply(id, Edit::FlattenFillSign).is_ok()
        {
            self.render_cache.invalidate_doc(id);
        }
        let bytes = match self.session.save_bytes(id) {
            Ok(b) => b,
            Err(e) => {
                self.toast(format!("Save failed: {e}"), true);
                return false;
            }
        };
        if let Err(e) = self.session.check_save(id, &bytes) {
            self.toast(format!("Save integrity check failed: {e}"), true);
            return false;
        }
        if let Err(e) = write_atomic_file(dest, &bytes) {
            self.toast(format!("Could not write {}: {e}", dest.display()), true);
            return false;
        }
        let path_str = dest.to_string_lossy().into_owned();
        if let Err(e) = self.session.mark_saved(id, bytes, Some(path_str)) {
            self.toast(format!("Saved to disk, but refresh failed: {e}"), true);
            return false;
        }
        self.render_cache.invalidate_doc(id);
        let now = self.session.now_secs();
        self.settings.record_recent(dest, now);
        self.settings.save(&self.paths.config);
        self.toast(format!("Saved {}", dest.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()), false);
        true
    }

    pub fn apply_edit(&mut self, id: DocId, edit: Edit) -> bool {
        match self.session.apply(id, edit) {
            Ok(()) => {
                self.render_cache.invalidate_doc(id);
                let doc_meta = self.session.get(id).map(|doc| {
                    let notices: Vec<String> = doc.edit_notices.iter().map(ToString::to_string).collect();
                    (notices, doc.info.pages.len())
                });
                if let Some((notices, count)) = doc_meta {
                    for n in notices {
                        self.toast(n, false);
                    }
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == id) {
                        if count > 0 && tab.current_page >= count {
                            tab.current_page = count - 1;
                        }
                        tab.selected_pages.retain(|&p| p < count);
                        tab.a11y_report = None;
                        tab.selected_tag = None;
                    }
                }
                true
            }
            Err(e) => {
                self.toast(e.to_string(), true);
                false
            }
        }
    }

    pub fn undo(&mut self) {
        let Some(id) = self.active_doc_id() else { return };
        match self.session.undo(id) {
            Ok(_) => {
                self.render_cache.invalidate_doc(id);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == id) {
                    tab.a11y_report = None;
                    tab.selected_tag = None;
                }
            }
            Err(e) => self.toast(format!("Undo failed: {e}"), true),
        }
    }

    pub fn redo(&mut self) {
        let Some(id) = self.active_doc_id() else { return };
        match self.session.redo(id) {
            Ok(_) => {
                self.render_cache.invalidate_doc(id);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == id) {
                    tab.a11y_report = None;
                    tab.selected_tag = None;
                }
            }
            Err(e) => self.toast(format!("Redo failed: {e}"), true),
        }
    }

    pub fn request_close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else { return };
        let dirty = self.session.get(tab.doc_id).is_some_and(|d| d.dirty);
        if dirty {
            self.modal = Some(ModalState::CloseConfirm { tab_index: index });
        } else {
            self.force_close_tab(index);
        }
    }

    pub fn force_close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        self.render_cache.invalidate_doc(tab.doc_id);
        self.session.close(tab.doc_id);
        if self.tabs.is_empty() {
            self.active_tab = None;
            self.backstage_open = true;
            self.backstage_section = BackstageSection::Start;
        } else if let Some(cur) = self.active_tab {
            if cur >= self.tabs.len() {
                self.active_tab = Some(self.tabs.len() - 1);
            } else if cur > index {
                self.active_tab = Some(cur - 1);
            }
        }
    }

    pub fn poll_jobs(&mut self, ctx: &Context) {
        let mut finished = Vec::new();
        for i in (0..self.jobs.len()).rev() {
            if let Ok(res) = self.jobs[i].rx.try_recv() {
                let job = self.jobs.remove(i);
                finished.push((job.label, res));
            }
        }
        for (label, res) in finished {
            match res {
                Ok(kind) => self.handle_job_done(kind),
                Err(err) => self.toast(format!("{label}: {err}"), true),
            }
            ctx.request_repaint();
        }
        if !self.jobs.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }

    fn handle_job_done(&mut self, kind: JobKind) {
        match kind {
            JobKind::Ocr {
                doc_id,
                generation,
                pages,
                editable,
            } => self.finish_ocr_job(doc_id, generation, pages, editable),
            JobKind::OcrModelDownload => {
                self.toast("OCR models installed and ready", false);
            }
            JobKind::Combine { name, bytes } => match self.session.open_new(name, bytes) {
                Ok(id) => {
                    self.push_tab(id, None);
                    self.toast("Combined PDF created", false);
                }
                Err(e) => self.toast(format!("Could not open combined PDF: {e}"), true),
            },
            JobKind::ExportOffice { path, bytes } => match write_atomic_file(&path, &bytes) {
                Ok(()) => self.toast(format!("Exported {}", path.display()), false),
                Err(e) => self.toast(format!("Export write failed: {e}"), true),
            },
            JobKind::ExportImages { dir, count } => {
                self.toast(format!("Exported {count} file(s) to {}", dir.display()), false);
            }
            JobKind::Optimize {
                doc_id,
                bytes,
                orig_len,
                merged,
            } => {
                let new_len = bytes.len();
                match self.session.open_new("Optimized.pdf", bytes) {
                    Ok(new_id) => {
                        let _ = doc_id;
                        self.push_tab(new_id, None);
                        let saved_pct = if orig_len > 0 && new_len < orig_len {
                            ((orig_len - new_len) * 100) / orig_len
                        } else {
                            0
                        };
                        self.toast(
                            format!("Optimized PDF opened in new tab ({saved_pct}% smaller, {merged} shared objects merged)"),
                            false,
                        );
                    }
                    Err(e) => self.toast(format!("Could not open optimized PDF: {e}"), true),
                }
            }
            JobKind::GuidedActionDoc { doc_id, bytes, log } => {
                let name = self
                    .session
                    .get(doc_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| "ActionResult.pdf".to_string());
                match self.session.open_new(format!("Action_{name}"), bytes) {
                    Ok(new_id) => {
                        self.push_tab(new_id, None);
                        self.toast(format!("Guided action completed ({} step(s))", log.len()), false);
                    }
                    Err(e) => self.toast(format!("Could not open processed PDF: {e}"), true),
                }
                if let Some(ModalState::GuidedActions { log: m_log, error, .. }) = &mut self.modal {
                    *m_log = log;
                    *error = None;
                }
            }
            JobKind::GuidedActionBatch { out_dir, results } => {
                let ok_count = results.iter().filter(|(_, r)| r.is_ok()).count();
                self.toast(format!("Batch finished: {ok_count}/{} file(s) saved to {}", results.len(), out_dir.display()), false);
                if let Some(ModalState::GuidedActions { log, .. }) = &mut self.modal {
                    log.clear();
                    for (fname, res) in results {
                        match res {
                            Ok(steps) => log.push(format!("Done: {fname}: {}", steps.join(", "))),
                            Err(e) => log.push(format!("Failed: {fname}: {e}")),
                        }
                    }
                }
            }
            JobKind::FolderSearch { hits, scanned } => {
                let hit_count = hits.len();
                self.toast(format!("Searched {scanned} PDF(s): {hit_count} matching file(s)"), false);
                if let Some(ModalState::SearchIndex { folder_hits, status, .. }) = &mut self.modal {
                    *folder_hits = hits;
                    *status = Some(format!("Scanned {scanned} PDF(s), {hit_count} file(s) matched."));
                }
            }
        }
    }

    fn finish_ocr_job(&mut self, doc_id: DocId, generation: u64, pages: Vec<OcrPage>, editable: bool) {
        if editable {
            let text: String = pages
                .iter()
                .map(OcrPage::text)
                .filter(|t| !t.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            match self.session.create_from_text("OCR Text", &text) {
                Ok(bytes) => match self.session.open_new("OCR Editable.pdf", bytes) {
                    Ok(new_id) => {
                        self.push_tab(new_id, None);
                        self.toast("Created editable text PDF from OCR", false);
                    }
                    Err(e) => self.toast(format!("Could not open OCR document: {e}"), true),
                },
                Err(e) => self.toast(format!("Could not build editable OCR document: {e}"), true),
            }
            return;
        }
        let Some(doc) = self.session.get(doc_id) else {
            self.toast("Document closed before OCR finished", true);
            return;
        };
        let _ = generation;
        if let Some(reason) = doc.read_only_reason.as_deref() {
            self.toast(format!("Cannot apply OCR: {reason}"), true);
            return;
        }
        let non_empty_pages = pages.iter().filter(|p| !p.words.is_empty()).count();
        let skipped_reason = pages.iter().find_map(|p| p.skipped.as_deref()).map(str::to_owned);
        match self.session.apply_ocr(doc_id, &pages) {
            Ok(words) => {
                self.render_cache.invalidate_doc(doc_id);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.doc_id == doc_id)
                    && let Some(doc) = self.session.get(doc_id)
                {
                    tab.a11y_report = doc.accessibility_check(&weave_a11y::Options::default());
                }
                if words > 0 {
                    self.toast(format!("OCR added {words} word(s) across {non_empty_pages} page(s)"), false);
                } else if let Some(why) = skipped_reason {
                    self.toast(format!("OCR skipped: {why}"), true);
                } else {
                    self.toast("OCR found no new unrecognized words on selected pages", false);
                }
            }
            Err(e) => self.toast(format!("OCR apply failed: {e}"), true),
        }
    }

    pub fn start_job(&mut self, label: impl Into<String>, work: impl FnOnce() -> Result<JobKind, String> + Send + 'static) {
        let label = label.into();
        let (tx, rx) = mpsc::channel();
        let spawn = std::thread::Builder::new().name("weave-worker".into()).spawn(move || {
            let _ = tx.send(work());
        });
        match spawn {
            Ok(_) => self.jobs.push(BackgroundJob { label, rx }),
            Err(e) => self.toast(format!("Could not start background task: {e}"), true),
        }
    }

    pub fn run_search(&mut self) {
        let Some(tab_idx) = self.active_tab else { return };
        let doc_id = self.tabs[tab_idx].doc_id;
        let query = self.tabs[tab_idx].search_query.clone();
        let case_sensitive = self.tabs[tab_idx].search_case;
        let whole_words = self.tabs[tab_idx].search_whole_word;

        self.tabs[tab_idx].search_hits.clear();
        self.tabs[tab_idx].active_hit = 0;
        if query.trim().is_empty() {
            return;
        }
        let Some(doc) = self.session.get(doc_id) else { return };
        if !doc.allows_copying() {
            self.toast("Searching text is restricted by document permissions", true);
            return;
        }
        let page_count = doc.info.pages.len();
        let mut renderer = weave_render::PageRenderer::new(doc.display.clone(), Default::default());
        let mut hits = Vec::new();
        for p in 0..page_count {
            let res = renderer.render(weave_render::RenderRequest {
                page: p,
                kind: weave_render::RequestKind::Text,
                scale: 1.0,
                ..Default::default()
            });
            let Some(pt) = res.text else { continue };
            for range in pt.find_opts(&query, case_sensitive, whole_words) {
                let start = range.start.saturating_sub(16);
                let end = (range.end + 24).min(pt.glyphs.len());
                let snippet = pt.text_of(start..end).replace('\n', " ");
                hits.push(SearchHit {
                    page: p,
                    glyph_range: range,
                    snippet,
                });
            }
        }
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.search_hits = hits;
            if let Some(first) = tab.search_hits.first() {
                tab.current_page = first.page;
                tab.scroll_to_page = Some(first.page);
            }
        }
    }

    pub fn active_signature_summary(&self) -> Option<(usize, usize, usize)> {
        let doc = self.active_doc()?;
        let sigs: &[SignatureInfo] = &doc.signatures;
        if sigs.is_empty() {
            return None;
        }
        let valid = sigs
            .iter()
            .filter(|s| s.signed && s.status == weave_engine::SignatureStatus::Valid)
            .count();
        let invalid = sigs
            .iter()
            .filter(|s| s.signed && s.status == weave_engine::SignatureStatus::Invalid)
            .count();
        Some((sigs.len(), valid, invalid))
    }

    pub fn saved_signature(&self, id: u64) -> Option<&SavedSignature> {
        self.settings.saved_signatures.iter().find(|s| s.id == id)
    }

    pub fn start_ocr_modal(&mut self) {
        self.modal = Some(ModalState::Ocr {
            range_mode: OcrRangeMode::All,
            custom_range: String::new(),
            output_editable: self.settings.ocr.output_mode == "editable",
            engine: match self.settings.ocr.engine.as_str() {
                "tesseract" => 1,
                "auto" => 2,
                _ => 0,
            },
            dpi: self.settings.ocr.dpi,
            skip_text: self.settings.ocr.skip_text_pages,
            auto_rotate: self.settings.ocr.auto_rotate,
            deskew: self.settings.ocr.deskew,
            denoise: self.settings.ocr.denoise,
            binarize: self.settings.ocr.binarize,
        });
    }

    pub fn start_export_modal(&mut self, kind: ExportKind) {
        self.modal = Some(ModalState::Export {
            kind,
            dpi: 150.0,
            image_format: ImageFormat::Png,
            page_range: String::new(),
        });
    }

    pub fn start_combine_modal(&mut self) {
        let mut items = Vec::new();
        for tab in &self.tabs {
            if let Some(doc) = self.session.get(tab.doc_id) {
                items.push(CombineEntry {
                    path: doc.path.as_deref().map(PathBuf::from).unwrap_or_default(),
                    name: doc.name.clone(),
                    range: String::new(),
                    pages: Some(doc.info.pages.len()),
                    in_memory: Some(doc.bytes.clone()),
                });
            }
        }
        self.modal = Some(ModalState::Combine {
            items,
            output_name: "Combined.pdf".to_string(),
        });
    }

    pub fn start_print_modal(&mut self) {
        self.modal = Some(ModalState::Print {
            range: String::new(),
            copies: 1,
            grayscale: false,
            raster: false,
            dpi: 300.0,
            status: None,
        });
    }

    pub fn start_security_modal(&mut self) {
        self.modal = Some(ModalState::Security {
            open_pw: String::new(),
            owner_pw: String::new(),
            require_open: true,
            require_perms: false,
            printing: 2,
            changes: 0,
            copy: false,
            accessibility: true,
            error: None,
        });
    }

    pub fn start_preflight_modal(&mut self) {
        let Some(doc) = self.active_doc() else { return };
        let issues = doc.pdfa_verify(pdfa::Level::A2b);
        let a11y_report = doc.accessibility_check(&weave_a11y::Options::default());
        self.modal = Some(ModalState::Preflight {
            level: 0,
            issues,
            a11y_report,
        });
    }

    pub fn run_a11y_check(&mut self) {
        let Some(tab_idx) = self.active_tab else { return };
        let doc_id = self.tabs[tab_idx].doc_id;
        let Some(doc) = self.session.get(doc_id) else { return };
        let report = doc.accessibility_check(&weave_a11y::Options::default());
        self.tabs[tab_idx].a11y_report = report;
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Accessibility;
        self.settings.sidebar_open = true;
        self.settings.sidebar_tab = SidebarTab::Accessibility;
        self.settings.save(&self.paths.config);
    }

    pub fn start_make_accessible_modal(&mut self) {
        let Some(doc) = self.active_doc() else { return };
        let title = doc
            .info_value("Title")
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string());
        let iv = doc.initial_view();
        let language = iv.language.filter(|l| !l.trim().is_empty()).unwrap_or_else(|| "en-US".to_string());
        let has_tags = !doc.tags().is_empty();
        let has_forms = !doc.form.is_empty();
        self.modal = Some(ModalState::MakeAccessible {
            title,
            language,
            set_title: true,
            set_language: true,
            autotag_text: !has_tags,
            autotag_forms: has_forms,
            fix_tab_order: true,
            last_summary: None,
        });
    }

    pub fn start_alt_text_modal(&mut self) {
        let Some(tab_idx) = self.active_tab else { return };
        let doc_id = self.tabs[tab_idx].doc_id;
        let Some(doc) = self.session.get(doc_id) else { return };
        let figs = doc.figures();
        let (draft, jump_page) = figs
            .first()
            .map(|f| (f.alt.clone().unwrap_or_default(), f.page))
            .unwrap_or_default();
        if let Some(p) = jump_page {
            self.tabs[tab_idx].current_page = p;
            self.tabs[tab_idx].scroll_to_page = Some(p);
        }
        self.modal = Some(ModalState::AltTextEditor { index: 0, draft });
    }

    pub fn run_faux_redaction_audit(&mut self) {
        let Some(doc) = self.active_doc() else { return };
        match doc.audit_redactions() {
            Ok(findings) => {
                self.modal = Some(ModalState::RedactAudit { findings, error: None });
            }
            Err(e) => {
                self.modal = Some(ModalState::RedactAudit {
                    findings: Vec::new(),
                    error: Some(e),
                });
            }
        }
    }

    pub fn apply_redactions_now(&mut self) {
        let Some(id) = self.active_doc_id() else { return };
        let count = self.session.get(id).map_or(0, Document::redaction_marks);
        if count == 0 {
            self.toast("Mark areas for redaction first", false);
            return;
        }
        if self.apply_edit(id, Edit::ApplyRedactions { pages: None }) {
            self.toast(format!("Permanently applied {count} redaction mark(s)"), false);
        }
    }

    pub fn open_quicksign_manager(&mut self, initials: bool) {
        self.modal = Some(ModalState::QuickSignManager {
            tab: QuickSignTab::Draw,
            label: if initials { "My Initials".into() } else { self.settings.author_name.clone() },
            is_initials: initials,
            typed_text: if initials {
                self.settings
                    .author_name
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .collect()
            } else {
                self.settings.author_name.clone()
            },
            strokes: Vec::new(),
            cur_stroke: Vec::new(),
            color: [0.08, 0.14, 0.28],
            uploaded_png: None,
            error: None,
        });
    }

    pub fn open_sidebar(&mut self, tab: SidebarTab) {
        self.sidebar_open = true;
        self.sidebar_tab = tab;
        self.settings.sidebar_open = true;
        self.settings.sidebar_tab = tab;
        self.settings.save(&self.paths.config);
    }

    pub fn launch_tool(&mut self, tool: ToolLaunch) {
        if tool == ToolLaunch::CombineFiles {
            self.start_combine_modal();
            return;
        }
        if self.active_doc().is_none() {
            self.pending_tool = Some(tool);
            self.open_file_dialog();
            return;
        }
        self.backstage_open = false;
        match tool {
            ToolLaunch::OrganizePages => {
                if let Some(tab) = self.active_tab.and_then(|i| self.tabs.get_mut(i)) {
                    tab.view_mode = ViewMode::OrganizerGrid;
                }
                self.ribbon_tab = RibbonTab::Edit;
            }
            ToolLaunch::AddComments => {
                self.ribbon_tab = RibbonTab::Review;
                self.tool = ActiveTool::Highlight;
                self.open_sidebar(SidebarTab::Comments);
            }
            ToolLaunch::PrepareForm => {
                self.ribbon_tab = RibbonTab::Forms;
                self.open_sidebar(SidebarTab::Forms);
            }
            ToolLaunch::EditPdf => {
                self.ribbon_tab = RibbonTab::Edit;
                self.tool = ActiveTool::EditContent;
            }
            ToolLaunch::ProtectPdf => {
                self.ribbon_tab = RibbonTab::Protect;
                self.start_security_modal();
            }
            ToolLaunch::FillSign => {
                self.ribbon_tab = RibbonTab::Protect;
                self.open_sidebar(SidebarTab::FillSign);
            }
            ToolLaunch::CombineFiles => self.start_combine_modal(),
            ToolLaunch::RedactPdf => {
                self.ribbon_tab = RibbonTab::Protect;
                self.tool = ActiveTool::RedactMark;
            }
            ToolLaunch::ScanOcr => {
                self.ribbon_tab = RibbonTab::Convert;
                self.start_ocr_modal();
            }
            ToolLaunch::CompressPdf => {
                self.modal = Some(ModalState::Optimize {
                    target_dpi: 150.0,
                    drop_metadata: false,
                    drop_bookmarks: false,
                    drop_attachments: false,
                    last_report: None,
                });
            }
            ToolLaunch::AddStamp => {
                self.ribbon_tab = RibbonTab::Review;
                self.modal = Some(ModalState::StampPalette);
            }
            ToolLaunch::UseCertificate => {
                self.ribbon_tab = RibbonTab::Protect;
                self.open_sidebar(SidebarTab::Signatures);
            }
            ToolLaunch::PrintProduction => {
                self.ribbon_tab = RibbonTab::PageLayout;
                self.start_print_production_modal();
            }
            ToolLaunch::MeasureObjects => {
                self.ribbon_tab = RibbonTab::Review;
                self.tool = ActiveTool::Measure(MeasureKind::Distance);
                self.start_measure_scale_modal();
            }
            ToolLaunch::CompareFiles => {
                self.ribbon_tab = RibbonTab::Review;
                self.modal = Some(ModalState::Compare {
                    other_path: String::new(),
                    result: None,
                    error: None,
                });
            }
            ToolLaunch::GuidedActions => self.start_guided_actions_modal(),
            ToolLaunch::PrepareAccessibility => {
                self.ribbon_tab = RibbonTab::Accessibility;
                self.run_a11y_check();
            }
            ToolLaunch::ApplyStandards => {
                self.ribbon_tab = RibbonTab::PageLayout;
                self.start_preflight_modal();
            }
            ToolLaunch::SearchIndex => self.start_search_index_modal(),
        }
    }

    pub fn start_remove_hidden_modal(&mut self) {
        let Some(doc) = self.active_doc() else { return };
        let counts = doc.hidden_info();
        let mut selected = [false; 9];
        for (i, h) in weave_engine::HIDDEN.iter().enumerate() {
            selected[i] = counts.iter().any(|(kind, n)| kind == h && *n > 0);
        }
        self.modal = Some(ModalState::RemoveHidden { counts, selected });
    }

    pub fn start_print_production_modal(&mut self) {
        self.modal = Some(ModalState::PrintProduction {
            color_target: 0,
            preserve_black: true,
            color_images: true,
            color_annots: true,
            pm_trim: true,
            pm_bleed: true,
            pm_reg: true,
            pm_bars: true,
            pm_info: true,
            pm_weight: 0.25,
            pm_make_room: true,
            hl_thresh: 0.216,
            hl_width: 0.72,
            hl_type3: false,
            hl_patterns: false,
            box_which: 1,
            box_margins: [18.0, 18.0, 18.0, 18.0],
            all_pages: true,
            status: None,
        });
    }

    pub fn start_measure_scale_modal(&mut self) {
        let s = &self.measure_scale;
        self.modal = Some(ModalState::MeasureScale {
            units_per_inch: (s.x * 72.0).max(0.001),
            unit: s.unit.clone(),
            precision: s.precision,
            status: None,
        });
    }

    pub fn start_guided_actions_modal(&mut self) {
        self.modal = Some(ModalState::GuidedActions {
            selected_idx: 0,
            custom_steps: Vec::new(),
            add_step_idx: 0,
            log: Vec::new(),
            error: None,
        });
    }

    pub fn start_search_index_modal(&mut self) {
        let stats = self.active_doc().and_then(crate::tools_ui::read_search_index_stats);
        self.modal = Some(ModalState::SearchIndex {
            query: String::new(),
            stats,
            hits: Vec::new(),
            folder_query: String::new(),
            folder_hits: Vec::new(),
            status: None,
        });
    }

    pub fn detect_form_fields_now(&mut self) {
        let Some(id) = self.active_doc_id() else { return };
        let cur_len = self.session.get(id).map_or(0, |d| d.form.len());
        match self.session.auto_detect_fields(id, &[]) {
            Ok(added) => {
                self.render_cache.invalidate_doc(id);
                let new_total = self.session.get(id).map_or(cur_len, |d| d.form.len());
                self.open_sidebar(SidebarTab::Forms);
                self.toast(
                    format!("Detected {} new form field(s) ({new_total} total)", added.len()),
                    false,
                );
            }
            Err(e) => self.toast(format!("Form detection failed: {e}"), true),
        }
    }

    pub fn import_form_data_dialog(&mut self) {
        let Some(id) = self.active_doc_id() else { return };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Form & Comment Data", &["xfdf", "fdf", "xml", "csv", "txt"])
            .pick_file()
        else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast(format!("Could not read {}", path.display()), true);
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if self.apply_edit(
            id,
            Edit::ImportData {
                name: name.clone(),
                bytes: Arc::new(bytes),
            },
        ) {
            self.toast(format!("Imported data from {name}"), false);
        }
    }

    pub fn add_custom_stamp_dialog(&mut self) {
        let Some(tab_idx) = self.active_tab else { return };
        let doc_id = self.tabs[tab_idx].doc_id;
        let page = self.tabs[tab_idx].current_page;
        let Some((w, h)) = self
            .session
            .get(doc_id)
            .and_then(|d| d.info.pages.get(page).map(|p| (f64::from(p.width), f64::from(p.height))))
        else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images or PDF", &["png", "jpg", "jpeg", "bmp", "gif", "pdf"])
            .pick_file()
        else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast("Could not read custom stamp file", true);
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Stamp".into());
        let cx = w * 0.5;
        let cy = h * 0.5;
        let file = weave_engine::MarkFile {
            name: name.clone(),
            bytes: Arc::new(bytes),
            page: 0,
        };
        let by = self.session.stamp_by_line(&self.settings.author_name);
        if self.apply_edit(
            doc_id,
            Edit::AddCustomStamp {
                page,
                rect: [cx - 70.0, cy - 35.0, cx + 70.0, cy + 35.0],
                name,
                file,
                author: self.settings.author_name.clone(),
                line: Some(by),
            },
        ) {
            self.toast("Placed custom stamp on current page", false);
        }
    }
}

pub fn write_atomic_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("out.pdf");
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

pub fn make_protection(
    open_pw: Option<String>,
    owner_pw: Option<String>,
    printing: usize,
    changes: usize,
    copy: bool,
    accessibility: bool,
) -> Protection {
    Protection {
        open_password: open_pw,
        permissions_password: owner_pw,
        printing: match printing {
            0 => weave_engine::Printing::None,
            1 => weave_engine::Printing::Low,
            _ => weave_engine::Printing::High,
        },
        changes: match changes {
            1 => weave_engine::Changes::Pages,
            2 => weave_engine::Changes::FillSign,
            3 => weave_engine::Changes::CommentFillSign,
            4 => weave_engine::Changes::AnyExceptExtract,
            _ => weave_engine::Changes::None,
        },
        copy,
        accessibility,
        ..Default::default()
    }
}
