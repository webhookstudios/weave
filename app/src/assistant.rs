//! Docked Sedge AI Assistant panel for Weave: supports Claude, ChatGPT, Gemini, Kimi,
//! local Ollama models, and custom OpenAI-compatible services with PDF-native tools.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke, Ui, Vec2};
use sedge_kit::{self as kit, icons};
use serde_json::{Value, json};

use crate::assistant_tools;
use crate::state::WeaveApp;

const DEFAULT_CLAUDE_MODEL: &str = "claude-opus-5-5";
const MAX_STEPS: usize = 24;
const KEY_FILE: &str = "assistant-key";
const LOCAL_ADDRESS: &str = "http://localhost:11434/v1";

struct Preset {
    id: &'static str,
    name: &'static str,
    address: &'static str,
    model: &'static str,
    key_file: &'static str,
    company: &'static str,
    models: &'static [(&'static str, &'static str)],
}

const CLAUDE_MODELS: [(&str, &str); 4] = [
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("claude-fable-5-2", "Claude Fable 5.2"),
];

const PRESETS: [Preset; 5] = [
    Preset {
        id: "openai",
        name: "ChatGPT",
        address: "https://api.openai.com/v1",
        model: "gpt-5.5",
        key_file: "assistant-key-openai",
        company: "OpenAI",
        models: &[
            ("gpt-5.5", "GPT-5.5"),
            ("gpt-6.2-sol", "GPT-6.2 Sol"),
            ("gpt-6.2-astra", "GPT-6.2 Astra"),
        ],
    },
    Preset {
        id: "gemini",
        name: "Gemini",
        address: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "gemini-3-flash-preview",
        key_file: "assistant-key-gemini",
        company: "Google",
        models: &[
            ("gemini-3-flash-preview", "Gemini 3 Flash"),
            ("gemini-3.5-flash", "Gemini 3.5 Flash"),
        ],
    },
    Preset {
        id: "kimi",
        name: "Kimi",
        address: "https://api.moonshot.ai/v1",
        model: "kimi-k3",
        key_file: "assistant-key-kimi",
        company: "Moonshot AI",
        models: &[
            ("kimi-k3", "Kimi K3"),
            ("kimi-k2.7-code", "Kimi K2.7 Code"),
        ],
    },
    Preset {
        id: "local",
        name: "Local model (Ollama)",
        address: LOCAL_ADDRESS,
        model: "llama3.2",
        key_file: "assistant-key-local",
        company: "",
        models: &[],
    },
    Preset {
        id: "other",
        name: "Other",
        address: "",
        model: "",
        key_file: "assistant-key-other",
        company: "",
        models: &[],
    },
];

fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

fn claude_model(app: &WeaveApp) -> &str {
    let m = app.settings.assistant_model.trim();
    if m.starts_with("claude-") { m } else { DEFAULT_CLAUDE_MODEL }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Service {
    #[default]
    Claude,
    Other {
        provider: &'static str,
        address: String,
        model: String,
    },
}

impl Service {
    fn of(app: &WeaveApp) -> Self {
        match preset(&app.settings.assistant_provider) {
            Some(p) => Self::Other {
                provider: p.id,
                address: if p.address.is_empty() {
                    app.settings.assistant_address.trim().trim_end_matches('/').to_owned()
                } else {
                    p.address.to_owned()
                },
                model: app.settings.assistant_model.trim().to_owned(),
            },
            None => Self::Claude,
        }
    }

    fn key_file(&self) -> &'static str {
        match self {
            Self::Claude => KEY_FILE,
            Self::Other { provider, .. } => preset(provider).map_or("assistant-key-other", |p| p.key_file),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Claude => "Claude".to_owned(),
            Self::Other { provider: "other", .. } => "the AI service".to_owned(),
            Self::Other { provider: "local", .. } => "local model".to_owned(),
            Self::Other { provider, .. } => preset(provider).map_or("", |p| p.name).to_owned(),
        }
    }

    fn company(&self) -> &'static str {
        match self {
            Self::Claude => "Anthropic",
            Self::Other { provider, .. } => preset(provider).map_or("", |p| p.company),
        }
    }

    fn custom(&self) -> bool {
        matches!(self, Self::Other { provider: "other", .. })
    }

    fn is_local_preset(&self) -> bool {
        matches!(self, Self::Other { provider: "local", .. })
    }

    fn local(&self) -> bool {
        match self {
            Self::Claude => false,
            Self::Other { address, .. } => {
                let rest = address.split("://").nth(1).unwrap_or(address);
                let host = if rest.starts_with('[') {
                    rest.split(']').next().map_or("", |h| h.trim_start_matches('['))
                } else {
                    rest.split(['/', ':']).next().unwrap_or("")
                };
                matches!(host, "localhost" | "127.0.0.1" | "::1")
            }
        }
    }
}

