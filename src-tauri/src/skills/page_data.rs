//! The data each preview-page block holds, checked by hand over JSON so the
//! assistant gets exact messages, every problem at once. One job: turn a
//! JSON value (or a workspace file's text) into typed block data, or say why not.

use serde_json::Value;

pub const BLOCKS: [&str; 9] = [
    "document_viewer",
    "file_picker",
    "diagram_area",
    "case_list",
    "question_list",
    "stage_table",
    "review_panel",
    "confirm_dialog",
    "markdown",
];

const MAX_DOCUMENT_CHARS: usize = 65_536;
const MAX_MARKDOWN_CHARS: usize = 32_768;
const MAX_SVG_BYTES: usize = 262_144;
const MAX_FILES: usize = 200;
const MAX_NAME_CHARS: usize = 200;
const MAX_CASES: usize = 300;
const MAX_STEPS: usize = 50;
const MAX_QUESTIONS: usize = 200;
const MAX_STAGES: usize = 50;
const MAX_ITEMS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    DocumentViewer,
    FilePicker,
    DiagramArea,
    CaseList,
    QuestionList,
    StageTable,
    ReviewPanel,
    ConfirmDialog,
    Markdown,
}

impl BlockKind {
    pub fn parse(s: &str) -> Option<BlockKind> {
        Some(match s {
            "document_viewer" => BlockKind::DocumentViewer,
            "file_picker" => BlockKind::FilePicker,
            "diagram_area" => BlockKind::DiagramArea,
            "case_list" => BlockKind::CaseList,
            "question_list" => BlockKind::QuestionList,
            "stage_table" => BlockKind::StageTable,
            "review_panel" => BlockKind::ReviewPanel,
            "confirm_dialog" => BlockKind::ConfirmDialog,
            "markdown" => BlockKind::Markdown,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            BlockKind::DocumentViewer => "document_viewer",
            BlockKind::FilePicker => "file_picker",
            BlockKind::DiagramArea => "diagram_area",
            BlockKind::CaseList => "case_list",
            BlockKind::QuestionList => "question_list",
            BlockKind::StageTable => "stage_table",
            BlockKind::ReviewPanel => "review_panel",
            BlockKind::ConfirmDialog => "confirm_dialog",
            BlockKind::Markdown => "markdown",
        }
    }

    /// Extensions a workspace file may have for this block; `None` = workspace
    /// files refused (review/confirm); `Some(&[])` = a folder (file_picker).
    pub fn workspace_exts(self) -> Option<&'static [&'static str]> {
        match self {
            BlockKind::DocumentViewer => Some(&[".md", ".txt"]),
            BlockKind::Markdown => Some(&[".md"]),
            BlockKind::DiagramArea => Some(&[".svg"]),
            BlockKind::CaseList | BlockKind::QuestionList | BlockKind::StageTable => {
                Some(&[".json"])
            }
            BlockKind::FilePicker => Some(&[]),
            BlockKind::ReviewPanel | BlockKind::ConfirmDialog => None,
        }
    }

    /// Whether a workspace file for this block is text taken as is (not JSON).
    fn is_plain_text(self) -> bool {
        matches!(
            self,
            BlockKind::DocumentViewer | BlockKind::Markdown | BlockKind::DiagramArea
        )
    }

