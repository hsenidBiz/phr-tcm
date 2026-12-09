//! Number and text formatting the way Python prints it, so the drawers'
//! SVG matches the scripts' output byte for byte.

use serde_json::Value;

/// Python `f"{x:.1f}"`. Rust's `{:.1}` rounds the exact binary value, half
/// to even on a true tie, as Python does.
pub fn f1(x: f64) -> String {
    format!("{x:.1}")
}

/// Python `str(float)` for the values the drawers print: `140.0`, `0.8`,
/// `12.5`. Rust's Display never switches to exponent form, which Python does
/// at 1e16 and above or below 1e-4; harmless for SVG coordinates.
pub fn py_float(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

/// Python `round(x)`: half to even, an int.
pub fn py_round(x: f64) -> i64 {
    if (x - x.trunc()).abs() == 0.5 {
        (2.0 * (x / 2.0).round()) as i64
    } else {
        x.round() as i64
    }
}

/// Python `html.escape(s, quote=False)`: `& < >` only. Not a second
/// escaper: it is the shared one.
pub fn esc(s: &str) -> String {
    crate::html_escape::esc_text(s)
}

/// Python `len(s)`: code points.
pub fn clen(s: &str) -> usize {
    s.chars().count()
}

/// Width of a chip with this label: `len(label) * 5.7 + 14`.
pub fn chip_w(label: &str) -> f64 {
    clen(label) as f64 * 5.7 + 14.0
}

/// `uac_text` of flowkit.py and mindkit.py: `UAC 1.2`, `UAC 1.10` ->
/// `UAC 1.2 · 1.10`; labels with no shared first word join as written.
pub fn uac_text(labels: &[String]) -> String {
    let words: Vec<Vec<&str>> = labels.iter().map(|u| u.splitn(2, ' ').collect()).collect();
    if words.len() > 1 && words.iter().all(|w| w.len() == 2 && w[0] == words[0][0]) {
        let rest: Vec<&str> = words.iter().map(|w| w[1]).collect();
        return format!("{} {}", words[0][0], rest.join(" · "));
    }
    labels.join(" · ")
}

/// `text()` of both scripts: appends one `<text>` element to `layer`.
#[allow(clippy::too_many_arguments)]
pub fn text(
    layer: &mut Vec<String>,
    x: f64,
    y: f64,
    s: &str,
    size: &str,
    anchor: &str,
    weight: &str,
    fill: &str,
    family: &str,
    halo: bool,
) {
    let extra = if halo {
        " stroke=\"#FFFFFF\" stroke-width=\"4\" paint-order=\"stroke\" stroke-linejoin=\"round\""
    } else {
        ""
    };
    layer.push(format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"{family}\" font-size=\"{size}\" font-weight=\"{weight}\" \
         text-anchor=\"{anchor}\" fill=\"{fill}\"{extra}>{}</text>",
        f1(x),
        f1(y),
        esc(s)
    ));
}

/// Python `str()` of a JSON value.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Python `repr()` of a string, with its quoting rules.
pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python `repr()` of a JSON value (strings get Python's quoting rules).
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => py_repr_str(s),
        other => py_str(other),
    }
}

/// Python truthiness of a JSON value (a missing key is falsy).
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Value::Bool(true)) => true,
    }
}
