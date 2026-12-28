//! Golden vectors ported 1:1 from v1 tests/test_import_parser.py.

use std::collections::HashMap;
use v2_lib::import_parser::{export_queue_to_html, export_queue_to_json, parse_file};
use v2_lib::model::TestCase;
use v2_lib::steps_xml::Step;

fn tmp_path(name: &str) -> String {
    let dir = std::env::temp_dir().join("tcm-v2-import-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{}-{}", std::process::id(), name))
        .to_string_lossy()
        .to_string()
}

#[test]
fn json_export_round_trips_through_the_importer() {
    let queue = vec![
        TestCase {
            title: "JSON case".into(),
            steps: vec![Step { action: "Do".into(), expected: "Done".into(), shared: None, attachments: vec![] }],
            tags: "smoke".into(),
            automation_status: "Planned".into(),
            module_value: "Auth".into(),
            preconditions: "Logged out".into(),
            update_id: Some(77),
            priority: None,
            comment: "Flaky on Fridays - re-check with QA".into(),
            reviewer_notes: "## Source\n\nSpec **3.2**, AC-4. Out of scope: SSO.".into(),
            area: "Manage Events / Create / Validation".into(),
            spec_order: None,
            tester_order: None,
            findings: vec![],
            source: Default::default(),
            removed_attachments: vec![],
        },
        TestCase {
            title: "New one".into(),
            steps: vec![Step { action: "Go".into(), expected: "".into(), shared: None, attachments: vec![] }],
            automation_status: "Not Automated".into(),
            ..Default::default()
        },
    ];
    let path = tmp_path("roundtrip.json");
    export_queue_to_json(&queue, &path).unwrap();

    // v1 wrapper shape present
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["format"], "azure-devops-test-cases");
    assert_eq!(doc["version"], 1);
    assert!(doc["instructions"].as_str().unwrap().contains("UPDATES"));

    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    assert_eq!(cases.len(), 2);
    assert_eq!(cases[0].update_id, Some(77));
    assert_eq!(cases[0].module_value, "Auth");
    assert_eq!(cases[0].preconditions, "Logged out");
    // The in-app comment survives the JSON round trip (and only that -
    // it is never mapped to an ADO field).
    assert_eq!(cases[0].comment, "Flaky on Fridays - re-check with QA");
    assert_eq!(cases[1].comment, "");
    assert_eq!(cases[1].update_id, None);
    // Reviewer notes ride the same road: written out, read back, markdown
    // untouched on the way through - the file is the transport, not the
    // renderer.
    assert_eq!(
        cases[0].reviewer_notes,
        "## Source\n\nSpec **3.2**, AC-4. Out of scope: SSO."
    );
    assert_eq!(cases[1].reviewer_notes, "");
    // The area path rides the same road as the notes: written, read back
    // verbatim, and absent from a case that has none.
    assert_eq!(cases[0].area, "Manage Events / Create / Validation");
    assert_eq!(cases[1].area, "");
    assert!(
        doc["instructions"].as_str().unwrap().contains("'area'"),
        "the file's own instructions must tell an assistant about area"
    );
    assert!(doc["instructions"].as_str().unwrap().contains("not the work item's Area Path"));

    // And neither app-only field is written when it is empty, so a draft
    // an assistant round-trips does not grow keys nobody asked for.
    let second = &doc["test_cases"][1];
    assert!(second.get("comment").is_none(), "{second}");
    assert!(second.get("reviewer_notes").is_none(), "{second}");
    assert!(second.get("area").is_none(), "{second}");
    // Nor `id`. It used to be written as `null` for every case that did not
    // have one, which says exactly what saying nothing says - while making
    // a caller who passed 14 id-less cases read past an added key on all 14
    // to confirm their bulk edit did only what it claimed.
    assert!(second.get("id").is_none(), "{second}");
    // A case that HAS an id still carries it - that is the whole update
    // contract.
    assert_eq!(doc["test_cases"][0]["id"], serde_json::json!(77));
}

/// A problem an assistant found travels with its case: read from the
/// file, written back on export, kind validated, bare strings allowed.
#[test]
fn findings_round_trip_with_the_case_and_bad_kinds_warn() {
    let json = serde_json::json!({
        "test_cases": [{
            "title": "Cut-off closes the order",
            "automation_status": "Not Automated",
            "steps": [{ "action": "Open the page.", "expected": "Closed." }],
            "findings": [
                { "kind": "spec", "subject": "Orders.md 7.7", "title": "AC-3 contradicts the table", "detail": "Table says **closed**." },
                "Step 3 expects a toast the spec never mentions",
                { "kind": "vibes", "title": "Not a kind" }
            ]
        }]
    })
    .to_string();
    let path = tmp_path("findings.json");
    std::fs::write(&path, &json).unwrap();
    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    std::fs::remove_file(&path).ok();
    assert_eq!(cases.len(), 1);
    let f = &cases[0].findings;
    assert_eq!(f.len(), 2, "the bad kind is dropped: {f:?}");
    assert_eq!(f[0].kind, "spec");
    assert_eq!(f[0].subject, "Orders.md 7.7");
    assert_eq!(f[0].detail, "Table says **closed**.");
    assert_eq!(f[1].kind, "test_case", "a bare string is a finding about the case itself");
    assert_eq!(f[1].title, "Step 3 expects a toast the spec never mentions");
    assert!(warnings.iter().any(|w| w.contains("findings") && w.contains("vibes")), "{warnings:?}");

    let out = v2_lib::import_parser::queue_to_json_string(&cases).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let back = &v["test_cases"][0]["findings"];
    assert_eq!(back.as_array().unwrap().len(), 2);
    assert_eq!(back[0]["subject"], "Orders.md 7.7");
    assert!(back[1].get("subject").is_none(), "empty subject is not written");

    // A case with no findings writes no key (the AI_INSTRUCTIONS text
    // itself mentions the word, so check the record, not the whole doc).
    let plain = TestCase { title: "P".into(), steps: cases[0].steps.clone(), automation_status: "Planned".into(), ..Default::default() };
    let out = v2_lib::import_parser::queue_to_json_string(&[plain]).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v["test_cases"][0].get("findings").is_none(), "{out}");
}

/// The two sort orders ride the JSON like the notes do: written when
/// present, absent when not, read back exactly - and a junk value warns
/// instead of silently vanishing, because a file that LOOKS ordered and is
/// not would be sorted into nonsense with no explanation.
#[test]
fn sort_orders_round_trip_and_junk_values_warn() {
    let queue = vec![
        TestCase {
            title: "Ordered".into(),
            steps: vec![Step { action: "Do".into(), expected: String::new(), shared: None, attachments: vec![] }],
            automation_status: "Not Automated".into(),
            spec_order: Some(2),
            tester_order: Some(1),
            ..Default::default()
        },
        TestCase {
            title: "Unordered".into(),
            steps: vec![Step { action: "Go".into(), expected: String::new(), shared: None, attachments: vec![] }],
            automation_status: "Not Automated".into(),
            ..Default::default()
        },
    ];
    let path = tmp_path("orders.json");
    export_queue_to_json(&queue, &path).unwrap();

    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["test_cases"][0]["spec_order"], serde_json::json!(2));
    assert_eq!(doc["test_cases"][0]["tester_order"], serde_json::json!(1));
    // Absent, not null: same shape rule as the notes and `id`.
    assert!(doc["test_cases"][1].get("spec_order").is_none());
    assert!(doc["test_cases"][1].get("tester_order").is_none());

    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(cases[0].spec_order, Some(2));
    assert_eq!(cases[0].tester_order, Some(1));
    assert_eq!(cases[1].spec_order, None);

    // Junk: a string, a zero, a negative - each is refused with a warning,
    // never read as an order.
    let junk = serde_json::json!({ "test_cases": [
        { "title": "A", "automation_status": "Not Automated",
          "steps": [{ "action": "x" }], "spec_order": "first", "tester_order": 0 },
    ]})
    .to_string();
    let path2 = tmp_path("orders-junk.json");
    std::fs::write(&path2, junk).unwrap();
    let parsed = parse_file(&path2).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    assert_eq!(cases[0].spec_order, None);
    assert_eq!(cases[0].tester_order, None);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("spec_order"), "{warnings:?}");
}

