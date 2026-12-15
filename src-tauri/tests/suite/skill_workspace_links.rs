use std::collections::{BTreeMap, BTreeSet};

use v2_lib::skills::workspace::links::{
    attachment_link, attachment_name, from_wiki, page_link, page_path, page_url, stage_page_links, to_wiki, unknown_links,
    FOOTER,
};
use v2_lib::skills::workspace::{WikiBlock, ANALYSIS};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn pages() -> BTreeMap<String, String> {
    stage_page_links("/F/", &ANALYSIS)
}

fn names() -> BTreeMap<String, String> {
    map(&[("journeys.svg", "F1234-journeys-v2.svg"), ("journeys.json", "F1234-journeys-v1.json")])
}

#[test]
fn page_link_matches_python() {
    // Values printed by workspace.page_link in the published script.
    assert_eq!(page_link("/F/Test Analysis/Questions and answers"), "/F/Test-Analysis/Questions-and-answers");
    assert_eq!(page_link("/A-B c"), "/A%2DB-c");
    assert_eq!(page_link("/Ünï é/a&b+c"), "/%C3%9Cn%C3%AF-%C3%A9/a%26b%2Bc");
    assert_eq!(page_link(""), "/");
}

#[test]
fn paths_and_names() {
    assert_eq!(page_path("/F/", "Test Analysis", None), "/F/Test Analysis");
    assert_eq!(page_path("/F", "Test Analysis", Some("Questions and answers")), "/F/Test Analysis/Questions and answers");
    assert_eq!(page_path("/F", "P", Some("")), "/F/P");
    assert_eq!(attachment_name(&1234.into(), "my file.svg", 3), "F1234-my file-v3.svg");
    assert_eq!(attachment_name(&1.into(), "dir/a.b.json", 1), "F1-a.b-v1.json");
    assert_eq!(attachment_name(&1.into(), "dir\\a.b.json", 1), "F1-a.b-v1.json");
    assert_eq!(attachment_name(&1.into(), ".hidden", 1), "F1-.hidden-v1");
    assert_eq!(attachment_link("F1-my file-v3.svg"), "/.attachments/F1-my%20file-v3.svg");
    assert_eq!(attachment_link("F1-é-v3.svg"), "/.attachments/F1-%C3%A9-v3.svg");
}

#[test]
fn page_url_encodes_every_segment() {
    let w = WikiBlock {
        organization: "https://dev.azure.com/o r".into(),
        project: "P x".into(),
        wiki: "W/w".into(),
        feature_path: "/F".into(),
        feature_id: 1.into(),
    };
    assert_eq!(page_url(&w, "/F/a b"), "https://dev.azure.com/o%20r/P%20x/_wiki/wikis/W%2Fw?pagePath=%2FF%2Fa%20b");
}

#[test]
fn up_rewrites() {
    let text = "![User journeys](journeys.svg) [q](questions-and-answers.md) [x](notes.md)\n";
    let out = to_wiki(text, &pages(), &names(), &["journeys.json".to_string()]);
    assert_eq!(
        out,
        "![User journeys](/.attachments/F1234-journeys-v2.svg) [q](/F/Test-Analysis/Questions-and-answers) [x](notes.md)\n\
         \n---\n\nData files: [journeys.json](/.attachments/F1234-journeys-v1.json)\n"
    );
    assert!(out.contains(FOOTER));
    assert_eq!(to_wiki("plain", &pages(), &names(), &[]), "plain");
}

#[test]
fn round_trip() {
    let one = "# Analysis\n\n![User journeys](journeys.svg)\n\nSee [the questions](questions-and-answers.md) and [notes](notes.md).\n";
    let two = "# Q\n\n[back](test-analysis.md) ![j](journeys.svg)";
    for x in [one, two] {
        let up = to_wiki(x, &pages(), &names(), &["journeys.json".to_string()]);
        let (down, found) = from_wiki(&up, &pages());
        assert_eq!(down, x);
        let mut want = BTreeMap::new();
        want.insert("journeys.svg".to_string(), ("F1234-journeys-v2.svg".to_string(), 2));
        want.insert("journeys.json".to_string(), ("F1234-journeys-v1.json".to_string(), 1));
        assert_eq!(found, want);
    }
}