const SYSTEM: &str = "You are the AI Assistant inside Weave, a Sedge desktop PDF workbench. You help users read, summarize, search, annotate, organize, fill forms, redact-mark, and make PDFs accessible.

How to work:
- Call read_document (1-based from_page/to_page) or search_document before commenting on or changing the PDF.
- For accessibility audits or repairs, call check_accessibility first so you see failing rules and <Figure> IDs.
- Before editing existing paragraph text, call inspect_text_blocks on that 1-based page.
- To change the PDF, call propose_changes with a plain-language summary and changes list of ordered steps (add_note, highlight_text, mark_redaction, reply_comment, add_bookmark, set_properties, fill_field, rotate_pages, move_pages, delete_pages, insert_blank_page, add_watermark, add_header_footer, number_pages, set_alt_text, mark_decorative, auto_tag_text, auto_tag_forms, set_tab_order_structure, edit_text_block).
- Every applied proposal runs atomically as a single Undo step. Keep replies concise and friendly without Markdown headings.";

const LOCAL_NOTE: &str = "You run locally on the user's computer with limited context. Always call propose_changes to make edits IN THE PDF rather than describing edits only in chat, and keep tool steps small and focused.";

#[derive(Clone)]
enum Entry {
    User(String),
    Reply(String),
    Proposal {
        summary: String,
        explanations: Vec<String>,
        state: ProposalState,
    },
    Note(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProposalState {
    Waiting,
    Applied,
    Rejected,
}

struct Approval {
    tool_use_id: String,
    input: Value,
    entry: usize,
    results: Vec<(String, Result<String, String>)>,
}

#[derive(Default)]
struct State {
    messages: Vec<Value>,
    log: Vec<Entry>,
    pending: Option<Receiver<Result<Value, String>>>,
    approval: Option<Approval>,
    draft: String,
    steps: usize,
    key_draft: String,
    service: Service,
    key: Option<String>,
    claude_model: String,
    models: Vec<String>,
    models_of: Option<Service>,
    models_pending: Option<Receiver<Result<Vec<String>, String>>>,
    conversation_usage: Usage,
    session_usage: Usage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
    estimated_usd: f64,
    requests: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TurnUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
    reported_usd: Option<f64>,
}

impl Usage {
    fn record(&mut self, service: &Service, model: &str, turn: TurnUsage) {
        self.input_tokens = self.input_tokens.saturating_add(turn.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(turn.output_tokens);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(turn.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.saturating_add(turn.cache_write_tokens);
        self.requests = self.requests.saturating_add(1);
        if let Some(usd) = estimate_cost(service, model, &turn) {
            self.estimated_usd += usd;
        }
    }

    fn total_tokens(self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }
}

fn estimate_cost(service: &Service, model: &str, u: &TurnUsage) -> Option<f64> {
    if let Some(reported) = u.reported_usd {
        return Some(reported);
    }
    if service.local() {
        return Some(0.0);
    }
    let m = model.to_ascii_lowercase();
    let rates: (f64, f64, f64, f64) = match service {
        Service::Claude => {
            if m.contains("opus") {
                (15.0, 75.0, 1.5, 18.75)
            } else if m.contains("haiku") {
                (0.8, 4.0, 0.08, 1.0)
            } else {
                (3.0, 15.0, 0.3, 3.75)
            }
        }
        Service::Other { provider: "openai", .. } => (2.5, 10.0, 1.25, 0.0),
        Service::Other { provider: "gemini", .. } => (0.15, 0.6, 0.0375, 0.0),
        Service::Other { provider: "kimi", .. } => (0.6, 2.5, 0.15, 0.0),
        Service::Other { .. } => return None,
    };
    Some(
        (u.input_tokens as f64 * rates.0
            + u.output_tokens as f64 * rates.1
            + u.cache_read_tokens as f64 * rates.2
            + u.cache_write_tokens as f64 * rates.3)
            / 1_000_000.0,
    )
}

fn format_usd(usd: f64) -> String {
    if usd < 0.000_05 {
        "$0.00".to_owned()
    } else if usd < 0.01 {
        format!("${usd:.4}")
    } else {
        format!("${usd:.2}")
    }
}

fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn shared(ctx: &egui::Context) -> Arc<Mutex<State>> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(egui::Id::unique("weave.assistant"), || {
            Arc::new(Mutex::new(State::default()))
        })
        .clone()
    })
}

fn settings_dir(app: &WeaveApp) -> Option<PathBuf> {
    app.paths.config.parent().map(Path::to_path_buf)
}

fn read_key(app: &WeaveApp, service: &Service) -> Option<String> {
    let env_name = match service {
        Service::Claude => Some("ANTHROPIC_API_KEY"),
        Service::Other { provider: "openai", .. } => Some("OPENAI_API_KEY"),
        Service::Other { provider: "gemini", .. } => Some("GEMINI_API_KEY"),
        _ => None,
    };
    if let Some(var) = env_name
        && let Some(k) = std::env::var(var).ok().filter(|k| !k.trim().is_empty())
    {
        return Some(k.trim().to_owned());
    }
    let key_name = service.key_file();
    if let Some(dir) = settings_dir(app)
        && let Some(k) = read_trimmed_key(&dir.join(key_name))
    {
        return Some(k);
    }
    if let Some(cfg) = dirs::config_dir() {
        for folder in ["webhookstudios", "bramble", "folio"] {
            if let Some(k) = read_trimmed_key(&cfg.join(folder).join(key_name)) {
                return Some(k);
            }
        }
    }
    None
}

fn read_trimmed_key(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
}

fn save_key(app: &WeaveApp, service: &Service, secret: &str) -> Result<(), String> {
    let dir = settings_dir(app).ok_or_else(|| "No settings folder available.".to_owned())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(service.key_file());
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| e.to_string())?;
        f.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        f.write_all(secret.trim().as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&path, secret.trim()).map_err(|e| e.to_string())
    }
}