/// The browser view says what importing each case will DO - the same
/// UPDATE/NEW distinction the queue rows carry. Draft pages only: cases
/// already living in Azure DevOps are neither.
#[test]
fn the_draft_page_badges_each_case_new_or_update() {
    let queue = vec![
        TestCase {
            title: "Creates fresh".into(),
            steps: vec![Step { action: "x".into(), expected: String::new(), shared: None, attachments: vec![] }],
            automation_status: "Not Automated".into(),
            ..Default::default()
        },
        TestCase {
            title: "Writes over 77".into(),
            steps: vec![Step { action: "x".into(), expected: String::new(), shared: None, attachments: vec![] }],
            automation_status: "Not Automated".into(),
            update_id: Some(77),
            ..Default::default()
        },
    ];
    let path = tmp_path("op-badges.html");
    v2_lib::import_parser::export_queue_to_html(&queue, &path, "", None, &Default::default())
        .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("op-new"), "a case without an id creates: {html}");
    assert!(html.contains("op-update"), "a case with an id updates");
    // The UPDATE chip sits beside the id it will write over.
    assert!(html.contains("<span class='chip op-update'>Update</span><span class='wid'>#77</span>"));
    // A space after the id: double-clicking the number selects the number
    // alone, not the number and the first word of the title.
    assert!(html.contains("<span class='wid'>#77</span> <span class='title'>"), "{html}");

    // The page of EXISTING cases carries no operation chips.
    let note_ctx = v2_lib::import_parser::NoteCtx {
        port: 1,
        token: "t".into(),
        org: "acme".into(),
        notes: Default::default(),
    };
    let path2 = tmp_path("op-badges-ado.html");
    v2_lib::import_parser::export_queue_to_html(
        &queue,
        &path2,
        "",
        Some(v2_lib::import_parser::CommentCtx::Ado(&note_ctx)),
        &Default::default(),
    )
    .unwrap();
    let ado = std::fs::read_to_string(&path2).unwrap();
    // Assert on the chip MARKUP, not the bare class names - the shared
    // stylesheet defines .op-new/.op-update on every page, including this
    // one where no chip is ever rendered.
    assert!(
        !ado.contains("<span class='chip op-new'>") && !ado.contains("<span class='chip op-update'>"),
        "existing cases are neither"
    );
}