#[test]
fn lazy_split_matches_python() {
    // Python printed: ('![a](a-v1.svg) b-v1.svg.png x c d.svg\nj.svg',
    //   {'a-v1.svg': ('F1234-a-v1-v2.svg', 2), 'b-v1.svg.png': ('F1234-b-v1.svg-v3.png', 3), 'c d.svg': ('F1234-c d-v2.svg', 2), 'j.svg': ('F999-j-v1.svg', 1)})
    let t = "![a](/.attachments/F1234-a-v1-v2.svg) /.attachments/F1234-b-v1.svg-v3.png x /.attachments/F1234-c%20d-v2.svg\n/.attachments/F999-j-v1.svg";
    let (down, found) = from_wiki(t, &BTreeMap::new());
    assert_eq!(down, "![a](a-v1.svg) b-v1.svg.png x c d.svg\nj.svg");
    let mut want = BTreeMap::new();
    want.insert("a-v1.svg".to_string(), ("F1234-a-v1-v2.svg".to_string(), 2));
    want.insert("b-v1.svg.png".to_string(), ("F1234-b-v1.svg-v3.png".to_string(), 3));
    want.insert("c d.svg".to_string(), ("F1234-c d-v2.svg".to_string(), 2));
    want.insert("j.svg".to_string(), ("F999-j-v1.svg".to_string(), 1));
    assert_eq!(found, want);
}

#[test]
fn unknown_links_reported() {
    let known: BTreeSet<String> = ["a.md".to_string()].into();
    let t = "[x](notes.md) [y](http://a) [z](#a) [w](/abs) [m](mailto:a) [k](a.md)";
    assert_eq!(unknown_links(t, &known), vec!["notes.md".to_string()]);
    // Python's \s includes \x1c-\x1f, so this is no link at all.
    assert!(unknown_links("[a](journeys.svg\x1c)", &known).is_empty());
}

#[test]
fn no_panics_on_odd_input() {
    let p = BTreeMap::new();
    for t in [
        "",
        "/.attachments/F1234-",
        "/.attachments/F1234-é-v",
        "/.attachments/F1234-é-vé",
        "/.attachments/F1234-éé-v1.é",
        "/.attachments/F1234-a-v99999999999.svg",
        "/.attachments/F1234-a-v1.svg",
        "](",
        "](x",
        "%",
        "%E",
        "%ZZ",
        "/.attachments/F1234-%C3-v1.svg",
        "日本語-v1.svg](/.attachments/F1234-日-v2.svg)",
    ] {
        let _ = from_wiki(t, &p);
        let _ = to_wiki(t, &p, &p, &["missing.json".to_string()]);
        let _ = unknown_links(t, &BTreeSet::new());
    }
    // A link at the very end, no closing character.
    let (down, found) = from_wiki("/.attachments/F1234-a-v1.svg", &p);
    assert_eq!(down, "a.svg");
    assert_eq!(found["a.svg"], ("F1234-a-v1.svg".to_string(), 1));
}

#[test]
fn long_lines_stay_fast() {
    // About 1 MB in one whitespace-free run, every start failing: no valid ending.
    let t = "/.attachments/F1234-".repeat(52_000);
    let start = std::time::Instant::now();
    let (down, found) = from_wiki(&t, &BTreeMap::new());
    let took = start.elapsed();
    assert_eq!(down, t);
    assert!(found.is_empty());
    let start = std::time::Instant::now();
    let _ = to_wiki(&"](a".repeat(350_000), &BTreeMap::new(), &BTreeMap::new(), &[]);
    println!("from_wiki {took:?}, to_wiki {:?}", start.elapsed());
    assert!(took.as_secs_f64() < 1.0, "from_wiki took {took:?}");
}

#[test]
fn an_attachment_named_with_another_key_is_taken_and_any_other_file_is_left_alone() {
    let text = "![a](/.attachments/F77-journeys-v1.svg) ![b](/.attachments/Fp0a1b2c3d-map-v2.svg)\n";
    let (out, found) = from_wiki(text, &BTreeMap::new());
    assert_eq!(out, "![a](journeys.svg) ![b](map.svg)\n");
    assert_eq!(found["journeys.svg"], ("F77-journeys-v1.svg".into(), 1));
    assert_eq!(found["map.svg"], ("Fp0a1b2c3d-map-v2.svg".into(), 2));
    let other = "![c](/.attachments/Flow-chart-v2.png) ![d](/.attachments/screen-v1.png)\n";
    assert_eq!(from_wiki(other, &BTreeMap::new()).0, other);
}

#[test]
fn a_key_with_upper_case_or_too_few_hex_digits_is_not_ours() {
    for t in ["![a](/.attachments/Fp0A1B2C3D-map-v2.svg)\n", "![a](/.attachments/Fp0a1b2c3-map-v2.svg)\n"] {
        let (out, found) = from_wiki(t, &BTreeMap::new());
        assert_eq!(out, t);
        assert!(found.is_empty());
    }
}