fn forget_key(app: &WeaveApp, service: &Service) {
    if let Some(dir) = settings_dir(app) {
        let _ = std::fs::remove_file(dir.join(service.key_file()));
    }
}

fn ready(app: &WeaveApp) -> bool {
    let svc = Service::of(app);
    match &svc {
        Service::Claude => read_key(app, &svc).is_some(),
        Service::Other { address, model, .. } => {
            !address.is_empty() && !model.is_empty() && (svc.local() || read_key(app, &svc).is_some())
        }
    }
}

fn http_agent(service: &Service, timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!service.local())
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .user_agent("Weave")
        .build()
        .new_agent()
}

fn request_chat(service: &Service, api_key: Option<&str>, body: &Value) -> Result<Value, String> {
    let agent = http_agent(service, Duration::from_secs(180));
    let name = service.name();
    let sent = match service {
        Service::Claude => agent
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key.unwrap_or_default())
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .send(body.to_string()),
        Service::Other { address, .. } => {
            let mut req = agent
                .post(format!("{address}/chat/completions"))
                .header("content-type", "application/json");
            if let Some(k) = api_key {
                req = req.header("authorization", format!("Bearer {k}"));
            }
            req.send(body.to_string())
        }
    };
    let mut response = sent.map_err(|e| format!("Couldn't reach {name}: {e}"))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| format!("{name} sent a response Weave couldn't read (status {status})."))?;
    match status {
        200 => Ok(value),
        401 | 403 => Err("The API key wasn't accepted. Check or replace it below.".to_owned()),
        404 => Err("The service didn't recognize the address or model name.".to_owned()),
        429 => Err("Too many requests right now. Wait a moment and try again.".to_owned()),
        500..=599 => Err(format!("{name} is busy or unavailable. Try again in a moment.")),
        _ => Err(value["error"]["message"]
            .as_str()
            .map_or_else(|| format!("The request failed (status {status})"), str::to_owned)),
    }
}

fn fetch_models(service: &Service, api_key: Option<&str>) -> Result<Vec<String>, String> {
    let Service::Other { address, .. } = service else {
        return Ok(vec![DEFAULT_CLAUDE_MODEL.to_owned()]);
    };
    let mut req = http_agent(service, Duration::from_secs(30)).get(format!("{address}/models"));
    if let Some(k) = api_key {
        req = req.header("authorization", format!("Bearer {k}"));
    }
    let mut resp = req.call().map_err(|e| format!("Couldn't reach {}: {e}", service.name()))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(format!("The service didn't list models (status {status})."));
    }
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut ids: Vec<String> = value["data"]
        .as_array()
        .or_else(|| value["models"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
        .map(|id| id.trim_start_matches("models/").to_owned())
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn send(st: &mut State) {
    st.steps += 1;
    let service = st.service.clone();
    let api_key = st.key.clone();
    let tools = assistant_tools::tools_schema();
    let body = match &service {
        Service::Claude => json!({
            "model": if st.claude_model.is_empty() { DEFAULT_CLAUDE_MODEL } else { st.claude_model.as_str() },
            "max_tokens": 8192,
            "system": SYSTEM,
            "tools": tools,
            "messages": st.messages,
        }),
        Service::Other { model, .. } => {
            let functions: Vec<Value> = tools
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t["name"],
                            "description": t["description"],
                            "parameters": t["input_schema"]
                        }
                    })
                })
                .collect();
            let sys = if service.is_local_preset() {
                format!("{SYSTEM}\n\n{LOCAL_NOTE}")
            } else {
                SYSTEM.to_owned()
            };
            let mut messages = vec![json!({"role": "system", "content": sys})];
            messages.extend(st.messages.iter().cloned());
            json!({ "model": model, "messages": messages, "tools": functions })
        }
    };
    let (tx, rx) = channel();
    st.pending = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(request_chat(&service, api_key.as_deref(), &body));
    });
}