/// A bulk edit owns the CASES, not the file: writing them back must leave
/// every other top-level key - the general comments, keys this app has
/// never heard of - exactly as the file had them.
#[test]
fn merging_cases_back_preserves_the_rest_of_the_file() {
    let original = serde_json::json!({
        "format": "azure-devops-test-cases",
        "comments": { "general": "Reviewed by QA on Friday" },
        "somebody_elses_key": [1, 2, 3],
        "test_cases": [
            { "title": "Old title", "automation_status": "Not Automated",
              "steps": [{ "action": "x" }] },
        ],
    })
    .to_string();
    let edited = vec![TestCase {
        title: "Renamed by bulk edit".into(),
        steps: vec![Step { action: "x".into(), expected: String::new(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        tags: "smoke".into(),
        ..Default::default()
    }];

    let out = v2_lib::import_parser::merge_cases_into_draft(&original, &edited).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["test_cases"][0]["title"], "Renamed by bulk edit");
    assert_eq!(doc["test_cases"][0]["tags"], "smoke");
    assert_eq!(doc["comments"]["general"], "Reviewed by QA on Friday", "{out}");
    assert_eq!(doc["somebody_elses_key"], serde_json::json!([1, 2, 3]));

    // And the result re-imports: the write-back must never produce a file
    // the importer itself would refuse.
    let path = tmp_path("merged.json");
    std::fs::write(&path, &out).unwrap();
    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(cases[0].title, "Renamed by bulk edit");
}

/// A bare-array draft has nothing to preserve; it comes back in the
/// standard wrapper shape, which is the repair rather than a loss.
#[test]
fn merging_into_a_bare_array_produces_the_wrapper_shape() {
    let edited = vec![TestCase {
        title: "A".into(),
        steps: vec![Step { action: "x".into(), expected: String::new(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    }];
    let out =
        v2_lib::import_parser::merge_cases_into_draft("[{\"title\":\"A\"}]", &edited).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["format"], "azure-devops-test-cases");
    assert_eq!(doc["test_cases"][0]["title"], "A");
}

/// A reviewer who wants the notes out of the way is usually halfway down
/// a long page when they decide that, so the control lives in the sticky
/// search bar - one that has scrolled away is no control.
#[test]
fn the_report_can_hide_its_reviewer_notes() {
    let with_notes = vec![TestCase {
        title: "Has notes".into(),
        steps: vec![Step { action: "Do".into(), expected: "Done".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        reviewer_notes: "Spec: Step10.md 7.7".into(),
        spec_order: None,
        tester_order: None,
        ..Default::default()
    }];
    let path = tmp_path("notes-toggle.html");
    export_queue_to_html(&with_notes, &path, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    // The button is in the sticky bar, not beside a case.
    let bar = search_bar(&html);
    assert!(bar.contains("id='tc-notes'"), "toggle belongs in the sticky bar: {bar}");
    // Pressed state is exposed, so it is a real toggle to a screen reader.
    assert!(html.contains("aria-pressed="), "{html}");
    // And one rule does the hiding, rather than walking the DOM - as a
    // grid-row collapse, so the notes close with a motion instead of
    // blinking out of existence.
    assert!(html.contains("body.notes-off .rev-wrap"), "{html}");
    assert!(html.contains("grid-template-rows: 0fr"), "the hide must animate: {html}");

    // Each note also carries its own x, which collapses just that case's
    // notes - and the global Show resurrects them all, so a note cannot be
    // lost to a forgotten click.
    assert!(html.contains("class='rev-close'"), "{html}");
    assert!(html.contains("rev-closed"), "{html}");
    assert!(
        html.contains("aria-label='Hide these reviewer notes'"),
        "the x needs a name for screen readers: {html}"
    );

    // No notes anywhere: no button. A control that hides nothing is just
    // another thing to read.
    let without = vec![TestCase {
        title: "No notes".into(),
        steps: vec![Step { action: "Do".into(), expected: "Done".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    }];
    let path2 = tmp_path("notes-toggle-none.html");
    export_queue_to_html(&without, &path2, "", None, &Default::default()).unwrap();
    let plain = std::fs::read_to_string(&path2).unwrap();
    assert!(!plain.contains("id='tc-notes'"), "nothing to hide, so no button");
}

/// Findings get the same two controls the reviewer notes have: one button
/// in the sticky bar for all of them, and an x per case. A page of twenty
/// findings blocks is otherwise a page nobody can read past.
#[test]
fn findings_can_be_hidden_from_the_page() {
    use v2_lib::model::CaseFinding;
    let with_findings = vec![TestCase {
        title: "Has findings".into(),
        steps: vec![Step { action: "Do".into(), expected: "Done".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        findings: vec![CaseFinding {
            kind: "spec".into(),
            subject: "AC-4".into(),
            detail: "The spec does not say what happens on a second submit.".into(),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let path = tmp_path("findings-toggle.html");
    export_queue_to_html(&with_findings, &path, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    // The toggle belongs in the sticky bar, beside the notes one.
    let bar = search_bar(&html);
    assert!(bar.contains("id='tc-findings'"), "toggle belongs in the sticky bar: {bar}");
    // One class on <body> does the hiding, as an animated grid collapse.
    assert!(html.contains("body.findings-off .find-wrap"), "{html}");
    // And each block carries its own named x.
    assert!(html.contains("class='find-close'"), "{html}");
    assert!(html.contains("find-closed"), "{html}");
    assert!(
        html.contains("aria-label='Hide these findings'"),
        "the x needs a name for screen readers: {html}"
    );
    // Still open by default: a finding behind a closed disclosure is a
    // finding nobody reads.
    assert!(html.contains("<details class='findings' open>"), "{html}");

    // No findings anywhere: no button.
    let without = vec![TestCase {
        title: "No findings".into(),
        steps: vec![Step { action: "Do".into(), expected: "Done".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    }];
    let path2 = tmp_path("findings-toggle-none.html");
    export_queue_to_html(&without, &path2, "", None, &Default::default()).unwrap();
    let plain = std::fs::read_to_string(&path2).unwrap();
    assert!(!plain.contains("id='tc-findings'"), "nothing to hide, so no button");
}

/// The reviewer-facing half: notes reach the browser page as RENDERED
/// markdown, in their own panel, and the page still carries the ordinary
/// comment boxes alongside them.
#[test]
fn reviewer_notes_render_as_markdown_in_the_review_page() {
    let queue = vec![TestCase {
        title: "Login".into(),
        steps: vec![Step { action: "Open".into(), expected: "Shown".into(), shared: None, attachments: vec![] }],
        automation_status: "Planned".into(),
        reviewer_notes: "## Where this came from\n\n\
                         Covers [AC-4](https://spec.invalid/auth#ac4).\n\n\
                         - `POST /session` only\n- SSO is **out of scope**\n\n\
                         <img src=x onerror=alert(1)>"
            .into(),
        spec_order: None,
        tester_order: None,
        ..Default::default()
    }];
    let path = tmp_path("reviewer-notes.html");
    v2_lib::import_parser::export_queue_to_html(&queue, &path, "", None, &Default::default())
        .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    // The label opens the summary; the per-note close button lives inside
    // it too, so an exact "<summary>...</summary>" match would be asserting
    // a layout this page deliberately does not have.
    assert!(
        html.contains("<summary>Reviewer notes"),
        "the panel is labelled"
    );
    assert!(
        html.contains("class='rev-close'"),
        "each note carries its own close control"
    );
    assert!(html.contains("<details class='rev' open>"), "and open by default");
    assert!(html.contains("<h5>Where this came from</h5>"), "markdown headings render: {html}");
    assert!(html.contains(r#"<a href="https://spec.invalid/auth#ac4""#), "links render");
    assert!(html.contains("<strong>out of scope</strong>"));
    assert!(html.contains("<code>POST /session</code>"));
    // The note is remote-authored text in a page opened from a temp file.
    assert!(!html.contains("onerror"), "HTML in a note must not survive: {html}");

    // A case with no notes gets no panel at all - an empty labelled box on
    // every card would be worse than nothing.
    let bare = vec![TestCase {
        title: "No notes".into(),
        steps: vec![Step { action: "Open".into(), expected: "".into(), shared: None, attachments: vec![] }],
        automation_status: "Planned".into(),
        ..Default::default()
    }];
    let path2 = tmp_path("reviewer-notes-none.html");
    v2_lib::import_parser::export_queue_to_html(&bare, &path2, "", None, &Default::default())
        .unwrap();
    // Checked against the MARKUP, not the words: "Reviewer notes" also
    // appears in the stylesheet's own comment, which every page carries.
    assert!(!std::fs::read_to_string(&path2).unwrap().contains("<details class='rev'"));
}

/// The sticky bar at the top of the review page: from its opening tag to
/// the no-match line that follows it. (The bar holds nested boxes of its
/// own, so its first closing tag is not its end.)
fn search_bar(html: &str) -> &str {
    let bar = html.split("<div class='searchbar'>").nth(1).expect("search bar");
    bar.split("id='tc-no-match'").next().unwrap()
}

/// Show on cards offers a switch only for a kind of row some case has: a
/// switch that hides nothing is just another thing to read.
#[test]
fn show_on_cards_offers_only_the_kinds_present() {
    let case = |status: &str| TestCase {
        title: "Login".into(),
        steps: vec![],
        tags: String::new(),
        automation_status: status.into(),
        module_value: String::new(),
        preconditions: String::new(),
        update_id: None,
        priority: None,
        comment: String::new(),
        reviewer_notes: String::new(),
        area: String::new(),
        spec_order: None,
        tester_order: None,
        findings: vec![],
        source: Default::default(),
        removed_attachments: vec![],
    };
    let path = tmp_path("show-on-cards.html");
    v2_lib::import_parser::export_queue_to_html(&[case("Planned")], &path, "", None, &Default::default())
        .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("id='tc-show-status' checked"));
    assert!(!html.contains("id='tc-show-module'"));
    assert!(!html.contains("id='tc-show-tags'"));

    // Nothing to hide at all: no group.
    v2_lib::import_parser::export_queue_to_html(&[case("")], &path, "", None, &Default::default()).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("id='tc-show-head'"));
}

#[test]
fn html_export_carries_cases_and_search() {
    let queue = vec![TestCase {
        title: "Login <works>".into(),
        steps: vec![Step { action: "Open & go".into(), expected: "Shown".into(), shared: None, attachments: vec![] }],
        tags: "smoke; ui".into(),
        automation_status: "Planned".into(),
        module_value: "Auth".into(),
        preconditions: "".into(),
        update_id: Some(42),
        priority: None,
        comment: String::new(),
        reviewer_notes: String::new(),
        area: String::new(),
        spec_order: None,
        tester_order: None,
        findings: vec![],
        source: Default::default(),
        removed_attachments: vec![],
    }];
    let path = tmp_path("report.html");
    v2_lib::import_parser::export_queue_to_html(&queue, &path, "PBI #7", None, &Default::default())
        .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("Login &lt;works&gt;")); // escaped
    assert!(html.contains("Open &amp; go"));
    assert!(html.contains("#42"));
    assert!(html.contains("chip status")); // Planned chip
    assert!(html.contains("tc-search")); // client-side filter
    assert!(html.contains("None")); // empty prerequisites block still shown
    assert!(html.contains("PBI #7")); // subtitle
    assert!(!html.contains("class='note-box'")); // no note ctx -> no comment boxes

    // The search field selector: All fields / Title / ID / Prerequisites /
    // Steps / Tags / Module.
    assert!(html.contains("<select id='tc-field' aria-label='Search in'>"));
    assert!(html.contains("<option value='title'>Title</option>"));
    assert!(html.contains("<option value='pre'>Prerequisites</option>"));
    assert!(html.contains("placeholder='Search test cases'"));
    // The match switches sit in the search box with the field and query.
    assert!(html.contains("<div class='tc-searchbox'>"));
    for id in ["tc-case", "tc-word", "tc-regex"] {
        assert!(html.contains(&format!("id='{id}' aria-pressed='false'")), "{id}");
    }
    // Each metadata row says its kind, so Show on cards can hide it.
    for kind in ["status", "module", "tags"] {
        assert!(html.contains(&format!("<div class='metarow m-{kind}'>")), "{kind}");
        assert!(html.contains(&format!("id='tc-show-{kind}' checked")), "{kind}");
    }
    assert!(html.contains("id='tc-show-head'>Show on cards</div>"));
    assert!(html.contains("<span class='title'>"));
    assert!(html.contains("<td class='action' data-md='"));
    assert!(html.contains("<td class='expected' data-md='"));
    assert!(html.contains("<span class='chip tag'>")); // this fixture carries tags
}

/// The page opens in a browser, so it wears the app's theme - and carries
/// the other scheme plus a switch, because the tab outlives the theme the
/// app was in when it opened.
#[test]
fn the_test_case_page_is_themed_and_can_be_flipped() {
    let queue = vec![v2_lib::model::TestCase {
        title: "Login".into(),
        steps: vec![],
        tags: String::new(),
        automation_status: "Planned".into(),
        module_value: String::new(),
        preconditions: String::new(),
        update_id: None,
        priority: None,
        comment: String::new(),
        reviewer_notes: String::new(),
        area: String::new(),
        spec_order: None,
        tester_order: None,
        findings: vec![],
        source: Default::default(),
        removed_attachments: vec![],
    }];
    // Spelled out rather than `..Default::default()`: that default is the
    // LIGHT palette, so a partial dark fixture inherits #1f2530 text onto
    // a black page - a page this test would then have called themed.
    let oled = v2_lib::webtheme::ReportPalette {
        bg: "#000000".into(),
        surface: "#0b0b0d".into(),
        surface_2: "#141418".into(),
        text: "#e5e7eb".into(),
        muted: "#9ca3af".into(),
        faint: "#6b7280".into(),
        border: "#27272a".into(),
        accent: "#22c55e".into(),
        success: "#22c55e".into(),
        danger: "#ef4444".into(),
        warning: "#f59e0b".into(),
        dark: true,
    };
    let path = tmp_path("report-themed.html");
    v2_lib::import_parser::export_queue_to_html(
        &queue,
        &path,
        "",
        None,
        &v2_lib::webtheme::PagePalette {
            light: Default::default(),
            dark: oled,
            dark_first: true,
        },
    )
    .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    assert!(html.contains(r#"data-scheme="dark""#), "opens in the app's scheme");
    assert!(html.contains("--bg: #000000"), "the app's palette reaches the page");
    // Text and background have to come from the SAME scheme, or the page
    // opens as light-grey text on black.
    let dark_vars = html.split(r#":root[data-scheme="dark"]"#).nth(1).unwrap();
    assert!(dark_vars.contains("--text: #e5e7eb"), "dark text with the dark background");
    assert!(html.contains(r#":root[data-scheme="dark"]"#), "the other scheme ships too");
    assert!(html.contains(r#"id="scheme-switch""#));
    // The stylesheet has to CONSUME the variables. It was written in fixed
    // hex, and a single leftover literal is an element that stays light on
    // a black page - so the check is that none survive in the rules.
    assert!(html.contains("background: var(--bg)"));
    let css = html.split("</style>").next().unwrap();
    let rules = css.split(r#":root[data-scheme="dark"]"#).nth(1).unwrap();
    for leftover in ["#f3f5f8", "#dde3ec", "#2a7ab8", "#44506a", "#c9d3e2"] {
        assert!(
            !rules.contains(leftover),
            "hardcoded {leftover} left in the stylesheet - it will not follow the theme"
        );
    }
}

#[test]
fn html_export_with_note_ctx_adds_autosaving_comment_boxes() {
    let queue = vec![
        TestCase {
            title: "Existing case".into(),
            steps: vec![],
            automation_status: "Planned".into(),
            update_id: Some(42),
            ..Default::default()
        },
        TestCase {
            title: "New case (no id yet)".into(),
            steps: vec![],
            automation_status: "Planned".into(),
            update_id: None,
            ..Default::default()
        },
    ];
    let mut notes = std::collections::HashMap::new();
    notes.insert("42".to_string(), "Needs the <new> dialog".to_string());
    let ctx = v2_lib::import_parser::NoteCtx {
        port: 4711,
        token: "secret".into(),
        org: "acme".into(),
        notes,
    };

    let path = tmp_path("report-notes.html");
    v2_lib::import_parser::export_queue_to_html(
        &queue,
        &path,
        "",
        Some(v2_lib::import_parser::CommentCtx::Ado(&ctx)),
        &Default::default(),
    )
    .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    // The identified case gets a prefilled (escaped) comment box...
    assert!(html.contains("data-ado='42'"));
    assert!(html.contains("Needs the &lt;new&gt; dialog"));
    // ...wired to the loopback listener with the org baked in.
    assert!(html.contains("var NOTE_PORT=4711"));
    assert!(html.contains("var NOTE_ORG=\"acme\""));
    assert!(html.contains("/note"));
    // Cases without a work item id get no box (nowhere to attach the note).
    assert_eq!(html.matches("note-box' id=").count(), 1);
}

#[test]
fn is_valid_rules_ported() {
    let ok = TestCase {
        title: "T".into(),
        steps: vec![Step { action: "Do".into(), expected: "".into(), shared: None, attachments: vec![] }],
        automation_status: "Planned".into(),
        ..Default::default()
    };
    assert!(ok.is_valid().is_ok());

    let mut bad = ok.clone();
    bad.title = "  ".into();
    assert!(bad.is_valid().unwrap_err().contains("Title is required"));

    let mut bad = ok.clone();
    bad.title = "X".repeat(300);
    assert!(bad.is_valid().unwrap_err().contains("255"));

    let mut bad = ok.clone();
    bad.steps.clear();
    assert!(bad.is_valid().unwrap_err().contains("At least one step"));

    let mut bad = ok.clone();
    bad.steps[0].action = " ".into();
    assert!(bad.is_valid().unwrap_err().contains("Step 1 action"));

    let mut bad = ok.clone();
    bad.automation_status = "Automated".into();
    assert!(bad.is_valid().unwrap_err().contains("Invalid automation status"));

    let mut bad = ok.clone();
    bad.tags = "a, b".into();
    assert!(bad.is_valid().unwrap_err().contains("semicolons"));
}

/// JSON is the only interchange format. The spreadsheet readers and writers
/// were ported from v1 but nothing in the v2 UI ever called them - every
/// file dialog filters to .json - so they were removed along with calamine,
/// rust_xlsxwriter and csv. This pins the contract so they do not creep
/// back in unnoticed.
#[test]
fn only_json_is_accepted_and_the_error_says_so() {
    let path = tmp_path("cases.xlsx");
    std::fs::write(&path, b"not really a workbook").unwrap();
    let err = parse_file(&path).unwrap_err();
    // It echoes the extension it rejected, which is useful; what it must
    // not do is still OFFER the formats that no longer exist.
    assert!(err.contains("Use .json"), "got: {err}");
    assert!(!err.contains("Use .xlsx"), "the error still offers xlsx: {err}");
    assert!(!err.contains(".csv"), "the error still offers csv: {err}");
    let _ = std::fs::remove_file(&path);

    let csv = tmp_path("cases.csv");
    std::fs::write(&csv, b"TestCaseName,StepNumber,StepAction\na,1,b").unwrap();
    assert!(parse_file(&csv).is_err(), "csv is no longer an import format");
    let _ = std::fs::remove_file(&csv);
}

/// An id that is not a work item id must NEVER become one. `as i32`
/// saturates, so "99999999999" used to arrive as 2147483647 and "12.7" as
/// 12 - both silently retargeting the update at a real work item nobody
/// asked for. Refusing means the case is created new, which is the
/// recoverable half of being wrong.
#[test]
fn an_id_out_of_range_or_fractional_is_refused_not_rounded() {
    let parse = |id: &str| {
        let path = tmp_path(&format!("id-{}.json", id.replace(['.', '-'], "_")));
        std::fs::write(
            &path,
            format!(
                r#"[{{"id": "{id}", "title": "Retarget me", "steps": [{{"action":"a","expected":"b"}}]}}]"#
            ),
        )
        .unwrap();
        let out = parse_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        (out.cases, out.warnings)
    };

    for bad in ["99999999999", "2147483648", "12.7", "-5", "0", "1e40", "abc"] {
        let (cases, warnings) = parse(bad);
        assert_eq!(cases.len(), 1, "the case itself must survive: {bad}");
        assert_eq!(
            cases[0].update_id, None,
            "id '{bad}' was accepted as a work item to update"
        );
        assert!(
            warnings.iter().any(|w| w.contains(bad)),
            "id '{bad}' was dropped without a warning; got {warnings:?}"
        );
    }

    // The tolerated shape - an integral id a JSON writer rendered as a
    // float - still works, and so does a plain one.
    for (good, want) in [("123.0", 123), ("123", 123), ("2147483647", i32::MAX)] {
        let (cases, _) = parse(good);
        assert_eq!(cases[0].update_id, Some(want), "id '{good}' was refused");
    }
}

/// The JSON importer's three warnings about a case it still imports: a
/// title Azure DevOps will reject, a comma in tags, and an automation
/// status that is not one of the valid two (the case gets "Not Automated").
#[test]
fn the_importer_warns_about_a_long_title_a_comma_in_tags_and_a_bad_automation_status() {
    use v2_lib::import_parser::parse_json_text;
    use v2_lib::model::MAX_TITLE_LEN;
    let steps = r#""steps": [{"action":"a","expected":"b"}]"#;
    let parse = |case: String| parse_json_text(&format!("[{case}]")).unwrap();

    let long = "t".repeat(MAX_TITLE_LEN + 1);
    let out = parse(format!(r#"{{"title": "{long}", {steps}}}"#));
    assert_eq!(out.cases.len(), 1, "the case is still imported");
    assert!(
        out.warnings.iter().any(|w| w.contains(&format!("has a title longer than {MAX_TITLE_LEN} characters"))),
        "{:?}",
        out.warnings
    );
    let at_limit = parse(format!(r#"{{"title": "{}", {steps}}}"#, "t".repeat(MAX_TITLE_LEN)));
    assert!(at_limit.warnings.is_empty(), "{:?}", at_limit.warnings);

    let out = parse(format!(r#"{{"title": "Tagged", "tags": "smoke, login", {steps}}}"#));
    assert_eq!(out.cases.len(), 1);
    assert!(
        out.warnings.iter().any(|w| w.contains("('Tagged'): Tags contain a comma; separate tags with semicolons")),
        "{:?}",
        out.warnings
    );
    let semicolons = parse(format!(r#"{{"title": "Tagged", "tags": ["smoke", "login"], {steps}}}"#));
    assert!(semicolons.warnings.is_empty(), "{:?}", semicolons.warnings);

    let out = parse(format!(r#"{{"title": "Auto", "automation_status": "Automated", {steps}}}"#));
    assert_eq!(out.cases[0].automation_status, "Not Automated");
    assert!(
        out.warnings
            .iter()
            .any(|w| w.contains("('Auto'): AutomationStatus 'Automated' is invalid. Defaulting to 'Not Automated'. Valid values: Not Automated, Planned")),
        "{:?}",
        out.warnings
    );
    let planned = parse(format!(r#"{{"title": "Auto", "automation_status": "Planned", {steps}}}"#));
    assert_eq!(planned.cases[0].automation_status, "Planned");
    assert!(planned.warnings.is_empty(), "{:?}", planned.warnings);
}

/// A step keeps its line breaks: step text is Markdown, and Azure DevOps
/// holds a step's lines as `<BR/>` - a query on its own lines, a list.
/// They used to be folded onto one line here, with a warning, when a step
/// could hold only one line. Now they are kept, every flavour as `\n`,
/// and nothing is said - there is nothing to warn about.
#[test]
fn a_step_that_spans_lines_keeps_its_lines_without_a_warning() {
    let path = tmp_path("wrapped-steps.json");
    let json = serde_json::json!([{
        "title": "Multi-line draft",
        "steps": [
            { "action": "Open Settings\nthen the Payments tab", "expected": "The tab opens" },
            { "action": "Save", "expected": "A toast appears:\r\n  'Saved'" },
            { "action": "Run the following query.\n```sql\nSELECT 1\nFROM t\n```", "expected": "It closes" }
        ]
    }]);
    std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    let _ = std::fs::remove_file(&path);

    assert_eq!(cases[0].steps[0].action, "Open Settings\nthen the Payments tab");
    assert_eq!(cases[0].steps[1].expected, "A toast appears:\n  'Saved'");
    assert_eq!(cases[0].steps[2].action, "Run the following query.\n```sql\nSELECT 1\nFROM t\n```");
    assert_eq!(cases[0].steps[2].expected, "It closes");
    assert!(warnings.iter().all(|w| !w.contains("line breaks") && !w.contains("several lines")), "got {warnings:?}");

    // The review page still shows each step, lines and all.
    let page = tmp_path("wrapped-steps.html");
    export_queue_to_html(&cases, &page, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&page).unwrap();
    let _ = std::fs::remove_file(&page);
    assert!(html.contains("Open Settings") && html.contains("then the Payments tab"), "steps shown");
    assert!(html.contains("SELECT 1"), "the query shown");
}

/// Findings render under their case in a block of their own, kind first,
/// detail as markdown with raw HTML dropped; a case without any shows
/// nothing extra.
#[test]
fn a_cases_findings_render_in_their_own_block() {
    let mut with = TestCase {
        title: "Cut-off closes the order".into(),
        steps: vec![Step { action: "Open".into(), expected: "Shown".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    };
    with.findings = vec![
        v2_lib::model::CaseFinding { kind: "spec".into(), subject: "Orders.md 7.7".into(), title: "AC-3 contradicts the table".into(), detail: "Table says **closed**. <img src=x onerror=alert(1)>".into() },
        v2_lib::model::CaseFinding { kind: "test_case".into(), subject: String::new(), title: "Step 3 expects a toast".into(), detail: String::new() },
    ];
    let without = TestCase {
        title: "Plain".into(),
        steps: vec![Step { action: "Open".into(), expected: "Shown".into(), shared: None, attachments: vec![] }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    };
    let path = tmp_path("findings-page.html");
    export_queue_to_html(&[with, without], &path, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert_eq!(html.matches("<details class='findings'").count(), 1, "one block, on the one case that has findings");
    let block = html.split("<details class='findings'").nth(1).unwrap().split("</details>").next().unwrap();
    assert!(block.contains("Findings (2)"), "{block}");
    assert!(block.contains("Spec") && block.contains("Orders.md 7.7") && block.contains("AC-3 contradicts the table"), "{block}");
    assert!(block.contains("<strong>closed</strong>"), "detail is markdown: {block}");
    assert!(!block.contains("<img") && !block.contains("onerror"), "raw HTML never reaches the page: {block}");
    assert!(block.contains("Test case") && block.contains("Step 3 expects a toast"), "{block}");
}

/// The alias list, so a file an author typed by hand still lands: an
/// assistant told to add a "section" writes the word it was given.
#[test]
fn area_is_read_under_its_aliases_and_trimmed() {
    let path = tmp_path("area-aliases.json");
    std::fs::write(
        &path,
        r#"{"test_cases":[
            {"title":"A","steps":[{"action":"do","expected":""}],"area":"  Page / Section  "},
            {"title":"B","steps":[{"action":"do","expected":""}],"section":"Page/Other"},
            {"title":"C","steps":[{"action":"do","expected":""}],"group":"Page"},
            {"title":"D","steps":[{"action":"do","expected":""}]}
        ]}"#,
    )
    .unwrap();
    let parsed = parse_file(&path).unwrap();
    let (cases, warnings) = (parsed.cases, parsed.warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(cases[0].area, "Page / Section");
    assert_eq!(cases[1].area, "Page/Other");
    assert_eq!(cases[2].area, "Page");
    assert_eq!(cases[3].area, "");
}

/// "View as Tree" is offered only when the app wrote a Test map beside the
/// page - which it does only for a set with at least one area. The plain
/// export never has one; the page export links to whatever name it is given.
#[test]
fn the_review_page_links_to_the_tree_only_when_given_one() {
    use v2_lib::import_parser::export_queue_page;
    let queue = vec![TestCase {
        title: "T".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        area: "Reports".into(),
        ..Default::default()
    }];
    let dir = std::env::temp_dir().join("tcm-v2-tree-link-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}-with.html", std::process::id())).to_string_lossy().to_string();
    export_queue_page(&queue, &path, "", None, &Default::default(), Some("test-map-1.html"), &[]).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(
        html.contains("<a id='tc-tree' href='test-map-1.html'>View as Tree</a>"),
        "{html}"
    );
    let bar = search_bar(&html);
    assert!(bar.contains("id='tc-tree'"), "the link belongs in the sticky bar: {bar}");

    let path2 = dir.join(format!("{}-without.html", std::process::id())).to_string_lossy().to_string();
    export_queue_to_html(&queue, &path2, "", None, &Default::default()).unwrap();
    let plain = std::fs::read_to_string(&path2).unwrap();
    assert!(!plain.contains("id='tc-tree'"), "no map written, so no button: {plain}");
}

/// The spec pane: one tab per document beside the cases, only when there
/// are documents; an error doc shows its message in its tab; the sticky
/// bar offers a Hide/Show chip.
#[test]
fn the_review_page_shows_a_spec_pane_only_when_given_documents() {
    use v2_lib::import_parser::{export_queue_page, DraftFile};
    use v2_lib::spec_pane::SpecDoc;
    let queue = vec![TestCase {
        title: "T".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        reviewer_notes: "Spec: Step13-CalculationEngine.md 5.8 Display Rules\n\n> \"shown\"".into(),
        ..Default::default()
    }];
    let docs = vec![
        SpecDoc { title: "Calculation Engine".into(), kind: "file".into(), source: "C:/o'brien/Rules.md".into(), html: "<h2>5.8 Display Rules</h2><p>Shown.</p>".into(), error: None },
        SpecDoc { title: "Engine".into(), kind: "wiki".into(), source: "https://dev.azure.com/o/p/_wiki/wikis/p.wiki/12/Engine".into(), html: String::new(), error: Some("Could not fetch this wiki page: not signed in.".into()) },
    ];
    let dir = std::env::temp_dir().join("tcm-v2-spec-pane-page-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}-with.html", std::process::id())).to_string_lossy().to_string();
    export_queue_page(&queue, &path, "", None, &Default::default(), None, &docs).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<div class='shell with-specs'>"), "{html}");
    assert!(html.contains("<section class='specs' id='tc-specs'"), "{html}");
    assert!(html.contains("<button type='button' class='spec-tab' data-spec='0'>Calculation Engine</button>"), "{html}");
    assert!(html.contains("<button type='button' class='spec-tab' data-spec='1'>Engine <span class='spec-kind'>wiki</span></button>"), "{html}");
    assert!(html.contains("<article class='spec-doc' data-spec='0'"), "{html}");
    assert!(html.contains("<h2>5.8 Display Rules</h2>"), "the rendered document is inside: {html}");
    assert!(html.contains("overscroll-behavior: contain"), "{html}");
    assert!(html.contains("<p class='spec-error'>Could not fetch this wiki page: not signed in.</p>"), "{html}");
    assert!(html.contains("<a class='spec-open' href='https://dev.azure.com/o/p/_wiki/wikis/p.wiki/12/Engine' target='_blank' rel='noopener noreferrer'>Open in Azure DevOps</a>"), "{html}");
    // A source with a single quote must not break out of the attribute.
    assert!(html.contains("title='C:/o&#39;brien/Rules.md'"), "{html}");
    assert!(!html.contains("title='C:/o'brien/Rules.md'"), "a raw quote would close the attribute early: {html}");
    let bar = search_bar(&html);
    assert!(bar.contains("<button id='tc-spec' type='button' aria-pressed='false'>Hide spec</button>"), "{bar}");
    // The pane's own data block, for the script (titles and sources only).
    assert!(html.contains("<script type='application/json' id='tc-specs-data'>"), "{html}");
    assert!(html.contains("root.tcmSpecs = {"), "the pane script is embedded: {html}");
    let _ = DraftFile { path: "x".into(), label: "x".into(), comment: String::new(), specs: vec!["a.md".into()] };

    let path2 = dir.join(format!("{}-without.html", std::process::id())).to_string_lossy().to_string();
    export_queue_page(&queue, &path2, "", None, &Default::default(), None, &[]).unwrap();
    let plain = std::fs::read_to_string(&path2).unwrap();
    assert!(!plain.contains("id='tc-specs'"), "{plain}");
    assert!(!plain.contains("id='tc-spec'"), "{plain}");
    assert!(!plain.contains("class='shell with-specs'"), "{plain}");
}

/// With both a file's general comments AND specs, hiding the pane must not
/// collapse the side column out from under the general comments - so the
/// shell carries `has-files` alongside `with-specs`.
#[test]
fn the_shell_carries_has_files_when_a_draft_file_sits_beside_the_spec_pane() {
    use v2_lib::import_parser::{export_queue_page, CommentCtx, DraftFile, DraftNoteCtx};
    use v2_lib::spec_pane::SpecDoc;
    let queue = vec![TestCase {
        title: "T".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        ..Default::default()
    }];
    let files = vec![DraftFile {
        path: "C:/work/login.json".into(),
        label: "login.json".into(),
        comment: "Spec 3.2 is ambiguous".into(),
        specs: vec!["Step13.md".into()],
    }];
    let ctx = DraftNoteCtx { port: 4711, token: "secret".into(), owners: vec![String::new()], keys: vec![], pbi_id: 42, files };
    let docs = vec![SpecDoc {
        title: "Step13".into(),
        kind: "file".into(),
        source: "C:/work/Step13.md".into(),
        html: "<p>Body.</p>".into(),
        error: None,
    }];
    let dir = std::env::temp_dir().join("tcm-v2-spec-pane-has-files-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}.html", std::process::id())).to_string_lossy().to_string();
    export_queue_page(&queue, &path, "", Some(CommentCtx::Draft(&ctx)), &Default::default(), None, &docs).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<div class='shell with-specs has-files'>"), "{html}");
}

/// A page with everything on it carried four chips beside the search box,
/// and only one of them is used at a time. They fold into one Options menu -
/// a native disclosure, so it opens with no script - and each keeps the id
/// and the label it had, because the page's own script addresses them by id.
#[test]
fn the_review_page_folds_its_controls_into_one_menu() {
    use v2_lib::import_parser::{export_queue_page, CommentCtx, DraftNoteCtx, NoteCtx};
    use v2_lib::model::CaseFinding;
    use v2_lib::spec_pane::SpecDoc;
    let queue = vec![TestCase {
        title: "Login".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        area: "Reports".into(),
        reviewer_notes: "Spec: Rules.md 1.1".into(),
        findings: vec![CaseFinding {
            kind: "spec".into(),
            title: "The spec does not say".into(),
            ..Default::default()
        }],
        update_id: Some(157_957),
        ..Default::default()
    }];
    let docs = vec![SpecDoc {
        title: "Rules".into(),
        kind: "file".into(),
        source: "C:/work/Rules.md".into(),
        html: "<p>Body.</p>".into(),
        error: None,
    }];
    let ctx = NoteCtx {
        port: 4711,
        token: "secret".into(),
        org: "acme".into(),
        notes: HashMap::new(),
    };
    let path = tmp_path("options-menu.html");
    export_queue_page(
        &queue,
        &path,
        "PBI #42",
        Some(CommentCtx::Ado(&ctx)),
        &Default::default(),
        Some("test-map-1.html"),
        &docs,
    )
    .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    let bar = html.split("<div class='searchbar'>").nth(1).expect("search bar");
    assert!(
        bar.contains("<details class='tc-menu'><summary>Options</summary>"),
        "one menu in the sticky bar: {bar}"
    );
    // INSIDE it - a control left behind in the bar is the crowding this
    // change exists to undo.
    let menu = bar
        .split("<details class='tc-menu'>")
        .nth(1)
        .unwrap()
        .split("</details>")
        .next()
        .unwrap();
    for id in ["tc-notes", "tc-findings", "tc-tree", "tc-spec"] {
        assert!(menu.contains(&format!("id='{id}'")), "{id} belongs in the menu: {menu}");
    }
    // Each one unchanged, because the page's script finds them by id and
    // reads their labels back out.
    assert!(menu.contains("<button id='tc-notes' type='button' aria-pressed='false'>Hide reviewer notes</button>"), "{menu}");
    assert!(menu.contains("<a id='tc-tree' href='test-map-1.html'>View as Tree</a>"), "{menu}");

    // Which review this is, for the reader's bookmark. These pages all sit
    // in one temp directory and open over file://, where every document
    // shares one storage area - the scope is what keeps two reviews apart.
    assert!(html.contains("<body data-scope='pbi-42'>"), "{html}");

    // A draft has no work item id to key by, so it is keyed by the file
    // behind it instead.
    let draft = DraftNoteCtx {
        port: 4711,
        token: "secret".into(),
        owners: vec![String::new()],
        keys: vec![],
        pbi_id: 42,
        files: vec![],
    };
    let path2 = tmp_path("options-menu-draft.html");
    export_queue_page(
        &queue,
        &path2,
        "PBI #42",
        Some(CommentCtx::Draft(&draft)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let draft_html = std::fs::read_to_string(&path2).unwrap();
    assert!(draft_html.contains("<body data-scope='draft-"), "{draft_html}");
}

/// Pulls the `data-scope` attribute's value out of a rendered page, for
/// the two scope tests below that need to compare it across renders.
fn scope_of(html: &str) -> String {
    let start = html.find("data-scope='").expect("data-scope attribute") + "data-scope='".len();
    let rest = &html[start..];
    rest[..rest.find('\'').expect("closing quote")].to_string()
}

/// A subtitle that is not exactly `PBI #<digits>` - an export's own label,
/// or a suite name - has no id in it to key the reader's bookmark by, so
/// the scope falls back to hashing the subtitle itself instead. That hash
/// still has to be stable for the same title and distinct for a different
/// one, or the fallback would be worse than no scope at all.
#[test]
fn pbi_scope_hashes_a_subtitle_that_is_not_a_pbi_number() {
    use v2_lib::import_parser::{export_queue_page, CommentCtx, NoteCtx};
    let queue = vec![TestCase {
        title: "Login".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        update_id: Some(1),
        ..Default::default()
    }];
    let ctx = NoteCtx { port: 4711, token: "secret".into(), org: "acme".into(), notes: HashMap::new() };

    let path_a = tmp_path("scope-pbi-fallback-a.html");
    export_queue_page(
        &queue,
        &path_a,
        "Team Suite Export",
        Some(CommentCtx::Ado(&ctx)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_a = scope_of(&std::fs::read_to_string(&path_a).unwrap());

    let path_b = tmp_path("scope-pbi-fallback-b.html");
    export_queue_page(
        &queue,
        &path_b,
        "Team Suite Export",
        Some(CommentCtx::Ado(&ctx)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_b = scope_of(&std::fs::read_to_string(&path_b).unwrap());

    let path_c = tmp_path("scope-pbi-fallback-c.html");
    export_queue_page(
        &queue,
        &path_c,
        "A Different Title",
        Some(CommentCtx::Ado(&ctx)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_c = scope_of(&std::fs::read_to_string(&path_c).unwrap());

    assert!(
        scope_a.starts_with("pbi-") && scope_a.len() == "pbi-".len() + 8,
        "still `pbi-` prefixed, with an 8-hex-digit hash: {scope_a}"
    );
    assert_eq!(scope_a, scope_b, "the same non-numeric subtitle must hash the same way every render");
    assert_ne!(scope_a, scope_c, "a different subtitle must not collide");
}

/// A draft imported from files is keyed by the file(s) behind it, not by
/// the page's own path - so re-exporting the same import keeps its
/// bookmark, and a different import's page gets one of its own.
#[test]
fn draft_scope_from_files_is_stable_and_distinct() {
    use v2_lib::import_parser::{export_queue_page, CommentCtx, DraftFile, DraftNoteCtx};
    let queue = vec![TestCase {
        title: "Login".into(),
        steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
        ..Default::default()
    }];
    let file = |path: &str, comment: &str| DraftFile {
        path: path.into(),
        label: path.into(),
        comment: comment.into(),
        specs: vec![],
    };

    let draft_1 = DraftNoteCtx {
        port: 4711,
        token: "secret".into(),
        owners: vec![String::new()],
        keys: vec![],
        pbi_id: 42,
        files: vec![file("C:/work/cases-1.json", "")],
    };
    let path_a = tmp_path("scope-draft-files-a.html");
    export_queue_page(
        &queue,
        &path_a,
        "PBI #42",
        Some(CommentCtx::Draft(&draft_1)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_a = scope_of(&std::fs::read_to_string(&path_a).unwrap());

    // The same file behind the draft, but with an unrelated field (the
    // whole-set comment) changed - the scope must not move, or the
    // bookmark would be lost on every re-export.
    let draft_1_again = DraftNoteCtx {
        port: 4711,
        token: "secret".into(),
        owners: vec![String::new()],
        keys: vec![],
        pbi_id: 42,
        files: vec![file("C:/work/cases-1.json", "a comment added after the fact")],
    };
    let path_b = tmp_path("scope-draft-files-b.html");
    export_queue_page(
        &queue,
        &path_b,
        "PBI #42",
        Some(CommentCtx::Draft(&draft_1_again)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_b = scope_of(&std::fs::read_to_string(&path_b).unwrap());

    // A different file behind the draft must land on a different scope.
    let draft_2 = DraftNoteCtx {
        port: 4711,
        token: "secret".into(),
        owners: vec![String::new()],
        keys: vec![],
        pbi_id: 42,
        files: vec![file("C:/work/cases-2.json", "")],
    };
    let path_c = tmp_path("scope-draft-files-c.html");
    export_queue_page(
        &queue,
        &path_c,
        "PBI #42",
        Some(CommentCtx::Draft(&draft_2)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let scope_c = scope_of(&std::fs::read_to_string(&path_c).unwrap());

    assert!(
        scope_a.starts_with("draft-") && scope_a.len() == "draft-".len() + 8,
        "still `draft-` prefixed, with an 8-hex-digit hash: {scope_a}"
    );
    assert_eq!(scope_a, scope_b, "the same file(s) behind the draft must keep the same scope across renders");
    assert_ne!(scope_a, scope_c, "a different file behind the draft must not collide");
}

/// The bookmark points at a case, so every case needs an identity that
/// survives a re-render: the work item id where there is one, and otherwise
/// the slot the case's own comment box is addressed by.
#[test]
fn every_case_carries_its_key() {
    use v2_lib::import_parser::{export_queue_page, CommentCtx, DraftNoteCtx};
    let queue = vec![
        TestCase {
            title: "Draft, no id yet".into(),
            steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
            ..Default::default()
        },
        TestCase {
            title: "An existing work item".into(),
            steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
            update_id: Some(157_957),
            ..Default::default()
        },
    ];
    let ctx = DraftNoteCtx {
        port: 4711,
        token: "secret".into(),
        owners: vec![String::new(), String::new()],
        keys: vec![],
        pbi_id: 42,
        files: vec![],
    };
    let path = tmp_path("case-keys.html");
    export_queue_page(
        &queue,
        &path,
        "PBI #42",
        Some(CommentCtx::Draft(&ctx)),
        &Default::default(),
        None,
        &[],
    )
    .unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<div class='case' data-key='d0'>"), "{html}");
    assert!(html.contains("<div class='case' data-key='157957'>"), "{html}");
    // The same identity the comment box uses, so the two cannot drift.
    assert!(html.contains("data-case='0'"), "{html}");
}

/// Where the review stopped: a mark on each case heading and one Go to
/// bookmark in the sticky bar. The bar's button starts hidden - a button
/// that scrolls nowhere is just another thing to read.
#[test]
fn each_case_has_a_bookmark_button_and_the_bar_a_go_to() {
    let queue = vec![
        TestCase {
            title: "One".into(),
            steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
            ..Default::default()
        },
        TestCase {
            title: "Two".into(),
            steps: vec![Step { action: "a".into(), expected: "b".into(), shared: None, attachments: vec![] }],
            ..Default::default()
        },
    ];
    let path = tmp_path("bookmarks.html");
    export_queue_to_html(&queue, &path, "PBI #42", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    assert_eq!(html.matches("class='tc-mark'").count(), 2, "one mark per case: {html}");
    assert_eq!(html.matches("id='tc-goto'").count(), 1, "one Go to bookmark: {html}");
    let bar = html.split("<div class='searchbar'>").nth(1).expect("search bar");
    assert!(bar.contains("id='tc-goto'"), "it belongs in the sticky bar: {bar}");
    assert!(
        html.contains("title='Bookmark: where the review stopped'"),
        "the mark says what it is: {html}"
    );
    assert!(html.contains("class='tc-mark' aria-pressed='false'"), "{html}");
    // The marked case is readable at a glance from the left border, not
    // only from the mark itself.
    assert!(html.contains(".case.marked"), "the stylesheet paints the marked case: {html}");
}

#[test]
fn the_tree_link_is_attribute_escaped() {
    use v2_lib::import_parser::export_queue_page;
    let queue = vec![TestCase { title: "T".into(), area: "Reports".into(), ..Default::default() }];
    let dir = std::env::temp_dir().join("tcm-v2-tree-link-escape-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}.html", std::process::id())).to_string_lossy().to_string();
    export_queue_page(&queue, &path, "", None, &Default::default(), Some("x' onclick='y"), &[]).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("href='x&#39; onclick=&#39;y'"), "{html}");
}

/// A Shared Steps reference survives export and re-import as `"shared": N`
/// and nothing else - no action or expected to tempt anyone to edit it.
#[test]
fn a_shared_step_reference_round_trips_through_json() {
    let queue = vec![TestCase {
        title: "Uses the shared login".into(),
        steps: vec![
            Step { action: "Open".into(), expected: "Shown".into(), shared: None, attachments: vec![] },
            Step { shared: Some(812), ..Default::default() },
        ],
        automation_status: "Planned".into(),
        update_id: Some(77),
        ..Default::default()
    }];
    let path = tmp_path("shared.json");
    export_queue_to_json(&queue, &path).unwrap();
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["test_cases"][0]["steps"][1], serde_json::json!({ "shared": 812 }));
    assert!(doc["test_cases"][0]["steps"][0].get("shared").is_none());

    let parsed = parse_file(&path).unwrap();
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(parsed.cases[0].steps, queue[0].steps);
}

/// A case made only of Shared Steps is a real case, not "no steps".
#[test]
fn a_case_of_only_shared_steps_is_kept() {
    let path = tmp_path("shared-only.json");
    std::fs::write(
        &path,
        serde_json::json!({ "test_cases": [{ "title": "Only shared", "steps": [{ "shared": 812 }] }] }).to_string(),
    )
    .unwrap();
    let parsed = parse_file(&path).unwrap();
    assert_eq!(parsed.cases.len(), 1, "{:?}", parsed.warnings);
    assert_eq!(parsed.cases[0].steps[0].shared, Some(812));
}

#[test]
fn a_bad_shared_reference_is_skipped_with_a_warning() {
    let path = tmp_path("shared-bad.json");
    std::fs::write(
        &path,
        serde_json::json!({ "test_cases": [{
            "title": "T",
            "automation_status": "Planned",
            "steps": [
                { "action": "Open", "expected": "" },
                { "shared": 0 },
                { "shared": "abc" },
                { "shared": "905", "action": "ignored text" }
            ]
        }] })
        .to_string(),
    )
    .unwrap();
    let parsed = parse_file(&path).unwrap();
    let steps = &parsed.cases[0].steps;
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_eq!(steps[1].shared, Some(905));
    assert_eq!(steps[1].action, "");
    let all = parsed.warnings.join(" | ");
    assert!(all.contains("step 2") && all.contains("step 3") && all.contains("Shared Steps work item"), "{all}");
    assert!(all.contains("step 4") && all.contains("ignored"), "{all}");
}

/// PowerShell 5.1's `Set-Content -Encoding utf8` writes a BOM. The importer
/// always tolerated it; every reader of a draft now goes through the same door.
#[test]
fn a_bom_is_stripped_by_the_one_draft_reader() {
    use v2_lib::import_parser::{read_json_text, strip_bom};
    assert_eq!(strip_bom("\u{feff}{}"), "{}");
    assert_eq!(strip_bom("{}"), "{}");
    let path = tmp_path("bom-read.json");
    std::fs::write(&path, "\u{feff}{\"test_cases\":[]}").unwrap();
    assert_eq!(read_json_text(std::path::Path::new(&path)).unwrap(), "{\"test_cases\":[]}");
    let missing = tmp_path("no-such-draft.json");
    assert!(read_json_text(std::path::Path::new(&missing))
        .unwrap_err()
        .contains("could not read the file"));
}

/// A bulk edit into a BOM'd draft used to fall back to a fresh document and
/// silently drop `specs`, `comments` and every key the app does not own.
#[test]
fn a_bulk_edit_into_a_bom_file_keeps_its_specs_and_comments() {
    let original = format!(
        "\u{feff}{}",
        serde_json::json!({
            "specs": ["Spec.md"],
            "comments": "whole-set note",
            "owner_key": 1,
            "test_cases": [{ "title": "A", "steps": [{ "action": "x", "expected": "" }] }]
        })
    );
    let edited = vec![TestCase {
        title: "A renamed".into(),
        steps: vec![Step { action: "x".into(), expected: String::new(), ..Default::default() }],
        automation_status: "Not Automated".into(),
        ..Default::default()
    }];
    let out = v2_lib::import_parser::merge_cases_into_draft(&original, &edited).unwrap();
    assert!(!out.starts_with('\u{feff}'), "a rewrite must not carry a BOM");
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["specs"], serde_json::json!(["Spec.md"]), "{out}");
    assert_eq!(doc["comments"], "whole-set note");
    assert_eq!(doc["owner_key"], 1);
    assert_eq!(doc["test_cases"][0]["title"], "A renamed");
}

/// Case text is Markdown inside TCM, so the review page shows it formatted
/// (in the dialect of case_markdown.rs) and keeps the Markdown itself on the
/// element for the page's own search to read.
#[test]
fn the_review_page_shows_case_text_formatted_and_keeps_its_markdown() {
    let queue = vec![TestCase {
        title: "Save a record".into(),
        steps: vec![
            Step {
                action: "Click **Save**\nthen run:\n```sql\nSELECT COUNT(*) FROM t\n```".into(),
                expected: "It says <cycleId> & is *saved*".into(),
                shared: None,
                attachments: vec![],
            },
            Step { action: "<img src=x onerror=alert(1)>".into(), expected: String::new(), shared: None, attachments: vec![] },
        ],
        tags: String::new(),
        automation_status: String::new(),
        module_value: String::new(),
        preconditions: "- a user\n- the **admin** role".into(),
        update_id: None,
        priority: None,
        comment: String::new(),
        reviewer_notes: String::new(),
        area: String::new(),
        spec_order: None,
        tester_order: None,
        findings: vec![],
        source: Default::default(),
        removed_attachments: vec![],
    }];
    let path = tmp_path("case-markdown.html");
    v2_lib::import_parser::export_queue_to_html(&queue, &path, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();

    // The bold shows, and the fence is code - not the asterisks and backticks.
    assert!(html.contains("Click <strong>Save</strong><br>then run:"), "{html}");
    assert!(html.contains("<pre><code>SELECT COUNT(*) FROM t\n</code></pre>"), "{html}");
    assert!(html.contains("<em>saved</em>"), "{html}");
    assert!(html.contains("<li>the <strong>admin</strong> role</li>"), "{html}");
    // Raw HTML is text, never an element.
    assert!(html.contains("&lt;cycleId&gt;"), "{html}");
    assert!(!html.contains("<img src=x"), "{html}");

    // The Markdown is kept verbatim on the element it renders into, so a
    // search reads what the author wrote and not the rendering's joins.
    assert!(
        html.contains(
            "<td class='action' data-md='Click **Save**\nthen run:\n```sql\nSELECT COUNT(*) FROM t\n```'>"
        ),
        "{html}"
    );
    assert!(html.contains(" data-md='It says &lt;cycleId&gt; &amp; is *saved*'"), "{html}");
    assert!(html.contains(" data-md='- a user\n- the **admin** role'"), "{html}");
    // A step with no expected result keeps an empty cell, as before.
    assert!(html.contains("<td class='expected' data-md=''></td>"), "{html}");
}

#[test]
fn a_case_without_prerequisites_still_says_none() {
    let queue = vec![TestCase {
        title: "Nothing needed".into(),
        steps: vec![],
        tags: String::new(),
        automation_status: String::new(),
        module_value: String::new(),
        preconditions: "  \n ".into(),
        update_id: None,
        priority: None,
        comment: String::new(),
        reviewer_notes: String::new(),
        area: String::new(),
        spec_order: None,
        tester_order: None,
        findings: vec![],
        source: Default::default(),
        removed_attachments: vec![],
    }];
    let path = tmp_path("case-markdown-none.html");
    v2_lib::import_parser::export_queue_to_html(&queue, &path, "", None, &Default::default()).unwrap();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<b>Prerequisites:</b> <span class='none'>None</span>"), "{html}");
}

// ---- step attachments ---------------------------------------------------

/// A file written before step attachments existed loads with none, and
/// exports with no attachment key anywhere.
#[test]
fn old_file_loads_identically() {
    use v2_lib::import_parser::{parse_json_text, queue_to_json_string};
    let text = r#"[{"id": 5, "title": "Old", "steps": [{"action": "Open", "expected": "Shown"}, {"shared": 9}]}]"#;
    let out = parse_json_text(text).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert_eq!(out.cases.len(), 1);
    assert!(out.cases[0].steps.iter().all(|s| s.attachments.is_empty()));
    assert!(out.cases[0].removed_attachments.is_empty());
    let exported = queue_to_json_string(&out.cases).unwrap();
    assert!(!exported.contains("attachments"), "{exported}");
}

#[test]
fn path_attachment_and_bad_entries() {
    use v2_lib::import_parser::parse_json_text;
    let dir = std::env::temp_dir().join("tcm-v2-import-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("shot.png");
    std::fs::write(&file, b"x").unwrap();
    let path = file.to_string_lossy().to_string();
    let text = serde_json::json!([{
        "title": "With files",
        "steps": [
            {"action": "Open", "expected": "Shown", "attachments": [
                {"path": path},
                {},
                {"id": "11111111-aaaa", "name": "kept.docx", "size": 12, "comment": "note"},
                {"path": r"\\server\share\x.png"}
            ]},
            {"shared": 7, "attachments": [{"path": path}]},
        ],
        "remove_attachments": ["22222222-bbbb"],
    }])
    .to_string();
    let out = parse_json_text(&text).unwrap();
    assert_eq!(out.cases.len(), 1);
    let c = &out.cases[0];
    let a = &c.steps[0].attachments;
    assert_eq!(a.len(), 3, "{a:?}");
    assert_eq!(a[0].path.as_deref(), Some(path.as_str()));
    assert_eq!(a[0].name, "shot.png", "name comes from the file name");
    assert_eq!(a[1].id.as_deref(), Some("11111111-aaaa"));
    assert_eq!((a[1].name.as_str(), a[1].size, a[1].comment.as_str()), ("kept.docx", Some(12), "note"));
    assert_eq!(a[2].name, "x.png", "a non-local path is kept so validate can say so");
    assert!(c.steps[1].attachments.is_empty(), "never on a shared step");
    assert_eq!(c.removed_attachments, vec!["22222222-bbbb".to_string()]);
    let w = out.warnings.join("\n");
    assert!(w.contains("step 1") && w.contains("attachment 2") && w.contains("neither"), "{w}");
    assert!(w.contains("step 1") && w.contains("attachment 4") && w.contains("local"), "{w}");
    assert!(w.contains("step 2") && w.contains("shared"), "{w}");
}

#[test]
fn export_round_trip_keeps_attachments() {
    use v2_lib::import_parser::{parse_json_text, queue_to_json_string};
    use v2_lib::step_attachments::StepAttachment;
    let queue = vec![TestCase {
        title: "Round trip".into(),
        steps: vec![
            Step {
                action: "Open".into(),
                expected: "Shown".into(),
                shared: None,
                attachments: vec![
                    StepAttachment { path: Some(r"C:\shots\login.png".into()), name: "login.png".into(), ..Default::default() },
                    StepAttachment {
                        id: Some("33333333-cccc".into()),
                        name: "old.docx".into(),
                        size: Some(40),
                        comment: "hi".into(),
                        ..Default::default()
                    },
                ],
            },
            Step { action: "Next".into(), expected: "".into(), shared: None, attachments: vec![] },
        ],
        update_id: Some(3),
        removed_attachments: vec!["44444444-dddd".into()],
        ..Default::default()
    }];
    let text = queue_to_json_string(&queue).unwrap();
    let back = parse_json_text(&text).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.cases[0].steps, queue[0].steps);
    assert_eq!(back.cases[0].removed_attachments, queue[0].removed_attachments);
    assert!(!text.contains("\"attachments\": []"), "empty lists are not written: {text}");
}

/// Patching a draft in place writes a changed attachment list and removals,
/// and leaves a step whose list did not change exactly as written.
#[test]
fn draft_write_back_carries_attachment_changes() {
    use v2_lib::import_parser::{merge_cases_into_draft, parse_json_text};
    use v2_lib::step_attachments::StepAttachment;
    let old = r#"[{"id": 5, "title": "T", "steps": [{"action": "A", "expected": "B", "attachments": [{"id": "g1", "name": "a.png"}]}, {"step": "C", "result": "D"}]}]"#;
    let mut cases = parse_json_text(old).unwrap().cases;
    cases[0].steps[0].attachments.clear();
    cases[0].removed_attachments = vec!["g1".into()];
    cases[0].steps[1].attachments.push(StepAttachment { path: Some(r"C:\x\n.png".into()), name: "n.png".into(), ..Default::default() });
    let out = merge_cases_into_draft(old, &cases).unwrap();
    let back = parse_json_text(&out).unwrap().cases;
    assert!(back[0].steps[0].attachments.is_empty());
    assert_eq!(back[0].removed_attachments, vec!["g1".to_string()]);
    assert_eq!(back[0].steps[1].attachments.len(), 1);
    assert!(out.contains("\"step\"") && out.contains("\"result\""), "aliases kept: {out}");
}

/// The first four once updated a work item nobody named (`property_case_files`).
#[test]
fn an_id_is_read_as_digits_never_rounded() {
    let read = |id: &str| {
        let file = serde_json::json!([{ "id": id, "title": "T", "steps": [{ "action": "Go" }] }]).to_string();
        v2_lib::import_parser::parse_json_text(&file).unwrap().cases[0].update_id
    };
    for id in ["1e3", "12.0000000000000000001", "2147483646.99999999", "+7", "12.", ".0", "0", "2147483648"] {
        assert_eq!(read(id), None, "{id}");
    }
    assert_eq!((read("123"), read("123.0"), read("2147483647")), (Some(123), Some(123), Some(i32::MAX)));
}
