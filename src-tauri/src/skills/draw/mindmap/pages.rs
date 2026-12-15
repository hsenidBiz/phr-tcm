//! The two markdown pages `mindkit.py` writes beside the map: the test design
//! page and the test cases page. Same text, same order, same warnings.
//!
//! The file passed `check`, but the page code reads fields `check` does not
//! look at (documents, sources, notes, refs). Python would crash on a wrong
//! shape there; here a wrong shape is printed as Python would print it, or
//! left out, and nothing is indexed unchecked. The output is bounded by the
//! input: `check` refuses a repeated technique name and caps the UAC text, and
//! each test case is written once.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::skills::draw::mindmap::spec::{full_title, is_py_space, own_tags, NOT_AUTOMATED, RTM, TAGS};
use crate::skills::draw::mindmap::validate::Checked;
use crate::skills::draw::pyfmt::{py_repr, py_str, truthy};

pub const MAP_FILE: &str = "test-cases.svg";
pub const DESIGN_PAGE: &str = "test-design.md";
pub const CASES_PAGE: &str = "test-cases.md";

const PRIORITIES: [i64; 3] = [1, 2, 3];
/// Nodes deeper than this are not written (`check` refuses them anyway).
const MAX_WRITE_DEPTH: usize = 64;

pub struct Pages {
    pub design_md: String,
    pub cases_md: String,
    /// The warnings the page code adds, in the script's order.
    pub warnings: Vec<String>,
}