struct Turn {
    message: Value,
    texts: Vec<String>,
    calls: Vec<(String, String, Result<Value, String>)>,
    usage: Option<TurnUsage>,
}

fn read_turn(service: &Service, response: &Value) -> Turn {
    let usage = response.get("usage").filter(|u| u.is_object()).map(|u| {
        let g = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        let reported_usd = u.get("cost").or_else(|| u.get("total_cost")).and_then(Value::as_f64);
        match service {
            Service::Claude => TurnUsage {
                input_tokens: g("input_tokens"),
                output_tokens: g("output_tokens"),
                cache_read_tokens: g("cache_read_input_tokens"),
                cache_write_tokens: g("cache_creation_input_tokens"),
                reported_usd,
            },
            Service::Other { .. } => TurnUsage {
                input_tokens: u.get("prompt_tokens").or_else(|| u.get("input_tokens")).and_then(Value::as_u64).unwrap_or(0),
                output_tokens: u.get("completion_tokens").or_else(|| u.get("output_tokens")).and_then(Value::as_u64).unwrap_or(0),
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                reported_usd,
            },
        }
    });

    match service {
        Service::Claude => {
            let content = response["content"].clone();
            let blocks = content.as_array().cloned().unwrap_or_default();
            let texts = blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str().map(str::to_owned))
                .collect();
            let calls = blocks
                .iter()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| {
                    (
                        b["id"].as_str().unwrap_or_default().to_owned(),
                        b["name"].as_str().unwrap_or_default().to_owned(),
                        Ok(b["input"].clone()),
                    )
                })
                .collect();
            Turn {
                message: json!({ "role": "assistant", "content": content }),
                texts,
                calls,
                usage,
            }
        }
        Service::Other { .. } => {
            let choice = &response["choices"][0];
            let mut message = choice["message"].clone();
            if !message.is_object() {
                message = json!({ "role": "assistant", "content": "" });
            }
            message["role"] = json!("assistant");
            let texts = message["content"].as_str().map(str::to_owned).into_iter().collect();
            let calls = message["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| {
                    let id = c["id"].as_str().unwrap_or_default().to_owned();
                    let name = c["function"]["name"].as_str().unwrap_or_default().to_owned();
                    let input = match &c["function"]["arguments"] {
                        Value::String(s) => serde_json::from_str(s).map_err(|e| format!("Invalid tool JSON: {e}")),
                        other => Ok(other.clone()),
                    };
                    (id, name, input)
                })
                .collect();
            Turn { message, texts, calls, usage }
        }
    }
}

fn answer_tools(st: &mut State, results: Vec<(String, Result<String, String>)>) {
    match st.service {
        Service::Claude => {
            let blocks: Vec<Value> = results
                .into_iter()
                .map(|(id, r)| match r {
                    Ok(content) => json!({ "type": "tool_result", "tool_use_id": id, "content": content }),
                    Err(e) => json!({ "type": "tool_result", "tool_use_id": id, "is_error": true, "content": e }),
                })
                .collect();
            st.messages.push(json!({ "role": "user", "content": blocks }));
        }
        Service::Other { .. } => {
            for (id, r) in results {
                let content = r.unwrap_or_else(|e| format!("Error: {e}"));
                st.messages.push(json!({ "role": "tool", "tool_call_id": id, "content": content }));
            }
        }
    }
    if st.steps >= MAX_STEPS {
        st.log.push(Entry::Note("Stopped after several steps. Ask again to continue.".to_owned()));
        return;
    }
    send(st);
}

fn ask(app: &WeaveApp, ctx: &egui::Context, text: String) {
    if !ready(app) {
        return;
    }
    let service = Service::of(app);
    let shared = shared(ctx);
    let Ok(mut st) = shared.lock() else { return };
    if st.pending.is_some() || st.approval.is_some() {
        return;
    }
    if st.service != service {
        st.messages.clear();
        st.conversation_usage = Usage::default();
        st.service = service.clone();
    }
    st.key = read_key(app, &service);
    st.claude_model = claude_model(app).to_owned();
    st.log.push(Entry::User(text.clone()));
    st.messages.push(json!({ "role": "user", "content": text }));
    st.steps = 0;
    send(&mut st);
    ctx.request_repaint();
}

