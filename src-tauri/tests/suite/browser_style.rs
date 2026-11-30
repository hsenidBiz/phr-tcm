//! `expect_style`'s `colour`: a computed colour read as a family by name.

use serde_json::json;
use v2_lib::browser::actions::{Action, STYLE_NEEDS_ONE};
use v2_lib::browser::style::{family, family_name, judge, Want};

fn fam(r: u8, g: u8, b: u8) -> Option<&'static str> {
    family((r, g, b, 1.0))
}

#[test]
fn family_basic() {
    for ((r, g, b), want) in [
        ((0, 128, 0), "green"),
        ((40, 167, 69), "green"),
        ((220, 53, 69), "red"),
        ((255, 165, 0), "orange"),
        ((128, 128, 128), "grey"),
        ((108, 117, 125), "grey"),
        ((0, 0, 0), "black"),
        ((255, 255, 255), "white"),
        ((0, 123, 255), "blue"),
        ((255, 193, 7), "yellow"),
        ((139, 69, 19), "brown"),
        ((128, 0, 128), "purple"),
        ((255, 105, 180), "pink"),
    ] {
        assert_eq!(fam(r, g, b), Some(want), "rgb({r},{g},{b})");
    }
}

/// CSS `pink` and `brown` are named for what they look like: a pale red is
/// pink and a dull dark red is brown, while a strongly saturated dark red
/// stays red.
#[test]
fn family_pale_red_is_pink_and_dull_dark_red_is_brown() {
    for ((r, g, b), want) in [
        ((255, 192, 203), "pink"),  // CSS pink
        ((255, 182, 193), "pink"),  // CSS lightpink
        ((165, 42, 42), "brown"),   // CSS brown
        ((139, 0, 0), "red"),       // CSS darkred
        ((255, 0, 0), "red"),
        ((220, 53, 69), "red"),
        ((139, 69, 19), "brown"),
        ((255, 105, 180), "pink"),  // CSS hotpink
    ] {
        assert_eq!(fam(r, g, b), Some(want), "rgb({r},{g},{b})");
    }
}

/// Error reds (firebrick, Bootstrap's danger text and alert colours, maroon)
/// stay red: only a mid-lightness, dull red is brown, only a fully saturated
/// pale red is pink.
#[test]
fn family_error_reds_stay_red() {
    for (r, g, b) in [
        (178, 34, 34),
        (114, 28, 36),
        (132, 32, 41),
        (248, 215, 218),
        (220, 53, 69),
        (255, 0, 0),
        (139, 0, 0),
        (128, 0, 0),
    ] {
        assert_eq!(fam(r, g, b), Some("red"), "rgb({r},{g},{b})");
    }
}

/// A hue exactly on the 45 degree line between orange and yellow reads as
/// yellow, however the floating-point arithmetic lands on it.
#[test]
fn family_hue_on_the_boundary_stays_yellow() {
    for (r, g, b) in [(255, 193, 7), (200, 150, 0), (240, 180, 0), (220, 165, 0), (255, 195, 11)] {
        assert_eq!(fam(r, g, b), Some("yellow"), "rgb({r},{g},{b})");
    }
}

#[test]
fn family_transparent_is_none() {
    assert_eq!(family((0, 0, 0, 0.0)), None);
    assert_eq!(family((255, 0, 0, 0.05)), None);
    assert_eq!(family((255, 0, 0, 0.5)), Some("red"));
}

fn bad(v: serde_json::Value) -> String {
    serde_json::from_value::<Action>(v).unwrap().validate().unwrap_err()
}

#[test]
fn validate_refuses_unknown_family() {
    let why = bad(json!({ "kind": "expect_style", "selector": "#s", "property": "color", "colour": "teal" }));
    assert!(why.contains("teal") && why.contains("red, orange, yellow, green, blue, purple, pink, brown, grey, black, white"), "{why}");
}

#[test]
fn validate_refuses_colour_on_non_colour_property() {
    let why = bad(json!({ "kind": "expect_style", "selector": "#s", "property": "font-weight", "colour": "red" }));
    assert!(why.contains("font-weight"), "{why}");
    for property in ["color", "background-color", "border-top-color", "fill", "stroke"] {
        let a: Action = serde_json::from_value(json!({ "kind": "expect_style", "selector": "#s", "property": property, "colour": "red" })).unwrap();
        assert_eq!(a.validate(), Ok(()), "{property}");
    }
}

#[test]
fn validate_refuses_colour_with_equals() {
    assert_eq!(bad(json!({ "kind": "expect_style", "selector": "#s", "property": "color", "colour": "red", "equals": "red" })), STYLE_NEEDS_ONE);
    assert!(STYLE_NEEDS_ONE.contains("colour"));
}

#[test]
fn gray_is_grey() {
    assert_eq!(family_name("gray"), Some("grey"));
    assert_eq!(family_name(" Grey "), Some("grey"));
    assert_eq!(family_name("teal"), None);
    assert_eq!(judge("color", "rgb(128, 128, 128)", Want::Colour("gray")), Ok("has color rgb(128, 128, 128) (grey)".to_string()));
    let a: Action = serde_json::from_value(json!({ "kind": "expect_style", "selector": "#s", "property": "color", "colour": "gray" })).unwrap();
    assert_eq!(a.validate(), Ok(()));
}

#[test]
fn judge_colour_failure_text() {
    assert_eq!(judge("color", "rgb(128, 128, 128)", Want::Colour("green")), Err("color is rgb(128, 128, 128) (grey), expected green".to_string()));
    assert_eq!(judge("color", "rgb(0, 128, 0)", Want::Colour("green")), Ok("has color rgb(0, 128, 0) (green)".to_string()));
    assert_eq!(
        judge("background-color", "rgba(0, 0, 0, 0)", Want::Colour("white")),
        Err("background-color is rgba(0, 0, 0, 0) (transparent), expected white".to_string())
    );
}
