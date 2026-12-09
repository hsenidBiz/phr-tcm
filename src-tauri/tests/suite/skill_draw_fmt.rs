//! Python-compatible formatting for the skill drawers. Expected values were
//! confirmed against Python 3.12 (`python -I -c`).

use v2_lib::skills::draw::palette::{FONT, INK};
use v2_lib::skills::draw::pyfmt::{chip_w, clen, esc, f1, py_float, py_round, text, uac_text};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn f1_rounds_the_binary_value_half_to_even() {
    assert_eq!(f1(0.25), "0.2");
    assert_eq!(f1(0.35), "0.3");
    assert_eq!(f1(2.5), "2.5");
    assert_eq!(f1(140.0), "140.0");
    assert_eq!(f1(-0.04), "-0.0");
    assert_eq!(f1(0.05), "0.1", "0.05 is just above the tie in binary");
    assert_eq!(f1(1.25), "1.2");
    assert_eq!(f1(1.35), "1.4");
}

#[test]
fn py_float_always_has_a_decimal_point() {
    assert_eq!(py_float(140.0), "140.0");
    assert_eq!(py_float(0.8), "0.8");
    assert_eq!(py_float(12.5), "12.5");
    assert_eq!(py_float(1.0), "1.0");
    assert_eq!(py_float(-3.0), "-3.0");
}

#[test]
fn py_round_is_half_to_even() {
    assert_eq!(py_round(2.5), 2);
    assert_eq!(py_round(3.5), 4);
    assert_eq!(py_round(-2.5), -2);
    assert_eq!(py_round(2.6), 3);
    assert_eq!(py_round(0.5), 0);
    assert_eq!(py_round(1.5), 2);
    assert_eq!(py_round(-0.4), 0);
}

#[test]
fn esc_escapes_ampersand_and_angle_brackets_only() {
    assert_eq!(esc("a<b>&\"c'"), "a&lt;b&gt;&amp;\"c'");
}

#[test]
fn clen_counts_code_points() {
    assert_eq!(clen("abc"), 3);
    assert_eq!(clen("caf\u{e9} \u{1f600}"), 6);
}

#[test]
fn uac_text_joins_labels_with_a_shared_first_word() {
    assert_eq!(uac_text(&s(&["UAC 1.2", "UAC 1.10"])), "UAC 1.2 \u{b7} 1.10");
    assert_eq!(uac_text(&s(&["UAC 1.2", "Rule 3"])), "UAC 1.2 \u{b7} Rule 3");
    assert_eq!(uac_text(&s(&["UAC 1.2"])), "UAC 1.2");
    assert_eq!(uac_text(&s(&[])), "");
    assert_eq!(uac_text(&s(&["UAC", "UAC"])), "UAC \u{b7} UAC", "no second word: written as is");
}

#[test]
fn chip_w_is_five_point_seven_a_character_plus_fourteen() {
    assert_eq!(chip_w("Q1"), 25.4);
}

#[test]
fn text_with_halo_matches_the_script() {
    let mut layer = Vec::new();
    text(&mut layer, 10.0, 20.0, "a&b", "13", "middle", "400", INK, FONT, true);
    assert_eq!(
        layer,
        vec![
            "<text x=\"10.0\" y=\"20.0\" font-family=\"Segoe UI, Arial, sans-serif\" font-size=\"13\" font-weight=\"400\" text-anchor=\"middle\" fill=\"#1F2933\" stroke=\"#FFFFFF\" stroke-width=\"4\" paint-order=\"stroke\" stroke-linejoin=\"round\">a&amp;b</text>"
        ]
    );
}

#[test]
fn text_without_halo_has_no_stroke() {
    let mut layer = Vec::new();
    text(&mut layer, 1.25, 2.0, "x", "10", "start", "700", "#FFFFFF", "m", false);
    assert_eq!(
        layer[0],
        "<text x=\"1.2\" y=\"2.0\" font-family=\"m\" font-size=\"10\" font-weight=\"700\" text-anchor=\"start\" fill=\"#FFFFFF\">x</text>"
    );
}