/// Polls active AI background requests between UI frames.
pub fn tick(app: &mut WeaveApp, ctx: &egui::Context) {
    let shared = shared(ctx);
    let Ok(mut st) = shared.lock() else { return };
    let Some(rx) = st.pending.as_ref() else { return };
    let msg = match rx.try_recv() {
        Ok(m) => {
            st.pending = None;
            m
        }
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        Err(TryRecvError::Disconnected) => {
            st.pending = None;
            st.log.push(Entry::Note("AI worker stopped unexpectedly.".to_owned()));
            return;
        }
    };

    ctx.request_repaint();
    let response = match msg {
        Ok(r) => r,
        Err(e) => {
            st.log.push(Entry::Note(e));
            return;
        }
    };
    handle_turn_response(app, &mut st, &response);
}

fn handle_turn_response(app: &mut WeaveApp, st: &mut State, response: &Value) {
    let model = match &st.service {
        Service::Claude => st.claude_model.clone(),
        Service::Other { model, .. } => model.clone(),
    };
    let turn = read_turn(&st.service, response);
    if let Some(u) = turn.usage {
        st.conversation_usage.record(&st.service, &model, u);
        st.session_usage.record(&st.service, &model, u);
    }
    st.messages.push(turn.message);
    for t in turn.texts {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            st.log.push(Entry::Reply(trimmed.to_owned()));
        }
    }
    if turn.calls.is_empty() {
        return;
    }

    let mut results = Vec::new();
    let mut proposal: Option<(String, Value)> = None;
    for (id, name, input) in turn.calls {
        let input = match input {
            Ok(v) => v,
            Err(e) => {
                results.push((id, Err(e)));
                continue;
            }
        };
        if name == "propose_changes" {
            proposal = Some((id, input));
        } else {
            results.push((id, assistant_tools::run_read_tool(app, &name, &input)));
        }
    }

    if let Some((tid, input)) = proposal {
        let summary = input
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("Proposed PDF edits")
            .to_owned();
        let explanations: Vec<String> = input
            .get("changes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("explanation").and_then(Value::as_str).map(str::to_owned))
            .collect();
        if app.settings.assistant_auto {
            let applied = assistant_tools::apply_proposal(app, &input);
            st.log.push(Entry::Proposal {
                summary,
                explanations,
                state: ProposalState::Applied,
            });
            results.push((tid, Ok(applied.to_string())));
            answer_tools(st, results);
        } else {
            let entry = st.log.len();
            st.log.push(Entry::Proposal {
                summary,
                explanations,
                state: ProposalState::Waiting,
            });
            st.approval = Some(Approval {
                tool_use_id: tid,
                input,
                entry,
                results,
            });
        }
        return;
    }

    answer_tools(st, results);
}

fn decide(app: &mut WeaveApp, st: &mut State, apply: bool) {
    let Some(a) = st.approval.take() else { return };
    let text = if apply {
        assistant_tools::apply_proposal(app, &a.input).to_string()
    } else {
        "The user rejected these changes; nothing was changed.".to_owned()
    };
    if let Some(Entry::Proposal { state, .. }) = st.log.get_mut(a.entry) {
        *state = if apply { ProposalState::Applied } else { ProposalState::Rejected };
    }
    let mut results = a.results;
    results.push((a.tool_use_id, Ok(text)));
    answer_tools(st, results);
}

fn service_byline(app: &WeaveApp, service: &Service) -> String {
    match service {
        Service::Claude => {
            let id = claude_model(app);
            let label = CLAUDE_MODELS.iter().find(|(i, _)| *i == id).map_or(id, |(_, n)| *n);
            format!("Using {label}")
        }
        Service::Other { model, provider, .. } if !model.is_empty() => {
            let label = preset(provider)
                .and_then(|p| p.models.iter().find(|(i, _)| i == model))
                .map_or(model.as_str(), |(_, n)| *n);
            format!("Using {label}")
        }
        s if s.custom() => "Another AI service".to_owned(),
        s => format!("Works with {}", s.name()),
    }
}

/// Renders the docked right Sedge AI Assistant sidebar panel.
pub fn show_panel(app: &mut WeaveApp, ui: &mut Ui) {
    let p = app.palette;
    egui::Panel::right("weave_assistant")
        .default_size(320.0)
        .size_range(260.0..=440.0)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar_bg)
                .inner_margin(Margin::same(12))
                .stroke(Stroke::new(1.0, p.line)),
        )
        .show(ui, |ui| {
            show_assistant_contents(app, ui);
        });
}

