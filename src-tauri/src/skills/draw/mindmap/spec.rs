//! What mindkit v2 reads from the test case file besides the cases
//! themselves: the tag names, the Module / Feature names, and the
//! one title a test case goes by once those names are put before it.

use serde_json::{Map, Value};

use crate::skills::draw::pyfmt::{py_str, truthy};

/// The tags a test case may carry itself, in the order they are drawn and
/// listed. `By tag` lists everywhere hold one entry for each.
pub const TAGS: [&str; 4] = ["functional", "smoke", "regression", "To Be Automated"];
/// The tag of each UAC of a test case is this prefix and the UAC.
pub const RTM: &str = "RTM/";
/// A test case that cannot be automated ends its note with this and the reason.
pub const NOT_AUTOMATED: &str = "Not automated.";
/// The longest title Azure DevOps takes.
pub const TITLE_MAX: usize = 255;

/// `full_title`: `Feature | functional layer | Verify ...`. The layer is the
/// label of the top topic a case sits under. A part that is missing or falsy
/// is left out, so a case with no layer gives `Feature | Verify ...`. Every
/// part is stripped of surrounding space, as mindkit and workspace both do.
pub fn full_title(spec: &Value, layer: Option<&str>, case: &Map<String, Value>) -> String {
    let layer = layer.map(|l| Value::String(l.to_string()));
    [spec.get("feature"), layer.as_ref(), case.get("title")]
        .into_iter()
        .filter(|v| truthy(*v))
        .map(|v| py_str(v.unwrap_or(&Value::Null)).trim_matches(is_py_space).to_string())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The title a test case gets in Azure DevOps (`workspace.py`'s `_title`):
/// the same as `full_title`.
pub fn upload_title(spec: &Value, layer: Option<&str>, case: &Map<String, Value>) -> String {
    full_title(spec, layer, case)
}

/// `own_tags`: the case's own tags that are known, in the order of `TAGS`.
pub fn own_tags(case: &Map<String, Value>) -> Vec<&'static str> {
    let own: &[Value] = match case.get("tags") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    TAGS.iter().copied().filter(|t| own.iter().any(|o| o.as_str() == Some(t))).collect()
}

/// `common_tags`: the Module and the Feature slug, each only
/// when it is given. Every test case has them; they are not drawn.
pub fn common_tags(spec: &Value) -> Vec<String> {
    ["module", "feature_slug"]
        .into_iter()
        .filter_map(|k| spec.get(k).filter(|v| truthy(Some(v))))
        .map(py_str)
        .collect()
}

/// Python `str.strip()` / `rstrip()` whitespace.
pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}
