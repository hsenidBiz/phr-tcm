//! Declarative bulk edits to a draft: the restructuring an assistant
//! would otherwise do by writing a one-off script and re-emitting the
//! whole file.
//!
//! The problem with the script route is that every edit is bespoke, so
//! every edit is a fresh chance to drop a field, mangle a step, or lose
//! a work-item id. Here the operations are a fixed, tested vocabulary:
//! the assistant says WHAT to change, and this decides how.
//!
//! Every operation takes an optional `where` filter, so an edit can hit
//! one case, a tagged subset, or everything. Pure - no I/O, no ADO.

use crate::model::TestCase;

/// The only keys a `where` clause may carry. An unrecognised one used to be
/// ignored, which left an all-None filter - and `Filter::matches` reads that
/// as "every case", so one typo turned a targeted edit into a draft-wide
/// rewrite that reported success.
const FILTER_KEYS: [&str; 5] = ["title_contains", "has_tag", "module_is", "area_is", "at_index"];

/// First non-empty value among `keys`, using the file importer's own
/// lookup so the two paths cannot disagree about what a key means.
fn pick(v: &serde_json::Value, keys: &[&str]) -> String {
    crate::import_parser::json_value(v, keys)
        .map(crate::import_parser::value_to_string)
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[derive(Debug, Clone)]
pub enum Op {
    SetTags(String),
    AddTags(String),
    RemoveTags(String),
    SetModule(String),
    SetAutomationStatus(String),
    SetPreconditions(String),
    /// Overwrite the app-only `area` path (never sent to Azure DevOps);
    /// normalised, so "a/b" and "a / b" write the same thing. Empty clears.
    SetArea(String),
    /// Overwrite the local reviewer notes (never sent to Azure DevOps).
    SetReviewerNotes(String),
    /// Replace the case's findings - the problems an assistant found in the
    /// case, its spec or the code. File-only, like the notes; the one
    /// field of this kind an assistant is meant to write.
    SetFindings(Vec<crate::model::CaseFinding>),
    /// Literal find/replace across the title.
    ReplaceInTitle { find: String, replace: String },
    /// Literal find/replace across the local reviewer notes - the bulk
    /// repair for what check_spec_coverage finds there (round 6 §1: 347
    /// findings, every one a literal replacement, and no op could reach
    /// the field).
    ReplaceInNotes { find: String, replace: String },
    PrefixTitle(String),
    SuffixTitle(String),
    /// Literal find/replace across every step's action and expected.
    ReplaceInSteps { find: String, replace: String },
    /// Literal find/replace across the preconditions field.
    ReplaceInPreconditions { find: String, replace: String },
    /// Sort the whole draft: "title" | "module" | "tags" | "preconditions".
    SortBy(String),
    /// Stable grouping: cases sharing the field's value become contiguous,
    /// groups ordered by first appearance and within-group order kept -
    /// grouping that never destroys a deliberate sequence.
    GroupBy(String),
    /// Drop cases whose title repeats an earlier one.
    Dedupe,
    /// Add a step at the front of each matched case.
    PrependStep { action: String, expected: String },
    /// Add a step at the end of each matched case.
    AppendStep { action: String, expected: String },
    /// Remove steps whose action contains this text (case-insensitive) -
    /// the repair for a duplicated preamble.
    RemoveStepMatching(String),
    /// Drop the matched cases. Requires a `where` filter: an unfiltered
    /// remove would delete the whole draft, and nobody means that.
    RemoveCases,
    /// Insert new cases at a chosen position. Position matters because a
    /// draft's array order IS its spec order - the one reading no field
    /// encodes - and an insert that always appended silently destroyed it
    /// once per edited case (round 5 §13).
    InsertCases { cases: Vec<TestCase>, position: InsertPos },
    /// Replace each step whose action contains `find` with the `into`
    /// sequence, at the same index.
    SplitStep { find: String, into: Vec<crate::steps_xml::Step> },
    /// Round 8 §7.2 - see normalise_citation_notes.
    NormaliseCitations,
    /// Attach a local file to a step (1-based). Read at upload, never here.
    AttachFile { path: String, step: usize },
    /// Take a step attachment off by file name (case-insensitive), from one
    /// step or every step. An existing one is unlinked at upload; a new one
    /// is simply dropped.
    RemoveAttachment { name: String, step: Option<usize> },
}

/// Every operation `parse_ops` accepts, in the order the tool description
/// lists them. One list, two readers: the unknown-op refusal and the MCP
/// tool description (mcp/catalogue.rs) are both built from it, so an op can no
/// longer be reachable and undocumented at the same time.
pub const SUPPORTED_OPS: [&str; 27] = [
    "set_tags", "add_tags", "remove_tags", "set_module", "set_automation_status",
    "set_preconditions", "set_area", "set_reviewer_notes", "set_findings", "prefix_title", "suffix_title",
    "replace_in_title", "replace_in_steps", "replace_in_notes", "replace_in_preconditions",
    "normalise_citations", "prepend_step", "append_step", "remove_step_matching", "split_step",
    "sort_by", "group_by", "dedupe", "remove_cases", "insert_cases", "attach_file", "remove_attachment",
];

/// The writing guide's "Transform ops" section: which keys each op reads,
/// the `where` selectors and how replaces count. `transform_cases`'s own
/// description lists the ops (`SUPPORTED_OPS`) and points here.
pub fn ops_reference() -> String {
    format!(
        "## Transform ops\n\
        `transform_cases` applies its `operations` in order. Every op it accepts: {ops}.\n\n\
        Which keys each op reads:\n\
        - set_tags, add_tags, remove_tags, set_module, set_automation_status, set_preconditions, \
        set_area, set_reviewer_notes, prefix_title, suffix_title, sort_by and group_by take `{{value}}`. \
        sort_by and group_by values: title, module, tags, preconditions.\n\
        - set_findings takes `{{value: [...]}}`, a list of `{{kind, subject, title, detail}}` objects \
        (kind is test_case, spec or code) that REPLACES the matched cases' findings - the problems you \
        found in the case, its spec or the code.\n\
        - replace_in_title, replace_in_steps, replace_in_notes and replace_in_preconditions take \
        `{{find, replace}}`. replace_in_notes edits the local reviewer_notes - the bulk repair for \
        check_spec_coverage findings. Replace ops are literal, case-sensitive and replace EVERY \
        occurrence; the report gives the occurrence count and names cases left alone for differing \
        capitalisation.\n\
        - normalise_citations takes only `where`: it moves a Spec: line above its blockquote and quotes \
        it, or writes the exemption form for a table or code block, and leaves anything with two \
        pointers or two blocks for a person.\n\
        - prepend_step and append_step take `{{action, expected}}`; remove_step_matching takes \
        `{{value|find|action}}` (a substring of a step's action); split_step takes \
        `{{find, into: [{{action, expected}}, ...]}}` and replaces each matching step with that sequence.\n\
        - attach_file takes `{{path, step}}` plus a REQUIRED `where` naming the case (a full local path, step counted from 1) and adds that \
        file to the step - it is refused without `where`, so one file never lands on every case; remove_attachment takes `{{name, step?}}` (the file name; every step when `step` \
        is left out) and takes it off. Neither reaches Azure DevOps until the case is uploaded.\n\
        - remove_cases takes only a required `where`; insert_cases takes `{{cases}}` and optionally ONE \
        of at_index (zero-based), before or after (a title fragment) - without one it appends; dedupe \
        takes nothing (the first copy wins, nothing is merged).\n\n\
        Every op accepts `where` with title_contains, has_tag, module_is, area_is and at_index. area_is \
        matches the normalised area path case-insensitively (\"\" selects cases with no area); at_index \
        (zero-based position in the current draft) is the selector of last resort when two cases share \
        a title.\n\n\
        There is no op for `comment`: it is the developer's field and is never written by an assistant. \
        A key an op does not read is reported in `ignored`, never silently dropped. An in-place write \
        (`path` with `in_place: true`) keeps the file's other fields (`specs`, `comments`); without it \
        the response carries the file's `specs` for you to write back. The report's `applied` lines give \
        the count of cases actually MODIFIED for find-driven ops, its `warnings` what an op declined to \
        do, and its `ignored` everything passed that was not used - read all three.\n",
        ops = SUPPORTED_OPS.join(", ")
    )
}

/// Where `insert_cases` puts its cases.
#[derive(Debug, Clone, PartialEq)]
pub enum InsertPos {
    End,
    /// Zero-based index into the case array, clamped to the end.
    Index(usize),
    /// Before the first case whose title contains this (case-insensitive).
    Before(String),
    /// After the first case whose title contains this (case-insensitive).
    After(String),
}

/// Which cases an operation applies to. Absent means all of them.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Case-insensitive substring of the title.
    pub title_contains: Option<String>,
    /// Case-insensitive exact tag match.
    pub has_tag: Option<String>,
    /// Case-insensitive exact module match.
    pub module_is: Option<String>,
    /// Case-insensitive match of the normalised area path. `Some("")`
    /// selects the cases that have no area.
    pub area_is: Option<String>,
    /// Zero-based position in the draft as it stands when the op runs -
    /// the same numbering `insert_cases`' at_index uses. The selector of
    /// last resort: two cases whose titles converged (a fan-out hazard,
    /// round 6 §5) match identically on every text filter, and this is
    /// the only way to address exactly one of them.
    pub at_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Operation {
    pub op: Op,
    pub filter: Filter,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct TransformReport {
    /// One line per operation: what it did and how many cases it touched.
    pub applied: Vec<String>,
    /// Anything an operation declined to do. `applied` counts cases it
    /// touched, which said nothing about a case it deliberately left
    /// alone - and the caller reads this report instead of diffing the
    /// draft by hand.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Everything the tool was GIVEN and did not use: unknown operation
    /// keys, unknown fields on inserted cases, unknown body arguments.
    /// Round 5 §15's rule - "echo what you ignored" - because a tool that
    /// silently drops input is the hand-rolled-script hazard one layer
    /// down, and harder to notice because the report looks clean.
    #[serde(default)]
    pub ignored: Vec<String>,
    pub cases_in: usize,
    pub cases_out: usize,
}

impl Filter {
    /// `i` is the case's position in the draft as this op sees it - the
    /// numbering the report and `insert_cases`' at_index already use.
    fn matches_at(&self, c: &TestCase, i: usize) -> bool {
        if let Some(want) = self.at_index {
            if i != want {
                return false;
            }
        }
        self.matches(c)
    }

    fn matches(&self, c: &TestCase) -> bool {
        if let Some(t) = &self.title_contains {
            if !c.title.to_lowercase().contains(&t.to_lowercase()) {
                return false;
            }
        }
        if let Some(tag) = &self.has_tag {
            if !split_tags(&c.tags).iter().any(|x| x.eq_ignore_ascii_case(tag)) {
                return false;
            }
        }
        if let Some(m) = &self.module_is {
            if !c.module_value.trim().eq_ignore_ascii_case(m.trim()) {
                return false;
            }
        }
        if let Some(a) = &self.area_is {
            let want = crate::import_parser::normalise_area(a).to_lowercase();
            if crate::import_parser::normalise_area(&c.area).to_lowercase() != want {
                return false;
            }
        }
        true
    }
}

fn split_tags(raw: &str) -> Vec<String> {
    raw.split([';', ','])
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn join_tags(tags: &[String]) -> String {
    tags.join("; ")
}

fn str_of(v: &serde_json::Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

/// `set_findings` takes a list in the file's own shape: objects with
/// `kind` (test_case, spec or code), `subject`, `title`, `detail`, or a
/// bare string for a finding about the case itself. The whole op is
/// refused on a bad entry rather than writing a partial list - the report
/// would otherwise say "set" about a list missing what was asked for.
fn findings_of(v: &serde_json::Value, label: &str) -> Result<Vec<crate::model::CaseFinding>, String> {
    let Some(list) = v["value"].as_array() else {
        return Err(format!(
            "{label}: set_findings needs \"value\" as a list of {{kind, subject, title, detail}} objects (or strings)."
        ));
    };
    let mut out = Vec::with_capacity(list.len());
    for (k, rf) in list.iter().enumerate() {
        let (kind, subject, title, detail) = match rf {
            serde_json::Value::String(s) => ("test_case".to_string(), String::new(), s.trim().to_string(), String::new()),
            serde_json::Value::Object(_) => (
                rf["kind"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("test_case").to_string(),
                str_of(rf, "subject").trim().to_string(),
                str_of(rf, "title").trim().to_string(),
                str_of(rf, "detail").trim().to_string(),
            ),
            _ => return Err(format!("{label}: findings entry {} must be an object or a string.", k + 1)),
        };
        if !crate::model::FINDING_KINDS.contains(&kind.as_str()) {
            return Err(format!(
                "{label}: findings entry {}: kind \"{kind}\" is not test_case, spec or code.",
                k + 1
            ));
        }
        if title.is_empty() {
            return Err(format!("{label}: findings entry {} has no title.", k + 1));
        }
        out.push(crate::model::CaseFinding { kind, subject, title, detail });
    }
    Ok(out)
}

/// Shared by every `replace_in_*` op: how many times `find` occurs in
/// `field` (exact, case-sensitive), and whether `field` has NO exact hit
/// but does have one once case is ignored - a capitalisation variant the
/// replace will silently skip. Callers OR the bool across the fields (and,
/// for steps, across a case's steps) and count `variants` at most once per
/// case - see review of round 8 §10.
fn count_hits(field: &str, find: &str) -> (usize, bool) {
    let occurrences = field.matches(find).count();
    let variant_only =
        !field.contains(find) && field.to_lowercase().contains(&find.to_lowercase());
    (occurrences, variant_only)
}

/// A string the caller MUST have written, distinguishing "absent" from
/// "deliberately empty".
///
/// `str_of` cannot tell those apart - both come back as "" - and every
/// set_* op then wrote that empty string over the field on every matched
/// case and reported it as applied. Clearing a field is a legitimate edit,
/// so the fix is not to reject "": it is to insist the key be present, so
/// a typo like "vlaue" fails loudly instead of blanking the draft.
fn required_str(v: &serde_json::Value, key: &str, label: &str) -> Result<String, String> {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => Ok(s.to_string()),
        Some(_) => Err(format!("{label}: \"{key}\" must be a string.")),
        None => Err(format!(
            "{label}: requires a \"{key}\". Pass \"\" explicitly to clear the field."
        )),
    }
}

fn parse_filter(v: &serde_json::Value, label: &str) -> Result<Filter, String> {
    let f = &v["where"];
    if f.is_null() {
        return Ok(Filter::default()); // no clause = every case, as documented
    }
    let obj = f
        .as_object()
        .ok_or_else(|| format!("{label}: \"where\" must be an object."))?;
    for key in obj.keys() {
        if !FILTER_KEYS.contains(&key.as_str()) {
            return Err(format!(
                "{label}: \"where\" has an unknown key \"{key}\". Use one of: {}.",
                FILTER_KEYS.join(", ")
            ));
        }
    }
    for key in ["title_contains", "has_tag", "module_is", "area_is"] {
        if obj.get(key).is_some_and(|x| !x.is_string()) {
            return Err(format!("{label}: \"where.{key}\" must be a string."));
        }
    }
    let at_index = match obj.get("at_index") {
        None => None,
        Some(v) => Some(v.as_u64().ok_or_else(|| {
            format!("{label}: \"where.at_index\" must be a non-negative integer.")
        })? as usize),
    };
    Ok(Filter {
        title_contains: f["title_contains"].as_str().map(str::to_string),
        has_tag: f["has_tag"].as_str().map(str::to_string),
        module_is: f["module_is"].as_str().map(str::to_string),
        area_is: f["area_is"].as_str().map(str::to_string),
        at_index,
    })
}

/// Read the `operations` array an assistant sends. Errors name the
/// offending entry rather than silently skipping it - a dropped edit that
/// looks applied is the worst outcome here.
pub fn parse_ops(raw: &serde_json::Value) -> Result<Vec<Operation>, String> {
    parse_ops_full(raw).map(|(ops, _)| ops)
}

/// As `parse_ops`, also returning what was IGNORED: keys an op does not
/// read, and fields `insert_cases` will discard. The route folds these
/// into the report's `ignored` list - §15's "echo what you ignored".
pub fn parse_ops_full(
    raw: &serde_json::Value,
) -> Result<(Vec<Operation>, Vec<String>), String> {
    let list = raw
        .as_array()
        .ok_or("\"operations\" must be a list of operation objects.")?;
    let mut out = vec![];
    let mut ignored: Vec<String> = vec![];
    for (i, v) in list.iter().enumerate() {
        let label = format!("operation {}", i + 1);
        if let (Some(obj), Some(name)) = (v.as_object(), v["op"].as_str()) {
            for k in obj.keys() {
                if !known_keys(name).contains(&k.as_str()) {
                    ignored.push(format!(
                        "{label}: \"{k}\" is not read by {name} - it was ignored. {name} reads: {}.",
                        known_keys(name).join(", ")
                    ));
                }
            }
        }
        if v["op"].as_str() == Some("insert_cases") {
            if let Some(list) = v["cases"].as_array() {
                for (j, rv) in list.iter().enumerate() {
                    let unknown = insert_case_unknown_keys(rv);
                    if !unknown.is_empty() {
                        ignored.push(format!(
                            "{label}: cases[{j}] carries fields the draft format does not keep - \
                             discarded: {}.",
                            unknown.join(", ")
                        ));
                    }
                    for (k, sv) in rv["steps"].as_array().into_iter().flatten().enumerate() {
                        // What the reader actually kept, not a second,
                        // looser guess at the same question - a step given
                        // under an alias (`"step"`, `"result"`) or as a
                        // valid `{"shared": id}` is not blank even though
                        // it has no `action`/`shared` key by those exact
                        // names.
                        if !crate::import_parser::step_is_kept(sv) {
                            ignored.push(format!(
                                "{label}: cases[{j}] step {} has no action - dropped, as the importer would.",
                                k + 1
                            ));
                        }
                    }
                }
            }
        }
        let name = v["op"].as_str().ok_or(format!("{label}: missing \"op\"."))?;
        // Only read for the ops that take one; required_str below is what
        // actually guards them.
        let value = str_of(v, "value");
        let op = match name {
            "set_tags" => Op::SetTags(required_str(v, "value", &label)?),
            "add_tags" => Op::AddTags(required_str(v, "value", &label)?),
            "remove_tags" => Op::RemoveTags(required_str(v, "value", &label)?),
            "set_module" => Op::SetModule(required_str(v, "value", &label)?),
            "set_automation_status" => {
                if value != "Not Automated" && value != "Planned" {
                    return Err(format!(
                        "{label}: automation status must be \"Not Automated\" or \"Planned\"."
                    ));
                }
                Op::SetAutomationStatus(value)
            }
            "set_preconditions" => Op::SetPreconditions(required_str(v, "value", &label)?),
            "set_area" => Op::SetArea(crate::import_parser::normalise_area(&required_str(v, "value", &label)?)),
            "set_reviewer_notes" => Op::SetReviewerNotes(required_str(v, "value", &label)?),
            "set_findings" => Op::SetFindings(findings_of(v, &label)?),
            "replace_in_title" => Op::ReplaceInTitle {
                find: str_of(v, "find"),
                replace: str_of(v, "replace"),
            },
            "replace_in_notes" => Op::ReplaceInNotes {
                find: str_of(v, "find"),
                replace: str_of(v, "replace"),
            },
            "prefix_title" => Op::PrefixTitle(value),
            "suffix_title" => Op::SuffixTitle(value),
            "replace_in_steps" => Op::ReplaceInSteps {
                find: str_of(v, "find"),
                replace: str_of(v, "replace"),
            },
            "replace_in_preconditions" => Op::ReplaceInPreconditions {
                find: str_of(v, "find"),
                replace: str_of(v, "replace"),
            },
            "sort_by" | "group_by" => {
                if !["title", "module", "tags", "preconditions"].contains(&value.as_str()) {
                    return Err(format!(
                        "{label}: {name} takes \"title\", \"module\", \"tags\" or \"preconditions\"."
                    ));
                }
                if name == "sort_by" { Op::SortBy(value) } else { Op::GroupBy(value) }
            }
            "dedupe" => Op::Dedupe,
            "normalise_citations" => Op::NormaliseCitations,
            "prepend_step" | "append_step" => {
                let action = str_of(v, "action");
                if action.trim().is_empty() {
                    return Err(format!("{label}: {name} needs a non-empty \"action\"."));
                }
                let expected = str_of(v, "expected");
                if name == "prepend_step" {
                    Op::PrependStep { action, expected }
                } else {
                    Op::AppendStep { action, expected }
                }
            }
            "remove_step_matching" => {
                // `action` is accepted as a third alias because the schema's
                // own field list makes it LOOK right (prepend/append use it)
                // - round 5 §11 walked into exactly that trap. The error
                // names every accepted key, the way the unknown-op error
                // already names every op.
                let find = [value.clone(), str_of(v, "find"), str_of(v, "action")]
                    .into_iter()
                    .find(|s| !s.trim().is_empty())
                    .unwrap_or_default();
                if find.trim().is_empty() {
                    return Err(format!(
                        "{label}: remove_step_matching needs \"value\", \"find\" or \"action\" - \
                         the text to match against step actions."
                    ));
                }
                Op::RemoveStepMatching(find)
            }
            "split_step" => {
                // The commonest edit when tightening steps toward one action
                // each - round 5 §13 rebuilt 18 cases with remove+prepend
                // chains for want of this. Every step whose action contains
                // `find` is replaced, in place, by the `into` sequence.
                let find = if value.is_empty() { str_of(v, "find") } else { value.clone() };
                if find.trim().is_empty() {
                    return Err(format!(
                        "{label}: split_step needs \"value\" or \"find\" - the step text to split."
                    ));
                }
                let into_raw = v["into"]
                    .as_array()
                    .ok_or(format!(
                        "{label}: split_step needs \"into\" - a list of {{action, expected}} \
                         steps that replace the matched step."
                    ))?;
                let mut into = vec![];
                for (j, sv) in into_raw.iter().enumerate() {
                    let action = sv["action"].as_str().unwrap_or("").to_string();
                    if action.trim().is_empty() {
                        return Err(format!("{label}: into[{j}] has no \"action\"."));
                    }
                    into.push(crate::steps_xml::Step {
                        action,
                        expected: sv["expected"].as_str().unwrap_or("").to_string(),
                        shared: None,
                        attachments: vec![],
                    });
                }
                if into.is_empty() {
                    return Err(format!("{label}: split_step got an empty \"into\" list."));
                }
                Op::SplitStep { find, into }
            }
            "attach_file" => {
                let path = str_of(v, "path").trim().to_string();
                if path.is_empty() {
                    return Err(format!("{label}: attach_file needs \"path\" - the full local path of the file."));
                }
                if !crate::test_files::is_plain_local_path(&path) {
                    return Err(format!(
                        "{label}: attach_file \"path\" must be a full path on a local drive, like C:/shots/login.png."
                    ));
                }
                // Without a filter every case would get the file - one
                // screenshot, a separate blob on every work item.
                let f = &v["where"];
                if f["title_contains"].as_str().is_some_and(|t| t.trim().is_empty()) {
                    return Err(format!(
                        "{label}: attach_file got an empty \"where.title_contains\" - it matches every title. \
                         Name part of a title, or use at_index."
                    ));
                }
                let has_filter = f["title_contains"].as_str().is_some()
                    || f["has_tag"].as_str().is_some()
                    || f["module_is"].as_str().is_some()
                    || f["area_is"].as_str().is_some()
                    || f["at_index"].as_u64().is_some();
                if !has_filter {
                    return Err(format!(
                        "{label}: attach_file requires a \"where\" filter naming the case(s) to attach to - \
                         without one it would attach the file to every case."
                    ));
                }
                let step = v["step"].as_u64().filter(|n| *n >= 1).ok_or(format!(
                    "{label}: attach_file needs \"step\" - the step to attach to, counted from 1."
                ))?;
                Op::AttachFile { path, step: step as usize }
            }
            "remove_attachment" => {
                let name = str_of(v, "name").trim().to_string();
                if name.is_empty() {
                    return Err(format!("{label}: remove_attachment needs \"name\" - the file name to take off."));
                }
                let step = match v.get("step") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(n) => Some(n.as_u64().filter(|n| *n >= 1).ok_or(format!(
                        "{label}: remove_attachment \"step\" must be a step number counted from 1."
                    ))? as usize),
                };
                Op::RemoveAttachment { name, step }
            }
            "remove_cases" => {
                let f = &v["where"];
                // `"x".contains("")` is true for every title, so an empty
                // title_contains reads as a filter while selecting every case.
                if f["title_contains"].as_str().is_some_and(|t| t.trim().is_empty()) {
                    return Err(format!(
                        "{label}: remove_cases got an empty \"where.title_contains\" - it matches \
                         every title, so it is not a filter. Name part of a title, or use at_index."
                    ));
                }
                let has_filter = f["title_contains"].as_str().is_some()
                    || f["has_tag"].as_str().is_some()
                    || f["module_is"].as_str().is_some()
                    || f["area_is"].as_str().is_some()
                    || f["at_index"].as_u64().is_some();
                if !has_filter {
                    return Err(format!(
                        "{label}: remove_cases requires a \"where\" filter - an unfiltered remove would delete every case."
                    ));
                }
                Op::RemoveCases
            }
            "insert_cases" => {
                // Lenient, like the importer: only a title is required,
                // and "module" is what draft JSON actually calls the
                // field. Strict serde would reject every real draft.
                let raw = v["cases"]
                    .as_array()
                    .ok_or(format!("{label}: \"cases\" must be a list of test-case objects."))?;
                let mut cases = vec![];
                for (j, rv) in raw.iter().enumerate() {
                    let title = crate::import_parser::case_title_of(rv);
                    if title.is_empty() {
                        return Err(format!("{label}: cases[{j}] has no title."));
                    }
                    // The importer's own step reader: action/expected
                    // aliases and a `{"shared": id}` reference all read the
                    // way a real import would read them, and a step with
                    // neither an action nor a valid shared id is dropped
                    // here too - keeping it only defers the loss to the
                    // next import.
                    let steps = crate::import_parser::case_steps_of(rv);
                    if steps.is_empty() {
                        return Err(format!(
                            "{label}: cases[{j}] ('{title}') has no step with an action - the \
                             importer would drop it on the next import."
                        ));
                    }
                    // The importer's id reader: strings accepted, and only a
                    // real work item id - never a wrapped or truncated one.
                    let update_id = match crate::import_parser::read_case_id(
                        rv,
                        &["id", "test_case_id", "work_item_id", "update_id"],
                    ) {
                        None => None,
                        Some(Ok(id)) => Some(id),
                        Some(Err(raw)) => {
                            return Err(format!(
                                "{label}: cases[{j}] id '{raw}' is not a valid work item id - give a \
                                 positive whole number, or leave it out to create a new case."
                            ))
                        }
                    };
                    let priority = match crate::import_parser::read_priority(rv) {
                        None => None,
                        Some(Ok(p)) => Some(p),
                        Some(Err(why)) => return Err(format!("{label}: cases[{j}] ('{title}'): {why}")),
                    };
                    let removed_attachments = crate::import_parser::removed_attachments_of(rv);
                    cases.push(TestCase {
                        title,
                        steps,
                        tags: crate::import_parser::read_tags(rv),
                        automation_status: rv["automation_status"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or("Not Automated")
                            .to_string(),
                        module_value: rv["module"]
                            .as_str()
                            .or_else(|| rv["module_value"].as_str())
                            .unwrap_or("")
                            .to_string(),
                        preconditions: rv["preconditions"].as_str().unwrap_or("").to_string(),
                        update_id,
                        priority,
                        // The file importer's own alias lists, not a copy of
                        // them: the copy that used to live here was already
                        // one spelling short, and a case inserted by an
                        // assistant just lost its review context silently.
                        comment: pick(rv, &crate::import_parser::COMMENT_KEYS),
                        reviewer_notes: pick(rv, &crate::import_parser::REVIEWER_NOTES_KEYS),
                        area: pick(rv, &crate::import_parser::AREA_KEYS),
                        // A case inserted mid-draft has no position in
                        // either reading yet; the next optimize stamps both.
                        spec_order: None,
                        tester_order: None,
                        // An inserted case starts with no findings.
                        findings: vec![],
                        removed_attachments,
                        source: Default::default(),
                    });
                }
                if cases.is_empty() {
                    return Err(format!("{label}: insert_cases got an empty \"cases\" list."));
                }
                // `index`/`at`/`position` used to be accepted and silently
                // dropped - the §15 defect class. Now `at_index`/`before`/
                // `after` are real, exactly one may be given, and the old
                // spellings are named in the error rather than swallowed.
                let mut positions: Vec<InsertPos> = vec![];
                if let Some(n) = v["at_index"].as_u64() {
                    positions.push(InsertPos::Index(n as usize));
                }
                if let Some(t) = v["before"].as_str().filter(|t| !t.trim().is_empty()) {
                    positions.push(InsertPos::Before(t.to_string()));
                }
                if let Some(t) = v["after"].as_str().filter(|t| !t.trim().is_empty()) {
                    positions.push(InsertPos::After(t.to_string()));
                }
                if positions.len() > 1 {
                    return Err(format!(
                        "{label}: insert_cases takes at most ONE of \"at_index\", \"before\", \"after\"."
                    ));
                }
                for legacy in ["index", "at", "position"] {
                    if v.get(legacy).is_some() {
                        return Err(format!(
                            "{label}: insert_cases does not read \"{legacy}\" - use \"at_index\" \
                             (zero-based), \"before\" or \"after\" (a title fragment)."
                        ));
                    }
                }
                Op::InsertCases {
                    cases,
                    position: positions.pop().unwrap_or(InsertPos::End),
                }
            }
            "set_comment" => {
                return Err(format!(
                    "{label}: unknown op \"set_comment\". `comment` is the developer's field and \
                     is never written by an assistant; a problem you found is a finding - put \
                     it in the case's `findings` list. Supported: {}.",
                    SUPPORTED_OPS.join(", ")
                ))
            }
            other => {
                return Err(format!(
                    "{label}: unknown op \"{other}\". Supported: {}.",
                    SUPPORTED_OPS.join(", ")
                ))
            }
        };
        // A find/replace with an empty needle would splice the replacement
        // between every character - refuse rather than mangle the draft.
        if let Op::ReplaceInTitle { find, .. }
        | Op::ReplaceInSteps { find, .. }
        | Op::ReplaceInNotes { find, .. }
        | Op::ReplaceInPreconditions { find, .. } = &op
        {
            if find.is_empty() {
                return Err(format!("{label}: \"find\" must not be empty."));
            }
        }
        out.push(Operation {
            op,
            filter: parse_filter(v, &label)?,
        });
    }
    Ok((out, ignored))
}

/// What `normalise_citations` did to one note.
#[derive(Debug, Clone, PartialEq)]
pub enum CitationOutcome {
    Normalised,
    /// The block was a table or code: the pointer got the exemption form
    /// and the block was KEPT beneath it for the writer to fold into prose.
    Exempted(&'static str),
    Unchanged,
    /// More than one pointer or more than one block - refused, with why.
    ByHand(String),
}

/// Put a note's citation into the one shape the checker reads: prose,
/// `Spec:` line, `> "quote"`, remaining prose - in that order.
///
/// Round 8 §5: 66 notes needed exactly this, and the only route was
/// retyping every one. This is deliberately narrow - one pointer, one
/// blockquote run, or hands off - because a note with two of either has no
/// single right answer, and a wrong guess here corrupts a citation silently.
pub fn normalise_citation_notes(notes: &str) -> (String, CitationOutcome) {
    let lines: Vec<&str> = notes.lines().collect();
    let is_spec = |l: &str| l.trim_start().to_lowercase().starts_with("spec:");
    let is_block = |l: &str| l.trim_start().starts_with('>');

    let spec_lines: Vec<usize> = (0..lines.len()).filter(|&i| is_spec(lines[i])).collect();
    // Runs of consecutive blockquote lines, as (start, end-exclusive).
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < lines.len() {
        if is_block(lines[i]) {
            let start = i;
            while i < lines.len() && is_block(lines[i]) {
                i += 1;
            }
            runs.push((start, i));
        } else {
            i += 1;
        }
    }

    if spec_lines.len() > 1 || runs.len() > 1 {
        return (
            notes.to_string(),
            CitationOutcome::ByHand(format!(
                "{} Spec lines / {} blockquotes - normalise by hand",
                spec_lines.len(),
                runs.len()
            )),
        );
    }
    let (Some(&spec_at), Some(&(run_start, run_end))) = (spec_lines.first(), runs.first()) else {
        return (notes.to_string(), CitationOutcome::Unchanged);
    };

    let spec_line = lines[spec_at].trim().to_string();
    let block_lines: Vec<&str> = lines[run_start..run_end].to_vec();
    let stripped: Vec<String> = block_lines
        .iter()
        .map(|l| l.trim_start().trim_start_matches('>').trim().to_string())
        .collect();
    let first = stripped.first().map(String::as_str).unwrap_or("");
    let joined = stripped.join(" ");

    let unquotable: Option<&'static str> = if first.starts_with('|') {
        Some("table/diagram")
    } else if looks_like_code(&joined) {
        Some("code-not-prose")
    } else {
        None
    };

    // Already in the accepted shape? The run must be the first non-blank
    // line after the pointer, and either the pointer carries an exemption
    // (block kept as is) or the run is one `> "..."` line.
    let next_nonblank = (spec_at + 1..lines.len()).find(|&j| !lines[j].trim().is_empty());
    let run_follows = next_nonblank == Some(run_start);
    let spec_exempt = spec_line.to_lowercase().contains("no quotable text");
    let one_quoted_line = block_lines.len() == 1 && first.starts_with('"') && first.ends_with('"') && first.len() >= 2;
    if run_follows && ((unquotable.is_some() && spec_exempt) || (unquotable.is_none() && one_quoted_line && !spec_exempt)) {
        return (notes.to_string(), CitationOutcome::Unchanged);
    }

    let (new_spec, new_block, outcome) = match unquotable {
        Some(why) => {
            let spec = if spec_exempt { spec_line.clone() } else { format!("{spec_line} - no quotable text ({why})") };
            (spec, block_lines.iter().map(|l| l.trim_end().to_string()).collect::<Vec<_>>(), CitationOutcome::Exempted(why))
        }
        None => {
            let text = joined.trim_matches(|c| c == '"' || c == '\u{201c}' || c == '\u{201d}').trim().to_string();
            (spec_line.clone(), vec![format!("> \"{text}\"")], CitationOutcome::Normalised)
        }
    };

    // Everything that is neither the pointer nor the run, split at the
    // earlier of the two: what came before stays before, the rest follows.
    let cut = spec_at.min(run_start);
    let mut before: Vec<&str> = vec![];
    let mut after: Vec<&str> = vec![];
    for (j, l) in lines.iter().enumerate() {
        if j == spec_at || (run_start..run_end).contains(&j) {
            continue;
        }
        if j < cut { before.push(l) } else { after.push(l) }
    }
    let trim_blank = |v: &[&str]| -> Vec<String> {
        let s = v.iter().position(|l| !l.trim().is_empty()).unwrap_or(v.len());
        let e = v.iter().rposition(|l| !l.trim().is_empty()).map(|p| p + 1).unwrap_or(s);
        v[s..e].iter().map(|l| l.trim_end().to_string()).collect()
    };
    let before = trim_blank(&before);
    let after = trim_blank(&after);

    let mut out: Vec<String> = vec![];
    if !before.is_empty() {
        out.extend(before);
        out.push(String::new());
    }
    out.push(new_spec);
    out.push(String::new());
    out.extend(new_block);
    if !after.is_empty() {
        out.push(String::new());
        out.extend(after);
    }
    (out.join("\n"), outcome)
}

/// A blockquote that is code rather than a sentence: SQL, a comment
/// marker, or a fence. A quote of code is not a quote of the requirement.
fn looks_like_code(s: &str) -> bool {
    let t = s.trim_start();
    if t.starts_with("--") || t.contains("```") {
        return true;
    }
    let first = t.split_whitespace().next().unwrap_or("").to_uppercase();
    matches!(
        first.as_str(),
        "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "CREATE" | "ALTER" | "EXEC" | "DECLARE" | "WITH"
    )
}

pub fn apply(cases: Vec<TestCase>, ops: &[Operation]) -> (Vec<TestCase>, TransformReport) {
    let mut report = TransformReport {
        cases_in: cases.len(),
        ..Default::default()
    };
    let mut cases = cases;

    for operation in ops {
        let mut touched = 0usize;
        match &operation.op {
            // Whole-list operations ignore the filter by nature.
            Op::SortBy(key) => {
                cases.sort_by_key(|c| field_key(c, key));
                touched = cases.len();
                report.applied.push(format!("Sorted {} cases by {key}.", cases.len()));
            }
            Op::GroupBy(key) => {
                // Stable: groups appear in first-encounter order, and the
                // order WITHIN each group is exactly the input order.
                let mut buckets: Vec<(String, Vec<TestCase>)> = vec![];
                for c in cases.drain(..) {
                    let k = field_key(&c, key);
                    match buckets.iter_mut().find(|(bk, _)| *bk == k) {
                        Some((_, list)) => list.push(c),
                        None => buckets.push((k, vec![c])),
                    }
                }
                let groups = buckets.len();
                cases = buckets.into_iter().flat_map(|(_, list)| list).collect();
                touched = cases.len();
                report
                    .applied
                    .push(format!("Grouped {} cases by {key} into {groups} group(s).", cases.len()));
            }
            Op::RemoveCases => {
                let before = cases.len();
                // retain visits in order, so the running counter is each
                // case's position - what where.at_index addresses.
                let mut i = 0usize;
                cases.retain(|c| {
                    let keep = !operation.filter.matches_at(c, i);
                    i += 1;
                    keep
                });
                touched = before - cases.len();
                report.applied.push(format!("Removed {touched} case(s)."));
            }
            Op::InsertCases { cases: new_cases, position } => {
                touched = new_cases.len();
                // Resolved at APPLY time, against the array as it stands
                // after earlier operations. A before/after fragment that
                // matches nothing appends WITH a warning - dropping the
                // cases would lose data, and doing it silently would be
                // the §15 defect all over again.
                let at = match position {
                    InsertPos::End => cases.len(),
                    InsertPos::Index(i) => (*i).min(cases.len()),
                    InsertPos::Before(t) | InsertPos::After(t) => {
                        let needle = t.to_lowercase();
                        match cases.iter().position(|c| c.title.to_lowercase().contains(&needle)) {
                            Some(i) => {
                                if matches!(position, InsertPos::Before(_)) { i } else { i + 1 }
                            }
                            None => {
                                report.warnings.push(format!(
                                    "insert_cases: no case title contains '{t}' - inserted at \
                                     the end instead."
                                ));
                                cases.len()
                            }
                        }
                    }
                };
                let where_txt = match position {
                    InsertPos::End => "at the end".to_string(),
                    _ if at == cases.len() && !matches!(position, InsertPos::Index(_)) =>
                        "at the end".to_string(),
                    _ => format!("at index {at}"),
                };
                for (offset, c) in new_cases.iter().cloned().enumerate() {
                    cases.insert(at + offset, c);
                }
                report.applied.push(format!("Inserted {touched} case(s) {where_txt}."));
            }
            Op::Dedupe => {
                let before = cases.len();
                let mut seen: Vec<String> = vec![];
                cases.retain(|c| {
                    let k = c.title.trim().to_lowercase();
                    if seen.contains(&k) {
                        false
                    } else {
                        seen.push(k);
                        true
                    }
                });
                touched = before - cases.len();
                report.applied.push(format!("Removed {touched} duplicate case(s)."));
            }
            other => {
                // For the find-driven ops, `touched` (how many cases the
                // filter selected) says nothing about whether any TEXT
                // matched - with no filter it is always the whole draft,
                // which is no information at all (round 5 §12). `modified`
                // counts cases whose content actually changed, and that is
                // the number the report gives for those ops.
                let mut modified = 0usize;
                let (mut normalised, mut exempted, mut unchanged, mut by_hand) =
                    (0usize, 0usize, 0usize, 0usize);
                let (mut occurrences, mut variants, mut in_quotes) = (0usize, 0usize, 0usize);
                for (i, c) in cases.iter_mut().enumerate() {
                    if !operation.filter.matches_at(c, i) {
                        continue;
                    }
                    touched += 1;
                    let before_snapshot = matches!(
                        other,
                        Op::ReplaceInTitle { .. }
                            | Op::ReplaceInSteps { .. }
                            | Op::ReplaceInNotes { .. }
                            | Op::ReplaceInPreconditions { .. }
                            | Op::RemoveStepMatching(_)
                            | Op::SplitStep { .. }
                            | Op::SetArea(_)
                            | Op::AttachFile { .. }
                            | Op::RemoveAttachment { .. }
                    )
                    .then(|| c.clone());
                    match other {
                        Op::SetTags(v) => c.tags = join_tags(&split_tags(v)),
                        Op::AddTags(v) => {
                            let mut tags = split_tags(&c.tags);
                            for t in split_tags(v) {
                                if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                                    tags.push(t);
                                }
                            }
                            c.tags = join_tags(&tags);
                        }
                        Op::RemoveTags(v) => {
                            let drop = split_tags(v);
                            let tags: Vec<String> = split_tags(&c.tags)
                                .into_iter()
                                .filter(|t| !drop.iter().any(|d| d.eq_ignore_ascii_case(t)))
                                .collect();
                            c.tags = join_tags(&tags);
                        }
                        Op::SetModule(v) => c.module_value = v.clone(),
                        Op::SetAutomationStatus(v) => c.automation_status = v.clone(),
                        Op::SetPreconditions(v) => c.preconditions = v.clone(),
                        Op::SetArea(v) => c.area = v.clone(),
                        Op::SetReviewerNotes(v) => c.reviewer_notes = v.clone(),
                        Op::SetFindings(v) => c.findings = v.clone(),
                        Op::ReplaceInTitle { find, replace } => {
                            let (hits, variant) = count_hits(&c.title, find.as_str());
                            occurrences += hits;
                            if variant {
                                variants += 1;
                            }
                            c.title = c.title.replace(find.as_str(), replace);
                        }
                        Op::ReplaceInNotes { find, replace } => {
                            let (hits, variant) = count_hits(&c.reviewer_notes, find.as_str());
                            occurrences += hits;
                            if variant {
                                variants += 1;
                            }
                            in_quotes += c
                                .reviewer_notes
                                .lines()
                                .filter(|l| l.trim_start().starts_with('>'))
                                .map(|l| l.matches(find.as_str()).count())
                                .sum::<usize>();
                            c.reviewer_notes = c.reviewer_notes.replace(find.as_str(), replace);
                        }
                        Op::PrefixTitle(v) => c.title = format!("{v}{}", c.title),
                        Op::SuffixTitle(v) => c.title = format!("{}{v}", c.title),
                        Op::ReplaceInSteps { find, replace } => {
                            let mut case_variant = false;
                            for s in c.steps.iter_mut() {
                                let (action_hits, action_variant) =
                                    count_hits(&s.action, find.as_str());
                                let (expected_hits, expected_variant) =
                                    count_hits(&s.expected, find.as_str());
                                occurrences += action_hits + expected_hits;
                                case_variant |= action_variant || expected_variant;
                                s.action = s.action.replace(find.as_str(), replace);
                                s.expected = s.expected.replace(find.as_str(), replace);
                            }
                            if case_variant {
                                variants += 1;
                            }
                        }
                        Op::ReplaceInPreconditions { find, replace } => {
                            let (hits, variant) = count_hits(&c.preconditions, find.as_str());
                            occurrences += hits;
                            if variant {
                                variants += 1;
                            }
                            c.preconditions = c.preconditions.replace(find.as_str(), replace);
                        }
                        Op::PrependStep { action, expected } => {
                            c.steps.insert(
                                0,
                                crate::steps_xml::Step {
                                    action: action.clone(),
                                    expected: expected.clone(),
                                    shared: None,
                                    attachments: vec![],
                                },
                            );
                        }
                        Op::AppendStep { action, expected } => {
                            c.steps.push(crate::steps_xml::Step {
                                action: action.clone(),
                                expected: expected.clone(),
                                shared: None,
                                attachments: vec![],
                            });
                        }
                        Op::RemoveStepMatching(find) => {
                            let needle = find.to_lowercase();
                            let kept: Vec<_> = c
                                .steps
                                .iter()
                                .filter(|s| !s.action.to_lowercase().contains(&needle))
                                .cloned()
                                .collect();
                            let dropped: Vec<crate::steps_xml::Step> = c
                                .steps
                                .iter()
                                .filter(|s| s.action.to_lowercase().contains(&needle))
                                .cloned()
                                .collect();
                            // A case with no steps does not survive the
                            // importer - it is skipped - so emptying one
                            // here deleted it from the draft while the
                            // report said the operation had been applied.
                            // The same rule the writer already keeps: never
                            // let an empty step list stand in for a real one.
                            if kept.is_empty() {
                                report.warnings.push(format!(
                                    "'{}': every step matches '{find}', and a case with no steps \
                                     cannot be imported - its steps were left alone.",
                                    c.title
                                ));
                            } else {
                                c.steps = kept;
                                // The files on a removed step are unlinked
                                // at upload; a new file is just gone.
                                crate::step_attachments::note_removed_steps(&mut c.removed_attachments, &dropped);
                            }
                        }
                        Op::SplitStep { find, into } => {
                            let needle = find.to_lowercase();
                            let mut rebuilt: Vec<crate::steps_xml::Step> = vec![];
                            for s in c.steps.drain(..) {
                                if s.action.to_lowercase().contains(&needle) {
                                    let first = rebuilt.len();
                                    rebuilt.extend(into.iter().cloned());
                                    // The matched step's files stay with the
                                    // first part.
                                    if let Some(f) = rebuilt.get_mut(first) {
                                        f.attachments.extend(s.attachments.iter().cloned());
                                    }
                                } else {
                                    rebuilt.push(s);
                                }
                            }
                            c.steps = rebuilt;
                        }
                        Op::AttachFile { path, step } => {
                            let name = crate::ado::attachments::step_file_name(path);
                            match c.steps.get_mut(step - 1) {
                                None => report.warnings.push(format!(
                                    "'{}': it has no step {step}, so \"{name}\" was not attached.",
                                    c.title
                                )),
                                Some(s) if s.shared.is_some() => report.warnings.push(format!(
                                    "'{}': step {step} is a Shared Steps reference, which cannot carry \
                                     attachments, so \"{name}\" was not attached.",
                                    c.title
                                )),
                                Some(s) => {
                                    if !s.attachments.iter().any(|a| a.path.as_deref() == Some(path.as_str())) {
                                        s.attachments.push(crate::step_attachments::StepAttachment {
                                            path: Some(path.clone()),
                                            name,
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                        }
                        Op::RemoveAttachment { name, step } => {
                            let mut found = false;
                            for (j, s) in c.steps.iter_mut().enumerate() {
                                if step.is_some_and(|n| n != j + 1) {
                                    continue;
                                }
                                let (gone, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut s.attachments)
                                    .into_iter()
                                    .partition(|a| a.name.eq_ignore_ascii_case(name));
                                s.attachments = keep;
                                found |= !gone.is_empty();
                                for a in gone {
                                    if let Some(id) = a.id {
                                        if !c.removed_attachments.contains(&id) {
                                            c.removed_attachments.push(id);
                                        }
                                    }
                                }
                            }
                            if !found {
                                report.warnings.push(format!(
                                    "'{}': no attachment named \"{name}\"{}, so nothing was removed.",
                                    c.title,
                                    step.map(|n| format!(" on step {n}")).unwrap_or_default()
                                ));
                            }
                        }
                        Op::NormaliseCitations => {
                            let (text, outcome) = normalise_citation_notes(&c.reviewer_notes);
                            match &outcome {
                                CitationOutcome::Normalised => normalised += 1,
                                CitationOutcome::Exempted(why) => {
                                    exempted += 1;
                                    report.warnings.push(format!(
                                        "'{}': the blockquote is a {why} - the pointer now carries the \
                                         exemption and the block was kept beneath it; fold it into \
                                         prose if you would rather.",
                                        c.title
                                    ));
                                }
                                CitationOutcome::Unchanged => unchanged += 1,
                                CitationOutcome::ByHand(why) => {
                                    by_hand += 1;
                                    report.warnings.push(format!("'{}': {why}.", c.title));
                                }
                            }
                            c.reviewer_notes = text;
                        }
                        Op::SortBy(_)
                        | Op::GroupBy(_)
                        | Op::Dedupe
                        | Op::RemoveCases
                        | Op::InsertCases { .. } => unreachable!("handled above"),
                    }
                    if let Some(before) = before_snapshot {
                        if before.title != c.title
                            || before.steps != c.steps
                            || before.reviewer_notes != c.reviewer_notes
                            || before.preconditions != c.preconditions
                            || before.area != c.area
                            || before.removed_attachments != c.removed_attachments
                        {
                            modified += 1;
                        }
                    }
                }
                let find_driven = matches!(
                    other,
                    Op::ReplaceInTitle { .. }
                        | Op::ReplaceInSteps { .. }
                        | Op::ReplaceInNotes { .. }
                        | Op::ReplaceInPreconditions { .. }
                        | Op::RemoveStepMatching(_)
                        | Op::SplitStep { .. }
                );
                let occurrence_counted = matches!(
                    other,
                    Op::ReplaceInTitle { .. }
                        | Op::ReplaceInNotes { .. }
                        | Op::ReplaceInSteps { .. }
                        | Op::ReplaceInPreconditions { .. }
                );
                if matches!(other, Op::NormaliseCitations) {
                    report.applied.push(format!(
                        "Normalised citations: {normalised} normalised, {exempted} exempted, \
                         {unchanged} unchanged, {by_hand} left for hand."
                    ));
                } else if matches!(other, Op::SetArea(_) | Op::AttachFile { .. } | Op::RemoveAttachment { .. }) {
                    // Reported like the find-driven ops (`modified`, not
                    // `applied to`), because "touched" here is every case
                    // the filter selected and says nothing about whether
                    // the area actually changed - the same gap round 5 §12
                    // found for find/replace.
                    report
                        .applied
                        .push(format!("{} modified {modified} case(s).", describe(other)));
                } else if find_driven {
                    if occurrence_counted {
                        report.applied.push(format!(
                            "{} modified {modified} case(s), {occurrences} occurrence(s).",
                            describe(other)
                        ));
                    } else {
                        report
                            .applied
                            .push(format!("{} modified {modified} case(s).", describe(other)));
                    }
                    // The find hit nothing anywhere it looked. Same shape as
                    // the empty-filter line below, because it is the same
                    // failure: an operation that quietly did nothing. This
                    // is what makes an order-dependent find - one op
                    // rewriting the text a later op looks for - visible.
                    if touched > 0 && modified == 0 {
                        report
                            .applied
                            .push("  (the find matched no text - check it)".to_string());
                    }
                    if variants > 0 {
                        if let Some(find) = find_of(other) {
                            report.warnings.push(format!(
                                "{variants} case(s) contain '{find}' in different capitalisation \
                                 and were left alone - replace is case-sensitive."
                            ));
                        }
                    }
                    if in_quotes > 0 {
                        report.warnings.push(format!(
                            "{in_quotes} replacement(s) landed inside a verbatim quote - \
                             check_spec_coverage may now report quote_not_in_document for those cases."
                        ));
                    }
                } else {
                    report
                        .applied
                        .push(format!("{} applied to {touched} case(s).", describe(other)));
                }
            }
        }
        if touched == 0 {
            report
                .applied
                .push("  (nothing matched that filter - check it)".to_string());
        }
    }

    report.cases_out = cases.len();
    (cases, report)
}

/// The sortable/groupable value of one field, lowercased for stability.
fn field_key(c: &TestCase, key: &str) -> String {
    match key {
        "module" => c.module_value.to_lowercase(),
        "tags" => c.tags.to_lowercase(),
        "preconditions" => c.preconditions.to_lowercase(),
        _ => c.title.to_lowercase(),
    }
}

/// The `find` text of the four literal-replace ops - used for the
/// capitalisation-variant warning, which names what was looked for.
fn find_of(op: &Op) -> Option<&str> {
    match op {
        Op::ReplaceInTitle { find, .. }
        | Op::ReplaceInNotes { find, .. }
        | Op::ReplaceInSteps { find, .. }
        | Op::ReplaceInPreconditions { find, .. } => Some(find.as_str()),
        _ => None,
    }
}

fn describe(op: &Op) -> String {
    match op {
        Op::SetTags(v) => format!("Set tags to '{v}'"),
        Op::AddTags(v) => format!("Added tags '{v}'"),
        Op::RemoveTags(v) => format!("Removed tags '{v}'"),
        Op::SetModule(v) => format!("Set module to '{v}'"),
        Op::SetAutomationStatus(v) => format!("Set automation status to '{v}'"),
        Op::SetPreconditions(v) => format!("Set preconditions to '{v}'"),
        Op::SetArea(v) if v.is_empty() => "Cleared area".to_string(),
        Op::SetArea(v) => format!("Set area to '{v}'"),
        Op::SetReviewerNotes(v) => format!("Set reviewer notes to '{v}'"),
        Op::SetFindings(v) => format!("Set {} finding(s)", v.len()),
        Op::ReplaceInTitle { find, replace } => format!("Replaced '{find}' with '{replace}' in titles"),
        Op::ReplaceInNotes { find, replace } => {
            format!("Replaced '{find}' with '{replace}' in reviewer notes")
        }
        Op::PrefixTitle(v) => format!("Prefixed titles with '{v}'"),
        Op::SuffixTitle(v) => format!("Suffixed titles with '{v}'"),
        Op::ReplaceInSteps { find, replace } => format!("Replaced '{find}' with '{replace}' in steps"),
        Op::ReplaceInPreconditions { find, replace } => {
            format!("Replaced '{find}' with '{replace}' in preconditions")
        }
        Op::SortBy(k) => format!("Sorted by {k}"),
        Op::GroupBy(k) => format!("Grouped by {k}"),
        Op::Dedupe => "Deduped".to_string(),
        Op::PrependStep { action, .. } => format!("Prepended step '{action}'"),
        Op::AppendStep { action, .. } => format!("Appended step '{action}'"),
        Op::RemoveStepMatching(f) => format!("Removed steps matching '{f}'"),
        Op::SplitStep { find, into } => {
            format!("Split steps matching '{find}' into {} step(s)", into.len())
        }
        Op::RemoveCases => "Removed cases".to_string(),
        Op::InsertCases { cases, .. } => format!("Inserted {} case(s)", cases.len()),
        Op::NormaliseCitations => "Normalised citations".to_string(),
        Op::AttachFile { path, step } => {
            format!("Attached '{}' to step {step}", crate::ado::attachments::step_file_name(path))
        }
        Op::RemoveAttachment { name, .. } => format!("Removed attachment '{name}'"),
    }
}

/// The keys each op actually reads - the mapping §11 found missing from
/// the schema, now enforced: a key an op does not read lands in the
/// report's `ignored` list instead of vanishing.
fn known_keys(op_name: &str) -> &'static [&'static str] {
    match op_name {
        "set_tags" | "add_tags" | "remove_tags" | "set_module" | "set_automation_status"
        | "set_preconditions" | "set_area" | "set_reviewer_notes" | "set_findings" | "prefix_title" | "suffix_title"
        | "sort_by" | "group_by" => &["op", "where", "value"],
        "replace_in_title" | "replace_in_steps" | "replace_in_notes" | "replace_in_preconditions" => {
            &["op", "where", "find", "replace"]
        }
        "prepend_step" | "append_step" => &["op", "where", "action", "expected"],
        "remove_step_matching" => &["op", "where", "value", "find", "action"],
        "split_step" => &["op", "where", "value", "find", "into"],
        "remove_cases" | "dedupe" | "normalise_citations" => &["op", "where"],
        "insert_cases" => &["op", "where", "cases", "at_index", "before", "after"],
        "attach_file" => &["op", "where", "path", "step"],
        "remove_attachment" => &["op", "where", "name", "step"],
        _ => &["op", "where"],
    }
}

/// The case-object keys `insert_cases` reads (importer aliases included).
/// Everything else on an inserted case is DISCARDED by the rebuild, and
/// §15's evidence showed `author`, `priority` and `step_number` vanishing
/// with `warnings: []` - so the discard is now echoed. `priority` has since
/// become a real field: it is read (and refused when outside 1-4), so it
/// survives an insert like every other case field.
fn insert_case_unknown_keys(rv: &serde_json::Value) -> Vec<String> {
    const KNOWN: &[&str] = &[
        "title", "name", "test_case_name", "steps", "tags", "automation_status", "module",
        "module_value", "preconditions", "id", "test_case_id", "work_item_id", "update_id",
        "spec_order", "tester_order", "priority", "remove_attachments",
    ];
    let mut out = vec![];
    if let Some(obj) = rv.as_object() {
        for k in obj.keys() {
            let known = KNOWN.contains(&k.as_str())
                || crate::import_parser::COMMENT_KEYS.contains(&k.as_str())
                || crate::import_parser::REVIEWER_NOTES_KEYS.contains(&k.as_str())
                || crate::import_parser::AREA_KEYS.contains(&k.as_str());
            if !known {
                out.push(k.clone());
            }
        }
    }
    if let Some(steps) = rv["steps"].as_array() {
        for sv in steps {
            if let Some(obj) = sv.as_object() {
                for k in obj.keys() {
                    let known_step_key = crate::import_parser::STEP_ACTION_KEYS.contains(&k.as_str())
                        || crate::import_parser::STEP_EXPECTED_KEYS.contains(&k.as_str())
                        || k == "shared"
                        || k == "attachments";
                    if !known_step_key && !out.contains(&format!("steps.{k}")) {
                        out.push(format!("steps.{k}"));
                    }
                }
            }
        }
    }
    out
}