fn show_assistant_contents(app: &mut WeaveApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let p = app.palette;
    let service = Service::of(app);
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} AI Assistant", icons::SPARKLE)).strong().size(15.0).color(p.accent));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new("×").size(14.0).color(p.muted)).frame(false)).clicked() {
                app.assistant_open = false;
                app.settings.assistant_open = false;
                app.settings.save(&app.paths.config);
            }
        });
    });
    ui.label(RichText::new(service_byline(app, &service)).small().color(p.muted));
    ui.separator();
    ui.add_space(4.0);

    let shared = shared(&ctx);
    let open_key = ui.make_persistent_id("weave.assistant.settings_open");
    let mut show_settings = ui.data(|d| d.get_temp::<bool>(open_key)).unwrap_or(false);

    if !ready(app) {
        kit::section_card(ui, "Connect an AI service", |ui| {
            ui.label(
                RichText::new(
                    "Summarize documents, fix accessibility issues, auto-bookmark, highlight key passages, or edit PDFs with Claude, ChatGPT, Gemini, Kimi, or a local Ollama model.",
                )
                .small()
                .color(p.muted),
            );
            ui.add_space(6.0);
            if let Ok(mut st) = shared.lock() {
                draw_settings(app, ui, &mut st);
            }
        });
        return;
    }

    if ui.checkbox(&mut app.settings.assistant_auto, "Apply changes without asking").changed() {
        app.settings.save(&app.paths.config);
    }
    ui.add_space(4.0);

    let mut prompt_to_send = show_quick_pdf_tasks(app, ui);
    if let Ok(mut st) = shared.lock() {
        show_chat_body(app, ui, &mut st, &mut prompt_to_send);
    }
    if let Some(q) = prompt_to_send {
        ask(app, &ctx, q);
    }

    ui.add_space(8.0);
    let chev = if show_settings { icons::CARET_DOWN } else { icons::CARET_RIGHT };
    if ui.button(format!("{chev} AI service & key")).clicked() {
        show_settings = !show_settings;
        ui.data_mut(|d| d.insert_temp(open_key, show_settings));
    }
    if show_settings && let Ok(mut st) = shared.lock() {
        ui.add_space(6.0);
        kit::section_card(ui, "", |ui| draw_settings(app, ui, &mut st));
    }
}

fn show_quick_pdf_tasks(app: &WeaveApp, ui: &mut Ui) -> Option<String> {
    if app.active_doc().is_none() {
        ui.label(RichText::new("Open a PDF to inspect pages, audit accessibility, or apply AI edits.").small().color(app.palette.muted));
        ui.add_space(4.0);
        return None;
    }
    let mut prompt = None;
    kit::section_card(ui, "Quick PDF tasks", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for (lbl, q) in [
                ("Summarize", "Read the active PDF and summarize its key topics, takeaways, and action items."),
                ("Fix Accessibility", "Call check_accessibility, inspect figures/tags, and propose fixes (title, language, auto-tags, tab order, alt text) to make this PDF accessible."),
                ("Auto-Bookmarks", "Read the document headings and sections across pages and propose add_bookmark steps to build a clean table of contents."),
                ("Highlight Key Points", "Read the PDF and propose highlight_text and add_note comments on the most important findings or deadlines."),
                ("Find Sensitive Info", "Read the PDF text carefully for emails, phone numbers, IDs, or confidential items and offer to mark them with mark_redaction."),
                ("Number Pages", "Inspect the document pages and propose header/footer pagination or clean page numbers."),
            ] {
                if kit::pill_small(ui, false, lbl).clicked() {
                    prompt = Some(q.to_owned());
                }
            }
        });
    });
    ui.add_space(6.0);
    prompt
}

