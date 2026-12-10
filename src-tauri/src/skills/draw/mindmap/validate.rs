//! "Read and check the test cases" from `mindkit.py`: the same checks, in the
//! same order, with the same message text. Messages format values the way
//! Python does (`{x}` is `str`, `{x!r}` is `repr`).
//!
//! The file comes from an assistant, so a shape Python would crash on (a
//! number where a list belongs, a node that is not an object) is an error
//! message here, never a panic, and nothing is indexed unchecked. Topics may
//! nest 32 levels at most, so the recursion has a fixed depth.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::skills::draw::mindmap::other_case::{has_should, names_a_case};
use crate::skills::draw::mindmap::spec::{common_tags, full_title, is_py_space, NOT_AUTOMATED, TAGS, TITLE_MAX};
use crate::skills::draw::palette::TYPES;
use crate::skills::draw::pyfmt::{clen, py_repr, py_str, truthy};

/// Deepest nesting of topics (a top-level topic is level 1).
const MAX_DEPTH: usize = 32;
/// Most UAC entries all the cases of one map may hold between them.
const MAX_UAC_REFS: usize = 100_000;
/// Most bytes of UAC text all the cases of one map may hold between them.
const MAX_UAC_BYTES: usize = 2_000_000;
const PRIORITIES: [i64; 3] = [1, 2, 3];

/// A test case file that passed `check`.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The parsed file, untouched.
    pub spec: Value,
    /// Case id -> inherited + own UACs, in file order.
    pub case_uacs: Vec<(String, Vec<String>)>,
    /// Positive, negative, edge.
    pub counts: [usize; 3],
    /// Case ids of priority 1, 2, 3, in file order.
    pub by_priority: [Vec<String>; 3],
    /// Case ids tagged `functional`, `smoke`, `regression`, `To Be Automated`,
    /// in file order.
    pub by_tag: [Vec<String>; 4],
    /// Each UAC with the ids of the cases it reaches (the listed UACs first,
    /// then the ones only the map names), in file order.
    pub by_uac: Vec<(String, Vec<String>)>,
    /// (case id, title, reason) of each case that is not to be automated;
    /// filled only when the pages are asked for.
    pub left_out: Vec<(String, String, String)>,
    /// The tags of every case: the Module, the Feature slug, the Area slug.
    pub common_tags: Vec<String>,
    /// (technique, scenario index, scenario name, case id), in file order.
    pub derived: Vec<(String, usize, String, String)>,
    /// Per scenario index: (technique, how, why), in the order the technique
    /// first appears in the node's `design` (a repeat replaces its entry).
    /// The index counts every middle node in file order, parents before
    /// their children, starting at 0.
    pub design: Vec<Vec<(String, String, String)>>,
    pub max_depth: usize,
    pub warnings: Vec<String>,
}

struct Ctx {
    pages: bool,
    errors: Vec<String>,
    warnings: Vec<String>,
    seen_ids: HashSet<String>,
    ids: Vec<String>,
    covered: HashSet<String>,
    counts: [usize; 3],
    by_priority: [Vec<String>; 3],
    by_tag: [Vec<String>; 4],
    by_uac: Vec<(String, Vec<String>)>,
    uac_at: HashMap<String, usize>,
    left_out: Vec<(String, String, String)>,
    technique_names: HashSet<String>,
    derived: Vec<(String, usize, String, String)>,
    case_uacs: Vec<(String, Vec<String>)>,
    design: Vec<Vec<(String, String, String)>>,
    max_depth: usize,
    too_deep: bool,
    /// The UACs of the topics on the way down to the node being checked.
    stack: Vec<String>,
    /// UAC entries given to cases so far, and whether the cap was hit.
    uac_total: usize,
    uac_bytes: usize,
    uac_over: bool,
}

/// A list field: a missing or null one is empty; any other non-list is an
/// error (Python would iterate the characters of a string or crash).
fn list<'a>(ctx: &mut Ctx, v: Option<&'a Value>, here: &str, what: &str) -> &'a [Value] {
    match v {
        None | Some(Value::Null) => &[],
        Some(Value::Array(a)) => a,
        Some(_) => {
            ctx.errors.push(format!("{here}: {what} must be a list"));
            &[]
        }
    }
}

