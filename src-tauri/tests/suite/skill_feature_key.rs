//! `FeatureKey`: the attachment key is the page id, else a key made from the feature's path.

use serde_json::{json, Value};
use v2_lib::skills::workspace::links::attachment_name;
use v2_lib::skills::workspace::feature_key::feature_key;
use v2_lib::skills::workspace::{FeatureKey, WikiBlock};

fn block(feature_id: Value) -> Value {
    json!({"organization":"o","project":"p","wiki":"w","feature_path":"/f","feature_id":feature_id})
}

#[test]
fn a_page_id_is_the_key() {
    assert_eq!(feature_key("/X", Some(77)), FeatureKey::from(77));
}

#[test]
fn a_page_with_no_id_gets_a_key_from_its_lowercased_path() {
    assert_eq!(feature_key("/HRMWiki/Feature 135592 Create Cycle/Geo Fencing", None).to_string(), "p0ec3f5f6");
    assert_eq!(feature_key("/HRMWiki/feature 135592 create cycle/GEO FENCING", None).to_string(), "p0ec3f5f6");
    assert_eq!(feature_key("/HR/Ünïcode Feature", None).to_string(), "pf13da17e");
    assert_eq!(feature_key("/Feature 135592", None).to_string(), "pd596641d");
    assert_eq!(feature_key("/Plain", None).to_string(), "p9131cfbd");
    assert_eq!(
        feature_key("/HRMWiki/PD AI Journey Pilot/PD Feature Documentation/Feature 169813 Employee Attributes", None)
            .to_string(),
        "pab1f13a0"
    );
    assert!(feature_key("/Plain", None).is_made());
    assert!(!FeatureKey::from(5).is_made());
}

#[test]
fn feature_id_round_trips_as_the_json_type_it_was_read_as() {
    let w: WikiBlock = serde_json::from_value(block(json!(135592))).unwrap();
    assert_eq!(w.feature_id, FeatureKey::from(135592));
    assert_eq!(serde_json::to_value(&w).unwrap()["feature_id"], json!(135592));
    assert!(serde_json::to_value(&w).unwrap()["feature_id"].is_number());

    let w: WikiBlock = serde_json::from_value(block(json!("p0ec3f5f6"))).unwrap();
    assert!(w.feature_id.is_made());
    assert_eq!(serde_json::to_value(&w).unwrap()["feature_id"], json!("p0ec3f5f6"));

    for bad in ["q123", "p0EC3F5F6", "p0ec3f5", "p0ec3f5f60", ""] {
        assert!(serde_json::from_value::<WikiBlock>(block(json!(bad))).is_err(), "{bad} must not load");
    }
}

#[test]
fn parse_takes_a_decimal_id_or_a_made_key() {
    assert_eq!(FeatureKey::parse("135592"), Some(FeatureKey::from(135592)));
    assert_eq!(FeatureKey::parse("p0ec3f5f6").unwrap().to_string(), "p0ec3f5f6");
    assert_eq!(FeatureKey::parse("q123"), None);
    assert_eq!(FeatureKey::parse(""), None);
}

#[test]
fn an_attachment_name_takes_either_key() {
    assert_eq!(attachment_name(&FeatureKey::from(12), "test-analysis/journeys.svg", 1), "F12-journeys-v1.svg");
    assert_eq!(attachment_name(&feature_key("/Plain", None), "test-analysis/journeys.svg", 2), "Fp9131cfbd-journeys-v2.svg");
}
