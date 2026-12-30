//! The run options (`cli/state/`): `qa-options.json`, read and never
//! written.

use super::OPTIONS_FILE;
use serde_json::Value;
use std::path::Path;

/// The run options; `None` emits no flag, so the config's own value holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOptions {
    pub retries: Option<u64>,
    pub max_failures: Option<u64>,
    pub timeout: Option<u64>,
    pub global_timeout: Option<u64>,
    pub trace: Option<String>,
}

/// `qa-options.json` as read: always usable options, and what was wrong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionsRead {
    pub options: RunOptions,
    pub errors: Vec<String>,
    pub exists: bool,
}

/// Playwright's `--trace` modes.
pub const TRACE_MODES: [&str; 7] = [
    "on",
    "off",
    "on-first-retry",
    "on-all-retries",
    "retain-on-failure",
    "retain-on-first-failure",
    "retain-on-failure-and-retries",
];

/// Reads `qa-options.json` from the clone, validating each key the way the
/// repo does. Absent is the defaults; a bad file or key falls back to the
/// default for what could not be read, and says why. Never writes.
pub fn read_options(clone: &Path) -> OptionsRead {
    let path = clone.join(OPTIONS_FILE);
    let mut out = OptionsRead { exists: path.is_file(), ..Default::default() };
    if !out.exists {
        return out;
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            out.errors.push(format!("Could not read {OPTIONS_FILE}: {e}"));
            return out;
        }
    };
    let map = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => m,
        Ok(_) => {
            out.errors.push(format!("{OPTIONS_FILE} must be a JSON object."));
            return out;
        }
        Err(e) => {
            out.errors.push(format!("{OPTIONS_FILE} is not valid JSON: {e}"));
            return out;
        }
    };
    for (key, value) in map {
        let input = match &value {
            Value::Null => continue,
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let input = input.trim();
        let o = &mut out.options;
        let verdict: Result<(), String> = match key.as_str() {
            "trace" => {
                if input.is_empty() {
                    Ok(())
                } else if TRACE_MODES.contains(&input) {
                    o.trace = Some(input.to_string());
                    Ok(())
                } else {
                    Err(format!("\"{input}\" is not one of: {}", TRACE_MODES.join(", ")))
                }
            }
            "retries" => number(input, None, Some(Some(0))).map(|v| o.retries = v),
            // `off` and 0 both mean no limit.
            "maxFailures" => number(input, Some("off"), Some(None)).map(|v| o.max_failures = v),
            // 0 is unlimited, overriding the config's 90 s.
            "timeout" => number(input, None, Some(Some(0))).map(|v| o.timeout = v),
            // 0 restates the default (none): no flag.
            "globalTimeout" => number(input, None, Some(None)).map(|v| o.global_timeout = v),
            _ => {
                out.errors.push(format!("Unknown option \"{key}\" in {OPTIONS_FILE}, ignored."));
                continue;
            }
        };
        if let Err(e) = verdict {
            out.errors.push(format!("\"{key}\": {e}, so its default is used."));
        }
    }
    out
}

/// A whole number option: blank is `None`, `off_word` (if any) is `None`,
/// zero is `zero`.
fn number(input: &str, off_word: Option<&str>, zero: Option<Option<u64>>) -> Result<Option<u64>, String> {
    if input.is_empty() || off_word.is_some_and(|w| input.eq_ignore_ascii_case(w)) {
        return Ok(None);
    }
    if !input.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("\"{input}\" is not a whole number"));
    }
    let v: u64 = input.parse().map_err(|_| format!("\"{input}\" is too large"))?;
    Ok(if v == 0 { zero.unwrap_or(Some(0)) } else { Some(v) })
}