/// Dedupe by JSON text, keeping the first of each, like `dict.fromkeys`.
fn dedupe(items: &[Value]) -> Vec<&Value> {
    let mut seen = HashSet::new();
    items.iter().filter(|v| seen.insert(v.to_string())).collect()
}

fn key(v: Option<&Value>) -> String {
    v.unwrap_or(&Value::Null).to_string()
}

fn texts(items: &[Value]) -> Vec<String> {
    items.iter().map(py_str).collect()
}

fn check_node(ctx: &mut Ctx, spec: &Value, node: &Value, depth: usize, path: &str) {
    if depth > MAX_DEPTH {
        if !ctx.too_deep {
            ctx.too_deep = true;
            ctx.errors.push(format!("topics nest deeper than {MAX_DEPTH} levels"));
        }
        return;
    }
    let Some(obj) = node.as_object() else {
        ctx.errors.push(format!("a middle node under {path} is not an object"));
        return;
    };
    let name = match obj.get("label") {
        Some(v) if truthy(Some(v)) => py_str(v),
        _ => {
            ctx.errors.push(format!("a middle node under {path} has no label"));
            "?".to_string()
        }
    };
    let here = format!("{path} > {name}");
    ctx.max_depth = ctx.max_depth.max(depth);
    let idx = ctx.design.len();
    ctx.design.push(Vec::new());
    let mark = ctx.stack.len();
    let own_uacs = texts(list(ctx, obj.get("uac"), &here, "uac"));
    ctx.stack.extend(own_uacs);
    let kids = list(ctx, obj.get("children"), &here, "children");
    let case_values = list(ctx, obj.get("cases"), &here, "cases");
    if !kids.is_empty() && !case_values.is_empty() {
        ctx.errors.push(format!("{here}: give children or cases, not both"));
    }
    if kids.is_empty() && case_values.is_empty() {
        ctx.errors.push(format!("{here}: no test cases"));
    }
    for k in kids {
        check_node(ctx, spec, k, depth + 1, &here);
    }
    // design: {technique: entry}, first position, last entry
    let mut order: Vec<(Value, &serde_json::Map<String, Value>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for d in list(ctx, obj.get("design"), &here, "design") {
        match d.as_object() {
            Some(m) => {
                let k = m.get("technique").cloned().unwrap_or(Value::Null);
                match at.get(&k.to_string()) {
                    Some(&p) => {
                        if let Some(slot) = order.get_mut(p) {
                            slot.1 = m;
                        }
                    }
                    None => {
                        at.insert(k.to_string(), order.len());
                        order.push((k, m));
                    }
                }
            }
            None => ctx.errors.push(format!("{here}: a design entry is not an object")),
        }
    }
    // only objects are test cases; anything else is one error
    let mut cases: Vec<&serde_json::Map<String, Value>> = Vec::new();
    for c in case_values {
        match c.as_object() {
            Some(m) => cases.push(m),
            None => ctx.errors.push(format!("{here}: a test case is not an object")),
        }
    }
    let mut used: Vec<&Value> = Vec::new();
    let mut used_keys: HashSet<String> = HashSet::new();
    for c in &cases {
        let t = c.get("technique").unwrap_or(&Value::Null);
        if used_keys.insert(t.to_string()) {
            used.push(t);
        }
    }
    if !cases.is_empty() && ctx.pages {
        for tech in &used {
            let d = at.get(&tech.to_string()).and_then(|p| order.get(*p)).map(|e| e.1);
            let ok = d.is_some_and(|d| truthy(d.get("how")) && truthy(d.get("why")));
            if !ok {
                ctx.errors
                    .push(format!("{here}: design needs how and why for the technique {}", py_repr(tech)));
            }
        }
        for (tech, _) in &order {
            if !used_keys.contains(&tech.to_string()) {
                ctx.warnings.push(format!(
                    "{here}: design names {} and no test case here uses it",
                    py_repr(tech)
                ));
            }
        }
    }
    if let Some(slot) = ctx.design.get_mut(idx) {
        *slot = order
            .iter()
            .map(|(t, d)| (py_str(t), py_str(d.get("how").unwrap_or(&Value::Null)), py_str(d.get("why").unwrap_or(&Value::Null))))
            .collect();
    }
    for c in cases {
        check_case(ctx, spec, c, idx, &name, &here);
    }
    ctx.stack.truncate(mark);
}

fn check_case(
    ctx: &mut Ctx,
    spec: &Value,
    c: &serde_json::Map<String, Value>,
    idx: usize,
    name: &str,
    here: &str,
) {
    let cid_v = c.get("id");
    let cid = py_str(cid_v.unwrap_or(&Value::Null));
    if !truthy(cid_v) {
        ctx.errors.push(format!("{here}: a test case has no id"));
    } else if ctx.seen_ids.contains(&cid) {
        ctx.errors.push(format!("test case id used twice: {cid}"));
    }
    if ctx.seen_ids.insert(cid.clone()) {
        ctx.ids.push(cid.clone());
    }
    match c.get("type").and_then(Value::as_str).and_then(|t| TYPES.iter().position(|(n, _)| *n == t)) {
        Some(p) => {
            if let Some(n) = ctx.counts.get_mut(p) {
                *n += 1;
            }
        }
        None => ctx.errors.push(format!("{cid}: type must be positive, negative or edge")),
    }
    if !truthy(c.get("title")) {
        ctx.errors.push(format!("{cid}: no title"));
    } else {
        let title = c.get("title").map(py_str).unwrap_or_default();
        if !title.starts_with("Verify ") {
            ctx.warnings.push(format!("{cid}: the title does not start with 'Verify'"));
        }
        if clen(&full_title(spec, c)) > TITLE_MAX {
            ctx.warnings.push(format!(
                "{cid}: the whole title, with the Feature and the Area, is longer than {TITLE_MAX} characters"
            ));
        }
    }
    let prio = c
        .get("priority")
        .and_then(|p| if p.is_boolean() { None } else { p.as_i64() })
        .and_then(|p| PRIORITIES.iter().position(|x| *x == p));
    match prio {
        Some(p) => {
            if let Some(l) = ctx.by_priority.get_mut(p) {
                l.push(cid.clone());
            }
        }
        None => ctx.errors.push(format!("{cid}: priority must be 1, 2 or 3")),
    }
    let tags = match c.get("tags") {
        Some(v) if truthy(Some(v)) => list(ctx, Some(v), &cid, "tags"),
        _ => &[],
    };
    for tag in dedupe(tags) {
        match tag.as_str().and_then(|t| TAGS.iter().position(|x| *x == t)) {
            None => ctx.errors.push(format!(
                "{cid}: tag {} is not known. tags holds only {}, spelled exactly so",
                py_repr(tag),
                TAGS.iter().map(|t| format!("'{t}'")).collect::<Vec<_>>().join(", ")
            )),
            Some(p) => {
                if let Some(l) = ctx.by_tag.get_mut(p) {
                    l.push(cid.clone());
                }
            }
        }
    }
    let own: &[Value] = match c.get("tags") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let has = |t: &str| own.iter().any(|o| o.as_str() == Some(t));
    // A smoke test case walks the main path, so it is positive, functional and in the regression scope.
    if has("smoke") {
        if c.get("type").and_then(Value::as_str) != Some("positive") {
            ctx.errors.push(format!("{cid}: the tag 'smoke' goes only on a positive test case"));
        }
        for tag in ["functional", "regression"] {
            if !has(tag) {
                ctx.errors
                    .push(format!("{cid}: a test case with the tag 'smoke' has the tag '{tag}' too"));
            }
        }
    }
    // Every test case has the tag "To Be Automated", or a note that says why it cannot be automated.
    // The map alone is drawn before the test cases have their tags, so this is checked with the pages.
    if ctx.pages {
        let tagged = has("To Be Automated");
        let note = match c.get("note") {
            Some(v) if truthy(Some(v)) => py_str(v),
            _ => String::new(),
        };
        let reason = note.find(NOT_AUTOMATED).and_then(|i| note.get(i + NOT_AUTOMATED.len()..));
        match (tagged, reason) {
            (true, Some(_)) => ctx.errors.push(format!(
                "{cid}: it has the tag 'To Be Automated' and a note that says 'Not automated.'. Keep one"
            )),
            (false, None) => ctx.errors.push(format!(
                "{cid}: give it the tag 'To Be Automated', or end its note with 'Not automated.' and the reason"
            )),
            (_, Some(r)) if r.trim_matches(is_py_space).is_empty() => {
                ctx.errors.push(format!("{cid}: the note gives no reason after 'Not automated.'"))
            }
            (_, Some(r)) => {
                let title = c.get("title").map(py_str).unwrap_or_default();
                ctx.left_out.push((cid.clone(), title, r.trim_matches(is_py_space).to_string()));
            }
            (true, None) => {}
        }
    }
    let own_uacs = texts(list(ctx, c.get("uac"), &cid, "uac"));
    let n_uacs = ctx.stack.len() + own_uacs.len();
    if n_uacs == 0 {
        ctx.errors.push(format!("{cid}: no UAC on any branch that leads to it"));
    }
    // Every case holds its inherited UACs again, so the total is capped.
    let mut all_uacs = Vec::new();
    let n_bytes = ctx
        .stack
        .iter()
        .chain(own_uacs.iter())
        .fold(0usize, |a, u| a.saturating_add(u.len()));
    if ctx.uac_over
        || ctx.uac_total.saturating_add(n_uacs) > MAX_UAC_REFS
        || ctx.uac_bytes.saturating_add(n_bytes) > MAX_UAC_BYTES
    {
        if !ctx.uac_over {
            ctx.uac_over = true;
            ctx.errors.push(format!(
                "the map gives more than {MAX_UAC_REFS} UAC references or 2 MB of UAC text in all; split it into smaller maps"
            ));
        }
    } else {
        ctx.uac_total += n_uacs;
        ctx.uac_bytes += n_bytes;
        // dict.fromkeys: a UAC the branches and the case both name counts once
        let mut seen = HashSet::new();
        for u in ctx.stack.iter().chain(own_uacs.iter()) {
            if seen.insert(u.clone()) {
                all_uacs.push(u.clone());
            }
        }
        ctx.covered.extend(all_uacs.iter().cloned());
        for u in &all_uacs {
            let at = match ctx.uac_at.get(u) {
                Some(&at) => at,
                None => {
                    ctx.uac_at.insert(u.clone(), ctx.by_uac.len());
                    ctx.by_uac.push((u.clone(), Vec::new()));
                    ctx.by_uac.len() - 1
                }
            };
            if let Some(slot) = ctx.by_uac.get_mut(at) {
                slot.1.push(cid.clone());
            }
        }
    }
    let tech = c.get("technique");
    if !truthy(tech) {
        ctx.errors.push(format!("{cid}: no technique"));
    } else if !ctx.technique_names.contains(&key(tech)) {
        ctx.errors.push(format!(
            "{cid}: technique {} is not in the techniques list",
            py_repr(tech.unwrap_or(&Value::Null))
        ));
    }
    if truthy(c.get("preconditions")) {
        list(ctx, c.get("preconditions"), &cid, "preconditions");
    }
    ctx.derived
        .push((py_str(tech.unwrap_or(&Value::Null)), idx, name.to_string(), cid.clone()));
    ctx.case_uacs.push((cid.clone(), all_uacs));
    if ctx.pages {
        if !truthy(c.get("scenario")) {
            ctx.errors.push(format!("{cid}: no test scenario"));
        }
        if !truthy(c.get("steps")) {
            ctx.errors.push(format!("{cid}: no steps"));
        }
        let steps = list(ctx, c.get("steps"), &cid, "steps");
        for (i, st) in steps.iter().enumerate() {
            let ok = st
                .as_object()
                .is_some_and(|s| truthy(s.get("do")) && truthy(s.get("expect")));
            if !ok {
                ctx.errors
                    .push(format!("{cid}: step {} needs an action and an expected result", i + 1));
            }
        }
        let plain: Vec<String> = steps
            .iter()
            .enumerate()
            .filter(|(_, st)| {
                st.as_object()
                    .and_then(|s| s.get("expect"))
                    .is_some_and(|e| truthy(Some(e)) && !has_should(&py_str(e)))
            })
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        if !plain.is_empty() {
            ctx.warnings.push(format!(
                "{cid}: no 'should' in the expected result of step{} {}",
                if plain.len() > 1 { "s" } else { "" },
                plain.join(", ")
            ));
        }
    }
}

/// mindkit's `SLUG.match`: lower case words joined with hyphens. Python's `$`
/// also accepts one trailing newline.
fn slug_ok(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    !s.is_empty()
        && s.split('-')
            .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn all_cases<'a>(node: &'a Value, out: &mut Vec<&'a Value>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    if let Some(Value::Array(kids)) = node.get("children") {
        for k in kids {
            all_cases(k, out, depth + 1);
        }
    }
    if let Some(Value::Array(cases)) = node.get("cases") {
        out.extend(cases.iter());
    }
}