/// `id_list`: `["TC23","TC24","TC25","TC27","TC28"]` -> `TC23 to TC25, TC27, TC28`.
pub fn id_list(ids: &[String]) -> String {
    struct Run<'a> {
        first: &'a str,
        last: &'a str,
        end: Option<(&'a str, u64)>,
        size: usize,
    }
    let mut runs: Vec<Run> = Vec::new();
    for id in ids {
        let digits = id.bytes().rev().take_while(u8::is_ascii_digit).count();
        let split = id.len() - digits;
        let num = if digits == 0 { None } else { id[split..].parse::<u64>().ok().map(|n| (&id[..split], n)) };
        let continues = match (runs.last().and_then(|r| r.end), num) {
            (Some((p, last)), Some((prefix, n))) => p == prefix && last.checked_add(1) == Some(n),
            _ => false,
        };
        match (continues, runs.last_mut()) {
            (true, Some(r)) => {
                r.last = id;
                r.end = num;
                r.size += 1;
            }
            _ => runs.push(Run { first: id, last: id, end: num, size: 1 }),
        }
    }
    runs.iter()
        .map(|r| match r.size {
            1 => r.first.to_string(),
            2 => format!("{}, {}", r.first, r.last),
            _ => format!("{} to {}", r.first, r.last),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `cell`: a table cell.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn field(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key).map(py_str).unwrap_or_default()
}

/// What Python's `for x in v` gives for a JSON value, as text.
fn items(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(py_str).collect(),
        Value::String(s) => s.chars().map(String::from).collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

fn rows(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        _ => Vec::new(),
    }
}

fn as_row(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// The design page. Pushes its warnings.
fn design_page(c: &Checked, warnings: &mut Vec<String>) -> String {
    let spec = &c.spec;
    let get = |k: &str| spec.get(k);
    let title = get("title").map(py_str).unwrap_or_else(|| "Test design".into());
    let mut page = vec![format!("# {title}"), String::new()];
    if truthy(get("subtitle")) {
        page.push(get("subtitle").map(py_str).unwrap_or_default());
        page.push(String::new());
    }
    let names: Vec<String> = [("Module", get("module")), ("Feature", get("feature"))]
        .into_iter()
        .filter(|(_, v)| truthy(*v))
        .map(|(k, v)| format!("{k}: {}.", py_str(v.unwrap_or(&Value::Null))))
        .collect();
    page.push(names.join(" "));
    page.push(String::new());
    let documents = rows(get("documents"));
    let deviations = get("deviations").filter(|v| truthy(Some(v)));
    if !documents.is_empty() {
        page.push("| Source | File | Version |".into());
        page.push("|---|---|---|".into());
        let docs: Vec<Map<String, Value>> = documents.iter().map(|d| as_row(d)).collect();
        for d in &docs {
            let version = match d.get("version") {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => "None stated".to_string(),
            };
            page.push(format!(
                "| {} | {} | {} |",
                cell(&field(d, "source")),
                cell(&field(d, "file")),
                cell(&version)
            ));
        }
        page.push(String::new());
        if docs.iter().any(|d| !truthy(d.get("source"))) {
            warnings.push("documents: every row needs its source, such as Requirement, Code or Knowledge".into());
        }
        let used_code = docs.iter().any(|d| {
            let src = d.get("source").map(py_str).unwrap_or_default();
            let first = src.split(' ').next().unwrap_or("");
            first == "Code" || first == "Knowledge"
        });
        if !used_code && deviations.is_none() {
            warnings.push(
                "documents: no Code or Knowledge row. The design page must say which of them the run used, or list the accepted deviation"
                    .into(),
            );
        }
    } else {
        warnings.push(
            "no documents list: the sources of the run and their versions are not on the design page".into(),
        );
    }
    if let Some(dev) = deviations {
        page.push("This run went ahead with these deviations:".into());
        page.push(String::new());
        page.extend(items(dev).into_iter().map(|one| format!("- {one}")));
        page.push(String::new());
    }
    page.push(format!("![Test design mind map]({MAP_FILE})"));
    page.push(String::new());
    page.push(format!("Each test case, with its preconditions and steps, is in [{CASES_PAGE}]({CASES_PAGE})."));
    page.push(String::new());
    page.push("## Test design techniques".into());
    page.push(String::new());
    page.push(
        "| Technique | What it gives | Test scenario | How the test cases were derived | Why this technique | Test cases | Total |"
            .into(),
    );
    page.push("|---|---|---|---|---|---|---|".into());
    // technique -> scenario index -> (scenario name, case ids), in file order
    type Row<'r> = (usize, &'r str, Vec<String>);
    let mut by_tech: HashMap<&str, Vec<Row>> = HashMap::new();
    for (tech, idx, scenario, cid) in &c.derived {
        let list = by_tech.entry(tech.as_str()).or_default();
        match list.iter_mut().find(|e| e.0 == *idx) {
            Some(e) => e.2.push(cid.clone()),
            None => list.push((*idx, scenario, vec![cid.clone()])),
        }
    }
    for t in rows(get("techniques")) {
        let Some(t) = t.as_object() else { continue };
        let name_v = t.get("name").cloned().unwrap_or(Value::Null);
        let name = py_str(&name_v);
        let by_scenario = by_tech.get(name.as_str()).map(Vec::as_slice).unwrap_or(&[]);
        let n: usize = by_scenario.iter().map(|e| e.2.len()).sum();
        let mut first = true;
        for (idx, scenario, ids) in by_scenario {
            let (how, why) = c
                .design
                .get(*idx)
                .and_then(|d| d.iter().find(|e| e.0 == name))
                .map(|e| (e.1.as_str(), e.2.as_str()))
                .unwrap_or(("", ""));
            let lead = if first {
                format!("| {name} | {} |", cell(&field(t, "gives")))
            } else {
                "| | |".to_string()
            };
            let total = if first { n.to_string() } else { String::new() };
            page.push(format!("{lead} {scenario} | {} | {} | {} | {total} |", cell(how), cell(why), id_list(ids)));
            first = false;
        }
        if first {
            warnings.push(format!("technique {} has no test case", py_repr(&name_v)));
        }
    }
    page.push(String::new());
    page.push("## Priority and tags".into());
    page.push(String::new());
    page.push(format!(
        "Every test case also has these tags: {}. They are not drawn on the map.",
        c.common_tags.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ")
    ));
    page.push(String::new());
    page.push("| Priority or tag | Test cases | Total |".into());
    page.push("|---|---|---|".into());
    let none_if_empty = |ids: &[String]| {
        let s = id_list(ids);
        if s.is_empty() {
            "None".to_string()
        } else {
            s
        }
    };
    for (p, ids) in PRIORITIES.iter().zip(c.by_priority.iter()) {
        page.push(format!("| Priority {p} | {} | {} |", none_if_empty(ids), ids.len()));
    }
    for (tag, ids) in TAGS.iter().zip(c.by_tag.iter()) {
        page.push(format!("| `{tag}` | {} | {} |", none_if_empty(ids), ids.len()));
    }
    if c.left_out.is_empty() {
        page.push(String::new());
        page.push("Every test case is to be automated.".into());
    } else {
        let n: usize = c.counts.iter().sum();
        page.push(String::new());
        page.push(format!("{} of {n} test cases are to be automated.", n - c.left_out.len()));
        page.push(String::new());
        page.push("| Not to be automated | Reason |".into());
        page.push("|---|---|".into());
        for (id, title, reason) in &c.left_out {
            page.push(format!("| {id} {} | {} |", cell(title), cell(reason)));
        }
    }
    let first_uac = c.by_uac.first().map(|u| u.0.as_str()).unwrap_or("UAC 1.1");
    page.push(String::new());
    page.push("## Requirement traceability".into());
    page.push(String::new());
    page.push(format!(
        "Each UAC with the test cases that cover it. A test case has one tag for each of its UACs, such as `{RTM}{first_uac}`. RTM stands for Requirement Traceability Matrix."
    ));
    page.push(String::new());
    page.push("| UAC | Test cases | Total |".into());
    page.push("|---|---|---|".into());
    for (u, ids) in &c.by_uac {
        page.push(format!("| {} | {} | {} |", cell(u), none_if_empty(ids), ids.len()));
    }
    let changes: Vec<&Map<String, Value>> = rows(get("changes")).into_iter().filter_map(Value::as_object).collect();
    if !changes.is_empty() {
        page.push(String::new());
        page.push("## Change history".into());
        page.push(String::new());
        page.push("| Date | What changed |".into());
        page.push("|---|---|".into());
        for x in changes {
            page.push(format!("| {} | {} |", cell(&field(x, "date")), cell(&field(x, "what"))));
        }
    }
    page.join("\n") + "\n"
}

/// `write_cases`: one heading per node, one block per test case.
fn write_cases(
    spec: &Value,
    node: &Map<String, Value>,
    depth: usize,
    uacs: &HashMap<&str, &Vec<String>>,
    common: &[String],
    page: &mut Vec<String>,
    conflicts: &mut Vec<(String, String)>,
    layer: Option<&str>,
) {
    if depth > 0 {
        page.push(format!("{} {}", "#".repeat(depth + 1), node.get("label").map(py_str).unwrap_or_default()));
        page.push(String::new());
    }
    // The functional layer: the label of the top node on the way down.
    let own_label = node.get("label").filter(|v| truthy(Some(v))).map(py_str);
    let layer = layer.map(str::to_string).or(own_label);
    let layer = layer.as_deref();
    if depth < MAX_WRITE_DEPTH {
        for k in rows(node.get("children")).into_iter().filter_map(Value::as_object) {
            write_cases(spec, k, depth + 1, uacs, common, page, conflicts, layer);
        }
    }
    for c in rows(node.get("cases")).into_iter().filter_map(Value::as_object) {
        let id = field(c, "id");
        page.push(format!("{} {id}. {}", "#".repeat(depth + 2), full_title(spec, layer, c)));
        page.push(String::new());
        page.push(format!("- Test scenario: {}", field(c, "scenario")));
        let own_uacs: &[String] = uacs.get(id.as_str()).map(|u| u.as_slice()).unwrap_or(&[]);
        let case_uacs = own_uacs.join(", ");
        page.push(format!(
            "- Kind: {}. Priority: {}. UACs: {case_uacs}.",
            field(c, "type"),
            field(c, "priority")
        ));
        let mut tags: Vec<String> = own_tags(c).into_iter().map(String::from).collect();
        tags.extend(own_uacs.iter().map(|u| format!("{RTM}{u}")));
        tags.extend(common.iter().cloned());
        page.push(format!("- Tags: {}.", tags.join(", ")));
        let pre = rows(c.get("preconditions"));
        if pre.is_empty() {
            page.push("- Preconditions: the common preconditions.".into());
        } else {
            page.push("- Preconditions: the common preconditions, and:".into());
            page.extend(pre.into_iter().map(|p| format!("    - {}", py_str(p))));
        }
        if let Some(refs) = c.get("refs").filter(|v| truthy(Some(v))) {
            page.push(format!("- Sources: {}.", items(refs).join(", ")));
        }
        page.push(String::new());
        page.push("| Step | Action | Expected result |".into());
        page.push("|---|---|---|".into());
        for (i, st) in rows(c.get("steps")).into_iter().enumerate() {
            let st = as_row(st);
            page.push(format!("| {} | {} | {} |", i + 1, cell(&field(&st, "do")), cell(&field(&st, "expect"))));
        }
        page.push(String::new());
        if truthy(c.get("note")) {
            page.push(format!("Note: {}", field(c, "note")));
            page.push(String::new());
            if let Some(Value::String(n)) = c.get("note") {
                if let Some(rest) = n.strip_prefix("Conflict.") {
                    let cut = rest.split_once(NOT_AUTOMATED).map_or(rest, |(before, _)| before);
                    conflicts.push((id.clone(), cut.trim_matches(is_py_space).to_string()));
                }
            }
        }
    }
}

/// The test cases page. Pushes its warning.
fn cases_page(c: &Checked, warnings: &mut Vec<String>) -> String {
    let spec = &c.spec;
    let get = |k: &str| spec.get(k);
    let uacs: HashMap<&str, &Vec<String>> = c.case_uacs.iter().map(|(id, u)| (id.as_str(), u)).collect();
    let mut body = Vec::new();
    let mut conflicts = Vec::new();
    // the root has no cases of its own: only its topics
    for k in rows(get("topics")).into_iter().filter_map(Value::as_object) {
        write_cases(spec, k, 1, &uacs, &c.common_tags, &mut body, &mut conflicts, None);
    }
    let root_name = get("root").map(py_str).unwrap_or_default();
    let heading = format!("# Test cases: {root_name}");
    let mut page = vec![heading.trim_end_matches([':', ' ']).to_string(), String::new()];
    if truthy(get("subtitle")) {
        page.push(get("subtitle").map(py_str).unwrap_or_default());
        page.push(String::new());
    }
    page.push(format!("The map of these test cases is in [{DESIGN_PAGE}]({DESIGN_PAGE})."));
    page.push(String::new());
    page.push("## Common preconditions".into());
    page.push(String::new());
    page.push("These apply to every test case.".into());
    page.push(String::new());
    for (i, p) in rows(get("common_preconditions")).into_iter().enumerate() {
        page.push(format!("{}. {}", i + 1, py_str(p)));
    }
    let sources: Vec<&Map<String, Value>> = rows(get("sources")).into_iter().filter_map(Value::as_object).collect();
    if truthy(get("sources")) && !sources.is_empty() {
        page.push(String::new());
        page.push("## Sources".into());
        page.push(String::new());
        page.push("| Source | What it is |".into());
        page.push("|---|---|".into());
        for x in sources {
            page.push(format!("| {} | {} |", cell(&field(x, "name")), cell(&field(x, "what"))));
        }
    } else {
        warnings.push("no sources list: the test cases page does not say which sources the run used".into());
    }
    if !conflicts.is_empty() {
        page.push(String::new());
        page.push("## Conflicts between the sources".into());
        page.push(String::new());
        page.push(
            "The expected result follows the requirement. Each conflict needs an answer before the test case is run."
                .into(),
        );
        page.push(String::new());
        page.push("| Test case | Conflict |".into());
        page.push("|---|---|".into());
        for (id, text) in &conflicts {
            page.push(format!("| {id} | {} |", cell(text)));
        }
    }
    page.push(String::new());
    page.extend(body);
    page.join("\n").trim_end_matches(is_py_space).to_string() + "\n"
}

/// Both pages and the warnings they add, from a file that passed `check`.
pub fn pages(c: &Checked) -> Pages {
    let mut warnings = Vec::new();
    let design_md = design_page(c, &mut warnings);
    let cases_md = cases_page(c, &mut warnings);
    Pages { design_md, cases_md, warnings }
}