    fn shape_sentence(self) -> &'static str {
        match self {
            BlockKind::DocumentViewer => "a document_viewer is markdown text",
            BlockKind::Markdown => "a markdown section is markdown text",
            BlockKind::FilePicker => "a file_picker is a list of file names",
            BlockKind::DiagramArea => "a diagram_area is an SVG drawing starting with <svg",
            BlockKind::CaseList => "a case_list is a list of cases, each with a title",
            BlockKind::QuestionList => "a question_list is a list of { question, answer }",
            BlockKind::StageTable => "a stage_table is a list of { stage, state, note }",
            BlockKind::ReviewPanel => "a review_panel is { prompt, items }",
            BlockKind::ConfirmDialog => "a confirm_dialog is { question, detail }",
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewStep {
    pub action: String,
    pub expected: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewCase {
    pub title: String,
    pub priority: Option<u8>,
    pub tags: Vec<String>,
    pub preconditions: Option<String>,
    pub steps: Vec<PreviewStep>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewQuestion {
    pub question: String,
    pub answer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct PreviewStage {
    pub stage: String,
    pub state: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(tag = "block", rename_all = "snake_case")]
pub enum BlockData {
    DocumentViewer { text: String },
    FilePicker { files: Vec<String> },
    DiagramArea { svg: String },
    CaseList { cases: Vec<PreviewCase> },
    QuestionList { questions: Vec<PreviewQuestion> },
    StageTable { stages: Vec<PreviewStage> },
    ReviewPanel { prompt: String, items: Vec<String> },
    ConfirmDialog { question: String, detail: Option<String> },
    Markdown { text: String },
}

/// Collects messages, each prefixed with the field, so every problem is reported.
struct Errors<'a> {
    field: &'a str,
    list: Vec<String>,
}

impl<'a> Errors<'a> {
    fn new(field: &'a str) -> Self {
        Errors { field, list: Vec::new() }
    }

    fn add(&mut self, text: impl AsRef<str>) {
        let msg = format!("{}: {}", self.field, text.as_ref());
        if !self.list.contains(&msg) {
            self.list.push(msg);
        }
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// A string within `1..=max` characters after trimming (kept as given).
fn text_within(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?;
    let n = chars(s.trim());
    (1..=max).contains(&n).then(|| s.to_string())
}

/// An optional string field: absent or null is `None`; any other non-string is a mistake.
fn opt_text(obj: &serde_json::Map<String, Value>, key: &str) -> Result<Option<String>, ()> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(()),
    }
}

fn string_list(v: &Value) -> Option<Vec<String>> {
    v.as_array()?.iter().map(|x| x.as_str().map(str::to_string)).collect()
}

/// Data for `kind` from a JSON value; `field` prefixes every message.
/// Every problem is returned, not the first.
pub fn block_data(kind: BlockKind, value: &Value, field: &str) -> Result<BlockData, Vec<String>> {
    let mut e = Errors::new(field);
    let data = match kind {
        BlockKind::DocumentViewer => text_block(kind, value, MAX_DOCUMENT_CHARS, &mut e)
            .map(|text| BlockData::DocumentViewer { text }),
        BlockKind::Markdown => text_block(kind, value, MAX_MARKDOWN_CHARS, &mut e)
            .map(|text| BlockData::Markdown { text }),
        BlockKind::FilePicker => files(value, &mut e).map(|files| BlockData::FilePicker { files }),
        BlockKind::DiagramArea => svg(value, &mut e).map(|svg| BlockData::DiagramArea { svg }),
        BlockKind::CaseList => cases(value, &mut e).map(|cases| BlockData::CaseList { cases }),
        BlockKind::QuestionList => {
            questions(value, &mut e).map(|questions| BlockData::QuestionList { questions })
        }
        BlockKind::StageTable => {
            stages(value, &mut e).map(|stages| BlockData::StageTable { stages })
        }
        BlockKind::ReviewPanel => review(value, &mut e),
        BlockKind::ConfirmDialog => confirm(value, &mut e),
    };
    match data {
        Some(d) if e.list.is_empty() => Ok(d),
        _ => {
            if e.list.is_empty() {
                e.add(kind.shape_sentence());
            }
            Err(e.list)
        }
    }
}

/// Data for `kind` from a workspace file's text (`.json` parsed, `.md/.txt/.svg` taken as text).
pub fn block_data_from_text(
    kind: BlockKind,
    text: &str,
    field: &str,
) -> Result<BlockData, Vec<String>> {
    if kind.is_plain_text() {
        return block_data(kind, &Value::String(text.to_string()), field);
    }
    match serde_json::from_str::<Value>(text) {
        Ok(v) => block_data(kind, &v, field),
        Err(_) => Err(vec![format!("{field}: {}", kind.shape_sentence())]),
    }
}

fn text_block(kind: BlockKind, v: &Value, max: usize, e: &mut Errors) -> Option<String> {
    let Some(s) = v.as_str() else {
        e.add(kind.shape_sentence());
        return None;
    };
    if chars(s) > max {
        e.add(format!("at most {max} characters"));
    }
    Some(s.to_string())
}

fn files(v: &Value, e: &mut Errors) -> Option<Vec<String>> {
    let shape = BlockKind::FilePicker.shape_sentence();
    let Some(list) = v.as_array() else {
        e.add(shape);
        return None;
    };
    if list.len() > MAX_FILES {
        e.add(format!("at most {MAX_FILES} file names"));
    }
    let names: Option<Vec<String>> =
        list.iter().map(|x| text_within(x, MAX_NAME_CHARS)).collect();
    if names.is_none() {
        e.add(shape);
    }
    names
}

fn svg(v: &Value, e: &mut Errors) -> Option<String> {
    let Some(s) = v.as_str().filter(|s| starts_with_svg(s)) else {
        e.add(BlockKind::DiagramArea.shape_sentence());
        return None;
    };
    if s.len() > MAX_SVG_BYTES {
        e.add(format!("at most {MAX_SVG_BYTES} bytes"));
    }
    if let Some(what) = svg_problem(s) {
        e.add(format!("the SVG has {what} - TCM shows plain drawings only"));
    }
    Some(s.to_string())
}

/// True when, after whitespace, an XML prolog and comments, the text opens an `<svg`.
fn starts_with_svg(s: &str) -> bool {
    let mut rest = s.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(r) = rest.strip_prefix("<?") {
            match r.find("?>") {
                Some(i) => rest = r[i + 2..].trim_start(),
                None => return false,
            }
        } else if let Some(r) = rest.strip_prefix("<!--") {
            match r.find("-->") {
                Some(i) => rest = r[i + 3..].trim_start(),
                None => return false,
            }
        } else {
            break;
        }
    }
    let head: String = rest.chars().take(4).collect();
    head.eq_ignore_ascii_case("<svg")
}

/// `None` when the SVG is plain; otherwise what it carries.
pub fn svg_problem(svg: &str) -> Option<&'static str> {
    let low = svg.to_ascii_lowercase();
    if low.contains("<script") {
        return Some("a script");
    }
    if low.contains("<foreignobject") {
        return Some("a foreignObject");
    }
    if has_event_attribute(&low) {
        return Some("an event attribute");
    }
    if has_outside_link(&low) {
        return Some("an outside link");
    }
    None
}

/// An `on<letters>=` attribute: `on...` right after whitespace, a quote or a slash.
fn has_event_attribute(low: &str) -> bool {
    let b = low.as_bytes();
    let mut i = 0;
    while i + 2 < b.len() {
        let before_ok = i > 0 && matches!(b[i - 1], b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'/');
        if before_ok && b[i] == b'o' && b[i + 1] == b'n' {
            let mut j = i + 2;
            while j < b.len() && b[j].is_ascii_lowercase() {
                j += 1;
            }
            if j > i + 2 {
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < b.len() && b[j] == b'=' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// An `href=` / `xlink:href=` whose value does not start with `#`.
fn has_outside_link(low: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = low[from..].find("href") {
        let after = from + pos + 4;
        from = after;
        let rest = low[after..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let value = rest.trim_start().trim_start_matches(['"', '\'']);
        if !value.starts_with('#') {
            return true;
        }
    }
    false
}

fn cases(v: &Value, e: &mut Errors) -> Option<Vec<PreviewCase>> {
    let shape = BlockKind::CaseList.shape_sentence();
    let list = match v {
        Value::Array(a) => a,
        Value::Object(o) => match o.get("cases") {
            Some(Value::Array(a)) => a,
            _ => {
                e.add(shape);
                return None;
            }
        },
        _ => {
            e.add(shape);
            return None;
        }
    };
    if list.len() > MAX_CASES {
        e.add(format!("at most {MAX_CASES} cases"));
    }
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        if let Some(c) = one_case(item, i + 1, shape, e) {
            out.push(c);
        }
    }
    Some(out)
}

fn one_case(item: &Value, n: usize, shape: &str, e: &mut Errors) -> Option<PreviewCase> {
    let Some(obj) = item.as_object() else {
        e.add(shape);
        return None;
    };
    let title = match obj.get("title").and_then(|t| text_within(t, 256)) {
        Some(t) => t,
        None => {
            e.add(shape);
            return None;
        }
    };
    let priority = match obj.get("priority") {
        None | Some(Value::Null) => None,
        Some(p) => match p.as_u64().filter(|n| (1..=4).contains(n)) {
            Some(n) => Some(n as u8),
            None => {
                e.add(format!("case {n}: priority is 1 to 4"));
                None
            }
        },
    };
    let tags = match obj.get("tags") {
        None | Some(Value::Null) => Vec::new(),
        Some(t) => string_list(t).unwrap_or_else(|| {
            e.add(format!("case {n}: tags are a list of text"));
            Vec::new()
        }),
    };
    let preconditions = opt_text(obj, "preconditions").unwrap_or_else(|_| {
        e.add(format!("case {n}: preconditions are text"));
        None
    });
    let steps = steps(obj.get("steps"), n, e);
    Some(PreviewCase { title, priority, tags, preconditions, steps })
}

fn steps(v: Option<&Value>, n: usize, e: &mut Errors) -> Vec<PreviewStep> {
    let bad = format!("case {n}: steps are {{ action, expected }}");
    let list = match v {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => {
            e.add(bad);
            return Vec::new();
        }
    };
    if list.len() > MAX_STEPS {
        e.add(format!("case {n}: at most {MAX_STEPS} steps"));
    }
    let mut out = Vec::new();
    for s in list {
        let parsed = s.as_object().and_then(|o| {
            let action = o.get("action").and_then(Value::as_str)?.to_string();
            let expected = opt_text(o, "expected").ok()?;
            Some(PreviewStep { action, expected })
        });
        match parsed {
            Some(step) => out.push(step),
            None => e.add(&bad),
        }
    }
    out
}

fn questions(v: &Value, e: &mut Errors) -> Option<Vec<PreviewQuestion>> {
    let shape = BlockKind::QuestionList.shape_sentence();
    let Some(list) = v.as_array() else {
        e.add(shape);
        return None;
    };
    if list.len() > MAX_QUESTIONS {
        e.add(format!("at most {MAX_QUESTIONS} questions"));
    }
    let mut out = Vec::new();
    for item in list {
        let parsed = item.as_object().and_then(|o| {
            let question = text_within(o.get("question")?, 500)?;
            let answer = opt_text(o, "answer").ok()?;
            Some(PreviewQuestion { question, answer })
        });
        match parsed {
            Some(q) => out.push(q),
            None => e.add(shape),
        }
    }
    Some(out)
}

fn stages(v: &Value, e: &mut Errors) -> Option<Vec<PreviewStage>> {
    let shape = BlockKind::StageTable.shape_sentence();
    let Some(list) = v.as_array() else {
        e.add(shape);
        return None;
    };
    if list.len() > MAX_STAGES {
        e.add(format!("at most {MAX_STAGES} stages"));
    }
    let mut out = Vec::new();
    for item in list {
        let parsed = item.as_object().and_then(|o| {
            let stage = text_within(o.get("stage")?, 80)?;
            let state = text_within(o.get("state")?, 40)?;
            let note = opt_text(o, "note").ok()?;
            Some(PreviewStage { stage, state, note })
        });
        match parsed {
            Some(s) => out.push(s),
            None => e.add(shape),
        }
    }
    Some(out)
}

fn review(v: &Value, e: &mut Errors) -> Option<BlockData> {
    let shape = BlockKind::ReviewPanel.shape_sentence();
    let obj = v.as_object();
    let prompt = obj.and_then(|o| text_within(o.get("prompt")?, 500));
    let items = match obj.and_then(|o| o.get("items")) {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(i) => string_list(i),
    };
    let (Some(prompt), Some(items)) = (prompt, items) else {
        e.add(shape);
        return None;
    };
    if items.len() > MAX_ITEMS {
        e.add(format!("at most {MAX_ITEMS} items"));
    }
    Some(BlockData::ReviewPanel { prompt, items })
}

fn confirm(v: &Value, e: &mut Errors) -> Option<BlockData> {
    let shape = BlockKind::ConfirmDialog.shape_sentence();
    let obj = v.as_object();
    let question = obj.and_then(|o| text_within(o.get("question")?, 300));
    let detail = match obj {
        Some(o) => opt_text(o, "detail"),
        None => Err(()),
    };
    let (Some(question), Ok(detail)) = (question, detail) else {
        e.add(shape);
        return None;
    };
    if detail.as_deref().is_some_and(|d| chars(d) > 2000) {
        e.add("detail is at most 2000 characters");
    }
    Some(BlockData::ConfirmDialog { question, detail })
}