fn show_chat_body(app: &mut WeaveApp, ui: &mut Ui, st: &mut State, prompt_to_send: &mut Option<String>) {
    let p = app.palette;
    let mut decision = None;

    let max_w = (ui.available_width() - 8.0).max(180.0);
    egui::ScrollArea::vertical()
        .id_salt("weave_assistant_log")
        .max_height((ui.available_height() - 150.0).max(120.0))
        .show(ui, |ui| {
            ui.set_max_width(max_w);
            for entry in &st.log {
                ui.add_space(5.0);
                match entry {
                    Entry::User(text) => {
                        egui::Frame::new()
                            .fill(kit::mix(p.card_bg, p.accent_bg, 0.18))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(9, 6))
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).size(12.5));
                            });
                    }
                    Entry::Reply(text) => {
                        ui.label(RichText::new(text).size(12.5));
                    }
                    Entry::Note(text) => {
                        ui.label(RichText::new(text).small().italics().color(p.muted));
                    }
                    Entry::Proposal { summary, explanations, state } => {
                        draw_proposal_card(ui, &p, summary, explanations, *state, &mut decision);
                    }
                }
            }
        });

    if let Some(yes) = decision {
        decide(app, st, yes);
    }

    let busy = st.pending.is_some();
    if busy {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Thinking…").small().color(p.muted));
        });
    }

    ui.add_space(6.0);
    let can_type = !busy && st.approval.is_none();
    ui.add_enabled_ui(can_type, |ui| {
        let cw = ui.available_width().max(160.0);
        ui.add(
            egui::TextEdit::multiline(&mut st.draft)
                .hint_text("Ask about this PDF or request edits…")
                .desired_rows(3)
                .desired_width(cw),
        );
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let can_send = can_type && !st.draft.trim().is_empty();
        if ui.add_enabled_ui(can_send, |ui| kit::suggested_button(ui, "Send")).inner.clicked() {
            *prompt_to_send = Some(st.draft.trim().to_owned());
            st.draft.clear();
        }
        if busy && ui.button("Stop").clicked() {
            st.pending = None;
            st.log.push(Entry::Note("Stopped.".to_owned()));
        }
        if !busy && !st.log.is_empty() && ui.button("New chat").clicked() {
            let sess = st.session_usage;
            *st = State {
                session_usage: sess,
                ..State::default()
            };
        }
    });

    if st.session_usage.requests > 0 {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Chat: {} tok ({}) · Session: {}",
                format_tokens(st.conversation_usage.total_tokens()),
                format_usd(st.conversation_usage.estimated_usd),
                format_usd(st.session_usage.estimated_usd),
            ))
            .small()
            .color(p.muted),
        );
    }
}

fn draw_proposal_card(
    ui: &mut Ui,
    p: &kit::Palette,
    summary: &str,
    explanations: &[String],
    state: ProposalState,
    decision: &mut Option<bool>,
) {
    let border = if state == ProposalState::Waiting { p.accent } else { p.line };
    egui::Frame::new()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(9, 8))
        .show(ui, |ui| {
            ui.label(RichText::new("Proposed changes").small().color(p.muted));
            ui.label(RichText::new(summary).strong().size(12.5));
            for (i, e) in explanations.iter().enumerate() {
                ui.label(RichText::new(format!("{}. {e}", i + 1)).size(12.0));
            }
            ui.add_space(6.0);
            match state {
                ProposalState::Waiting => {
                    ui.horizontal(|ui| {
                        if kit::suggested_button(ui, "Apply").clicked() {
                            *decision = Some(true);
                        }
                        if ui.button("Reject").clicked() {
                            *decision = Some(false);
                        }
                    });
                }
                ProposalState::Applied => {
                    ui.label(RichText::new("Applied (one Undo reverts all).").small().color(p.muted));
                }
                ProposalState::Rejected => {
                    ui.label(RichText::new("Rejected.").small().color(p.muted));
                }
            }
        });
}

fn draw_settings(app: &mut WeaveApp, ui: &mut Ui, st: &mut State) {
    let p = app.palette;
    let names: Vec<(&str, &str)> = std::iter::once(("claude", "Claude"))
        .chain(PRESETS.iter().map(|pr| (pr.id, pr.name)))
        .collect();
    let current = if preset(&app.settings.assistant_provider).is_some() {
        app.settings.assistant_provider.as_str()
    } else {
        "claude"
    };
    let shown = names.iter().find(|(id, _)| *id == current).map_or("Claude", |(_, n)| *n);

    let field_w = ui.available_width().clamp(140.0, 260.0);
    ui.label(RichText::new("AI service").small().color(p.muted));
    let mut picked: Option<&'static str> = None;
    egui::ComboBox::from_id_salt("weave.assistant.service")
        .selected_text(shown)
        .width(field_w)
        .show_ui(ui, |ui| {
            for (id, name) in &names {
                if ui.selectable_label(*id == current, *name).clicked() {
                    picked = Some(id);
                }
            }
        });
    if let Some(id) = picked && id != current {
        app.settings.assistant_model = preset(id).map_or_else(|| DEFAULT_CLAUDE_MODEL.to_owned(), |pr| pr.model.to_owned());
        app.settings.assistant_address = preset(id).map_or_else(String::new, |pr| pr.address.to_owned());
        app.settings.assistant_provider = if id == "claude" { String::new() } else { id.to_owned() };
        app.settings.save(&app.paths.config);
    }

    let service = Service::of(app);
    ui.add_space(6.0);
    if service.custom() {
        ui.label(RichText::new("Server address (OpenAI-compatible /v1)").small().color(p.muted));
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.settings.assistant_address)
                    .hint_text(LOCAL_ADDRESS)
                    .desired_width(field_w),
            )
            .changed()
        {
            app.settings.save(&app.paths.config);
        }
        ui.add_space(4.0);
    }

    draw_model_picker(app, ui, st, &service, field_w);
    draw_key_box(app, ui, st, &service, field_w);
}