/// Check a test case file the way `mindkit.py` does. `pages` stands for both
/// the design page and the test cases page being asked for (the script's
/// four-argument form), which adds their checks.
pub fn check(spec: &Value, pages: bool) -> Result<Checked, Vec<String>> {
    let Some(root_obj) = spec.as_object() else {
        return Err(vec!["the test case file must hold one JSON object".to_string()]);
    };
    let mut ctx = Ctx {
        pages,
        errors: Vec::new(),
        warnings: Vec::new(),
        seen_ids: HashSet::new(),
        ids: Vec::new(),
        covered: HashSet::new(),
        counts: [0; 3],
        by_priority: Default::default(),
        by_tag: Default::default(),
        by_uac: Vec::new(),
        uac_at: HashMap::new(),
        left_out: Vec::new(),
        technique_names: HashSet::new(),
        derived: Vec::new(),
        case_uacs: Vec::new(),
        design: Vec::new(),
        max_depth: 0,
        too_deep: false,
        stack: Vec::new(),
        uac_total: 0,
        uac_bytes: 0,
        uac_over: false,
    };
    // techniques: only the names matter to the checks that run per case
    let mut shape = Vec::new();
    let techniques: Vec<&Value> = match root_obj.get("techniques") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(_) => {
            shape.push("techniques must be a list".to_string());
            Vec::new()
        }
    };
    let mut technique_count = 0;
    let mut reported: HashSet<String> = HashSet::new();
    for t in &techniques {
        match t.as_object() {
            Some(o) => {
                technique_count += 1;
                let name = o.get("name").unwrap_or(&Value::Null);
                if !ctx.technique_names.insert(key(Some(name))) && reported.insert(key(Some(name))) {
                    shape.push(format!("technique {} is listed twice", py_repr(name)));
                }
            }
            None => shape.push("a technique is not an object".to_string()),
        }
    }
    let root_name = py_str(root_obj.get("root").unwrap_or(&Value::String("root".into())));
    let topics: &[Value] = match root_obj.get("topics") {
        None | Some(Value::Null) => &[],
        Some(Value::Array(a)) => a,
        Some(_) => {
            shape.push("topics must be a list".to_string());
            &[]
        }
    };
    let uacs_list: Option<Vec<String>> = match root_obj.get("uacs") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) => Some(texts(a)),
        Some(_) => {
            shape.push("uacs must be a list".to_string());
            None
        }
    };
    let common: Vec<String> = match root_obj.get("common_preconditions") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => texts(a),
        Some(_) => {
            shape.push("common_preconditions must be a list".to_string());
            Vec::new()
        }
    };
    // by_uac starts with the listed UACs, so the table follows the list
    for u in uacs_list.iter().flatten() {
        if !ctx.uac_at.contains_key(u) {
            ctx.uac_at.insert(u.clone(), ctx.by_uac.len());
            ctx.by_uac.push((u.clone(), Vec::new()));
        }
    }
    for t in topics {
        check_node(&mut ctx, spec, t, 1, &root_name);
    }
    ctx.errors.append(&mut shape);
    if !truthy(root_obj.get("topics")) {
        ctx.errors.push("no topics".to_string());
    }
    if technique_count == 0 {
        ctx.errors.push("no techniques list".to_string());
    }
    if pages {
        for t in &techniques {
            if let Some(o) = t.as_object() {
                if !truthy(o.get("gives")) {
                    ctx.errors.push(format!(
                        "technique {} has no explanation in gives",
                        py_repr(o.get("name").unwrap_or(&Value::Null))
                    ));
                }
            }
        }
        for key in ["module", "feature"] {
            let given = match root_obj.get(key) {
                Some(v) if truthy(Some(v)) => py_str(v),
                _ => String::new(),
            };
            if given.trim_matches(is_py_space).is_empty() {
                let mut name = key.to_string();
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                ctx.errors.push(format!("{key} is missing: the {name} these test cases belong to"));
            }
        }
        let slug = match root_obj.get("feature_slug") {
            Some(v) if truthy(Some(v)) => py_str(v),
            _ => String::new(),
        };
        if !slug_ok(&slug) {
            ctx.errors.push(
                "feature_slug is missing, or is not lower case words joined with hyphens, such as document-upload"
                    .to_string(),
            );
        }
        let area = truthy(root_obj.get("area"));
        let area_slug = truthy(root_obj.get("area_slug"));
        if area != area_slug {
            ctx.errors.push("area and area_slug go together: give both, or neither".to_string());
        } else if area_slug && !slug_ok(&root_obj.get("area_slug").map(py_str).unwrap_or_default()) {
            ctx.errors.push(
                "area_slug is not lower case words joined with hyphens, such as my-documents".to_string(),
            );
        }
    }
    if !ctx.errors.is_empty() {
        return Err(ctx.errors);
    }
    if pages && ctx.by_tag.get(1).is_some_and(Vec::is_empty) {
        ctx.warnings
            .push("no test case has the tag 'smoke': the main path of each journey needs one".to_string());
    }
    if let Some(listed) = &uacs_list {
        let listed_set: HashSet<&String> = listed.iter().collect();
        for u in listed {
            if !ctx.covered.contains(u) {
                ctx.warnings.push(format!("{u} has no test case"));
            }
        }
        let mut extra: Vec<&String> = ctx.covered.iter().filter(|u| !listed_set.contains(u)).collect();
        extra.sort();
        for u in extra {
            ctx.warnings.push(format!("{u} is on the map and is not in the uacs list"));
        }
    }
    // preconditions: few, and none that names another test case
    for p in &common {
        if let Some(m) = names_a_case(p, &ctx.ids) {
            ctx.warnings
                .push(format!("a common precondition names a test case ({m}): say what must be true instead"));
        }
    }
    let mut cases = Vec::new();
    for t in topics {
        all_cases(t, &mut cases, 1);
    }
    for c in cases {
        let id = py_str(c.get("id").unwrap_or(&Value::Null));
        let own: &[Value] = match c.get("preconditions") {
            Some(Value::Array(a)) => a,
            _ => &[],
        };
        if own.len() > 7 {
            ctx.warnings.push(format!(
                "{id}: {} preconditions of its own. Check each is needed, or split the case",
                own.len()
            ));
        }
        for p in own {
            if let Some(m) = names_a_case(&py_str(p), &ctx.ids) {
                ctx.warnings.push(format!(
                    "{id}: a precondition names a test case ({m}): say what must be true instead"
                ));
            }
        }
    }
    Ok(Checked {
        spec: spec.clone(),
        case_uacs: ctx.case_uacs,
        counts: ctx.counts,
        by_priority: ctx.by_priority,
        by_tag: ctx.by_tag,
        by_uac: ctx.by_uac,
        left_out: ctx.left_out,
        common_tags: common_tags(spec),
        derived: ctx.derived,
        design: ctx.design,
        max_depth: ctx.max_depth,
        warnings: ctx.warnings,
    })
}