fn draw_model_picker(app: &mut WeaveApp, ui: &mut Ui, st: &mut State, service: &Service, field_w: f32) {
    let p = app.palette;
    ui.label(RichText::new("Model").small().color(p.muted));
    let mut known: Vec<(String, String)> = match service {
        Service::Claude => CLAUDE_MODELS.iter().map(|(i, n)| ((*i).to_owned(), (*n).to_owned())).collect(),
        Service::Other { provider, .. } => preset(provider)
            .map(|pr| pr.models.iter().map(|(i, n)| ((*i).to_owned(), (*n).to_owned())).collect())
            .unwrap_or_default(),
    };
    if st.models_of.as_ref().is_some_and(|s| s.key_file() == service.key_file()) {
        for m in &st.models {
            if !known.iter().any(|(i, _)| i == m) {
                known.push((m.clone(), m.clone()));
            }
        }
    }
    let cur_model = if *service == Service::Claude {
        claude_model(app).to_owned()
    } else {
        app.settings.assistant_model.trim().to_owned()
    };
    if !known.is_empty() {
        let mlabel = known.iter().find(|(i, _)| *i == cur_model).map(|(_, n)| n.as_str()).unwrap_or(&cur_model);
        egui::ComboBox::from_id_salt("weave.assistant.model")
            .selected_text(if mlabel.is_empty() { "Select model" } else { mlabel })
            .width(field_w)
            .show_ui(ui, |ui| {
                for (id, label) in &known {
                    if ui.selectable_label(*id == cur_model, label).clicked() {
                        app.settings.assistant_model = id.clone();
                        app.settings.save(&app.paths.config);
                    }
                }
            });
    }
    if (service.custom() || service.is_local_preset())
        && ui
            .add(
                egui::TextEdit::singleline(&mut app.settings.assistant_model)
                    .hint_text("Model ID (e.g. llama3.2, qwen2.5)")
                    .desired_width(field_w),
            )
            .changed()
    {
        app.settings.save(&app.paths.config);
    }

    if let Service::Other { address, .. } = service && !address.is_empty() {
        if let Some(rx) = &st.models_pending && let Ok(res) = rx.try_recv() {
            st.models_pending = None;
            match res {
                Ok(list) => {
                    st.models = list;
                    st.models_of = Some(service.clone());
                }
                Err(e) => st.log.push(Entry::Note(e)),
            }
        }
        if ui.small_button("Fetch available models").clicked() && st.models_pending.is_none() {
            let svc = service.clone();
            let k = read_key(app, service);
            let (tx, rx) = channel();
            st.models_pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(fetch_models(&svc, k.as_deref()));
            });
        }
    }
}

fn draw_key_box(app: &mut WeaveApp, ui: &mut Ui, st: &mut State, service: &Service, field_w: f32) {
    let p = app.palette;
    ui.add_space(6.0);
    if service.local() {
        ui.label(RichText::new("Runs locally on your computer — nothing leaves this PC.").small().color(p.muted));
        return;
    }
    let has_key = read_key(app, service).is_some();
    ui.label(RichText::new("API key (stored owner-only)").small().color(p.muted));
    if has_key {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Key ready").small().color(p.accent));
            if ui.small_button("Remove key").clicked() {
                forget_key(app, service);
            }
        });
    } else {
        ui.add(
            egui::TextEdit::singleline(&mut st.key_draft)
                .password(true)
                .hint_text("Paste API key…")
                .desired_width(field_w),
        );
        if ui
            .add_enabled(!st.key_draft.trim().is_empty(), egui::Button::new("Save key"))
            .clicked()
        {
            match save_key(app, service, &st.key_draft) {
                Ok(()) => {
                    st.key_draft.clear();
                    app.toast("Saved API key", false);
                }
                Err(e) => app.toast(e, true),
            }
        }
    }
    if !service.company().is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Sent to {} only when you click Send. Also reads keys saved by Bramble/Folio.", service.company()))
                .small()
                .color(p.muted),
        );
    }
}
