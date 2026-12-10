//! `skill_setup` downloading the pictures and files a document links: which links are read, where from,
//! what is saved and how the link is rewritten, and that no link target can reach a file or a path
//! outside `<kind>/attachments/`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use v2_lib::ado::AdoClient;
use v2_lib::skills::workspace::linked::linked_file;
use v2_lib::skills::workspace::load;
use v2_lib::skills::workspace::setup_read::skill_setup_in;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WIKI: &str = "/org/HRM/_apis/wiki/wikis/HRM.wiki/pages";
const ITEMS: &str = "/org/HRM/_apis/git/repositories/r-1/items";
const FEATURE: &str = "/Feature 9 Upload";

/// A wiki with the feature page and a Requirement page holding `docs` (name, text, gitItemPath).
async fn mount(s: &MockServer, docs: &[(&str, &str, Option<&str>)]) {
    let kids: Vec<Value> = docs
        .iter()
        .enumerate()
        .map(|(i, (name, _, git))| {
            let mut n = json!({ "path": format!("{FEATURE}/Requirement/{name}"), "id": 100 + i });
            if let Some(g) = git {
                n["gitItemPath"] = json!(g);
            }
            n
        })
        .collect();
    let tree = json!({ "path": FEATURE, "id": 9, "subPages": [
        { "path": format!("{FEATURE}/Requirement"), "id": 2, "subPages": kids }
    ]});
    Mock::given(method("GET"))
        .and(path(WIKI))
        .and(query_param("recursionLevel", "full"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tree))
        .mount(s)
        .await;
    let mut all = vec![(FEATURE.to_string(), String::new(), 9), (format!("{FEATURE}/Requirement"), String::new(), 2)];
    all.extend(docs.iter().enumerate().map(|(i, (n, t, _))| (format!("{FEATURE}/Requirement/{n}"), t.to_string(), 100 + i as i64)));
    for (p, text, id) in all {
        for with_text in [false, true] {
            let mut body = json!({ "path": p, "id": id });
            if with_text {
                body["content"] = json!(text);
            }
            Mock::given(method("GET"))
                .and(path(WIKI))
                .and(query_param("path", p.as_str()))
                .and(query_param("includeContent", if with_text { "true" } else { "false" }))
                .respond_with(ResponseTemplate::new(200).insert_header("ETag", format!("\"{}\"", text.len())).set_body_json(body))
                .mount(s)
                .await;
        }
    }
    Mock::given(method("GET"))
        .and(path("/org/HRM/_apis/wiki/wikis/HRM.wiki"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"repositoryId": "r-1"})))
        .mount(s)
        .await;
}

async fn item(s: &MockServer, file: &str, bytes: &[u8]) {
    Mock::given(method("GET"))
        .and(path(ITEMS))
        .and(query_param("path", file))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.to_vec()))
        .mount(s)
        .await;
}

async fn setup(s: &MockServer, root: &Path, body: Value) -> (u16, Value) {
    let c = AdoClient::with_base_url("t".into(), s.uri());
    let (code, text) = skill_setup_in(&c, root, "org", "HRM", &body.to_string()).await;
    (code, serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}")))
}

fn first() -> Value {
    json!({ "wiki_page": FEATURE, "wiki": "HRM.wiki" })
}

fn workspace(root: &Path) -> PathBuf {
    root.join("feature-9-upload")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

/// The `path` of every repository item the setup asked for.
async fn item_requests(s: &MockServer) -> Vec<String> {
    s.received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == ITEMS)
        .map(|r| r.url.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.to_string()).unwrap_or_default())
        .collect()
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[tokio::test]
async fn test_setup_downloads_the_pictures_and_files_a_document_links() {
    let s = MockServer::start().await;
    let git = format!("{FEATURE}/Requirement/Upload requirement.md");
    let text = "![Screen](attachments/screen%201.png =400x)\n![Pic](/.attachments/pic.png)\n[Rules](attachments/rules.pdf)\n![Ext](https://example.com/e.png)\n";
    mount(&s, &[("Upload requirement", text, Some(&git))]).await;
    item(&s, &format!("{FEATURE}/Requirement/attachments/screen 1.png"), b"SCREEN").await;
    item(&s, "/.attachments/pic.png", b"PIC").await;
    item(&s, &format!("{FEATURE}/Requirement/attachments/rules.pdf"), b"RULES").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    let ws = workspace(root.path());
    assert_eq!(std::fs::read(ws.join("requirement/attachments/screen 1.png")).unwrap(), b"SCREEN");
    assert_eq!(std::fs::read(ws.join("requirement/attachments/pic.png")).unwrap(), b"PIC");
    assert_eq!(
        std::fs::read_to_string(ws.join("requirement/Upload requirement.md")).unwrap(),
        "![Screen](attachments/screen%201.png =400x)\n![Pic](attachments/pic.png)\n[Rules](attachments/rules.pdf)\n![Ext](https://example.com/e.png)\n"
    );
    let want = [
        "requirement/attachments/pic.png",
        "requirement/attachments/rules.pdf",
        "requirement/attachments/screen 1.png",
    ];
    assert_eq!(strings(&out["attachments"]), want);
    let reg = load(&ws).unwrap().unwrap();
    assert_eq!(reg.inputs[0].attachments, want);
    let notes = strings(&out["notes"]);
    assert!(notes.contains(&format!("1 picture(s) in {FEATURE}/Requirement/Upload requirement are kept outside the wiki and were not downloaded")), "{notes:?}");

    // The rules file is no longer linked: it goes, with the word. The wiki attachment already here is not read again.
    s.reset().await;
    let text = "![Screen](attachments/screen%201.png =400x)\n![Pic](/.attachments/pic.png)\n";
    mount(&s, &[("Upload requirement", text, Some(&git))]).await;
    item(&s, &format!("{FEATURE}/Requirement/attachments/screen 1.png"), b"SCREEN2").await;
    item(&s, "/.attachments/pic.png", b"PIC2").await;
    let (code, out) = setup(&s, root.path(), json!({ "feature": "feature-9-upload" })).await;
    assert_eq!(code, 200, "{out}");
    assert!(!ws.join("requirement/attachments/rules.pdf").exists());
    let notes = strings(&out["notes"]);
    assert!(notes.contains(&"requirement/attachments/rules.pdf is no longer needed and was removed".to_string()), "{notes:?}");
    let asked = item_requests(&s).await;
    assert!(!asked.iter().any(|p| p.contains("pic.png")), "a wiki attachment already here is not read again: {asked:?}");
    assert!(asked.iter().any(|p| p.ends_with("screen 1.png")), "a repository file is read every setup: {asked:?}");
    assert_eq!(std::fs::read(ws.join("requirement/attachments/screen 1.png")).unwrap(), b"SCREEN2");
    assert_eq!(std::fs::read(ws.join("requirement/attachments/pic.png")).unwrap(), b"PIC");
}

#[tokio::test]
async fn test_setup_downloads_files_linked_by_a_path_in_the_wiki_repository() {
    let s = MockServer::start().await;
    let git = format!("{FEATURE}/Requirement/Docs/Upload requirement.md");
    // Limits has no gitItemPath: its file is its link, with dashes for spaces, plus `.md`.
    mount(
        &s,
        &[
            ("Upload requirement", "![d](../shared/diagram.png)\n![t](/images/top.png)\n", Some(&git)),
            ("Limits", "![l](limit.png)\n", None),
        ],
    )
    .await;
    item(&s, &format!("{FEATURE}/Requirement/shared/diagram.png"), b"D").await;
    item(&s, "/images/top.png", b"T").await;
    item(&s, "/Feature-9-Upload/Requirement/limit.png", b"L").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    let ws = workspace(root.path());
    for (name, bytes) in [("diagram.png", b"D"), ("top.png", b"T"), ("limit.png", b"L")] {
        assert_eq!(std::fs::read(ws.join("requirement/attachments").join(name)).unwrap(), bytes, "{name}");
    }
    assert_eq!(
        std::fs::read_to_string(ws.join("requirement/Upload requirement.md")).unwrap(),
        "![d](attachments/diagram.png)\n![t](attachments/top.png)\n"
    );
    assert_eq!(std::fs::read_to_string(ws.join("requirement/Limits.md")).unwrap(), "![l](attachments/limit.png)\n");
}

#[tokio::test]
async fn a_link_that_climbs_out_is_never_fetched_or_written() {
    let s = MockServer::start().await;
    // A page at the top of the repository: any `..` above it leaves the repository.
    let text = "![a](../../x.png) ![b](/../x.png) ![c](a/../../../x.png) ![d](..%2F..%2Fx.png) ![e](..\\..\\x.png) \
                ![f](C:\\x.png) ![g](C:/x.png) ![h](%2e%2e/x.png) ![i](attachments/ok.png)";
    mount(&s, &[("Upload requirement", text, Some("/Doc.md"))]).await;
    item(&s, "/attachments/ok.png", b"OK").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(item_requests(&s).await, ["/attachments/ok.png"], "nothing but the one honest link is read");
    let ws = workspace(root.path());
    let saved: Vec<String> = files_under(&ws.join("requirement/attachments")).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(saved, ["ok.png"]);
    let all: Vec<PathBuf> = files_under(root.path());
    assert!(all.iter().all(|p| p.starts_with(&ws)), "{all:?}");
    assert!(!all.iter().any(|p| p.file_name().unwrap().to_string_lossy().contains("x.png")), "{all:?}");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1, "the workspace's parent holds only the workspace");
    // The links that were not read stay as they were.
    let doc = std::fs::read_to_string(ws.join("requirement/Upload requirement.md")).unwrap();
    assert!(doc.contains("![a](../../x.png)") && doc.contains("![d](..%2F..%2Fx.png)") && doc.contains("![e](..\\..\\x.png)"), "{doc}");
    assert!(doc.contains("![i](attachments/ok.png)"), "{doc}");

    // The same by the function itself.
    for target in ["../../x.png", "/../x.png", "a/../../../x.png", "..%2F..%2Fx.png", "..\\..\\x.png", "C:\\x.png", "C:/x.png", "%2e%2e/x.png"] {
        assert_eq!(linked_file(target, true, "/Doc.md"), None, "{target}");
    }
    assert_eq!(linked_file("/../x.png", true, "/a/b.md"), None);
    assert_eq!(linked_file("a/../../../x.png", true, "/a/b.md"), None);
}

#[tokio::test]
async fn a_link_with_a_percent_2d_name_is_fetched_by_its_real_name() {
    let s = MockServer::start().await;
    let git = format!("{FEATURE}/Requirement/Doc.md");
    mount(&s, &[("Doc", "![m](My%2DFile.png)", Some(&git))]).await;
    item(&s, &format!("{FEATURE}/Requirement/My%2DFile.png"), b"M").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(item_requests(&s).await, [format!("{FEATURE}/Requirement/My%2DFile.png")]);
    let ws = workspace(root.path());
    assert_eq!(std::fs::read(ws.join("requirement/attachments/My%2DFile.png")).unwrap(), b"M");
    assert_eq!(std::fs::read_to_string(ws.join("requirement/Doc.md")).unwrap(), "![m](attachments/My%252DFile.png)");
    assert_eq!(linked_file("My%2DFile.png", true, "/F/Doc.md").as_deref(), Some("/F/My%2DFile.png"));
}

#[tokio::test]
async fn two_links_with_one_name_keep_the_first_and_note_the_second() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![a](/.attachments/Pic.png) ![b](a/pic.png)", Some("/Doc.md"))]).await;
    item(&s, "/.attachments/Pic.png", b"FIRST").await;
    item(&s, "/a/pic.png", b"SECOND").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(item_requests(&s).await, ["/.attachments/Pic.png"]);
    let ws = workspace(root.path());
    assert_eq!(std::fs::read_dir(ws.join("requirement/attachments")).unwrap().count(), 1);
    assert_eq!(std::fs::read(ws.join("requirement/attachments/Pic.png")).unwrap(), b"FIRST");
    assert_eq!(std::fs::read_to_string(ws.join("requirement/Doc.md")).unwrap(), "![a](attachments/Pic.png) ![b](a/pic.png)");
    let notes = strings(&out["notes"]);
    assert!(
        notes.contains(&format!(
            "a/pic.png (another linked file has the same name) is linked in {FEATURE}/Requirement/Doc, but the wiki does not hold it. It was not downloaded"
        )),
        "{notes:?}"
    );
}

#[tokio::test]
async fn a_linked_file_the_wiki_does_not_hold_is_a_note_and_the_link_stays() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![g](/.attachments/gone%201.png)", Some("/Doc.md"))]).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    let ws = workspace(root.path());
    assert_eq!(std::fs::read_to_string(ws.join("requirement/Doc.md")).unwrap(), "![g](/.attachments/gone%201.png)");
    assert_eq!(strings(&out["attachments"]).len(), 0);
    let notes = strings(&out["notes"]);
    assert!(
        notes.contains(&format!("/.attachments/gone 1.png is linked in {FEATURE}/Requirement/Doc, but the wiki does not hold it. It was not downloaded")),
        "{notes:?}"
    );
}

#[tokio::test]
async fn a_linked_file_over_the_cap_is_a_note_and_setup_continues() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![big](/.attachments/big.png)
![ok](/.attachments/ok.png)", Some("/Doc.md"))]).await;
    // One byte over the cap: refused by its length, before any body is read.
    item(&s, "/.attachments/big.png", &vec![0u8; 20 * 1024 * 1024 + 1]).await;
    item(&s, "/.attachments/ok.png", b"OK").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    let ws = workspace(root.path());
    assert_eq!(
        std::fs::read_to_string(ws.join("requirement/Doc.md")).unwrap(),
        "![big](/.attachments/big.png)
![ok](attachments/ok.png)",
        "the big link is left unchanged and the other is saved"
    );
    assert!(!ws.join("requirement/attachments/big.png").exists());
    assert_eq!(std::fs::read(ws.join("requirement/attachments/ok.png")).unwrap(), b"OK");
    assert_eq!(strings(&out["attachments"]), ["requirement/attachments/ok.png"]);
    let notes = strings(&out["notes"]);
    assert!(
        notes.contains(&format!("/.attachments/big.png is linked in {FEATURE}/Requirement/Doc, but it is too large to download. It was not downloaded")),
        "{notes:?}"
    );
}

#[tokio::test]
async fn a_wiki_attachment_with_two_dots_in_its_name_is_downloaded() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![r](/.attachments/report..v2.png)", Some("/Doc.md"))]).await;
    item(&s, "/.attachments/report..v2.png", b"R").await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(std::fs::read(workspace(root.path()).join("requirement/attachments/report..v2.png")).unwrap(), b"R");
}

#[tokio::test]
async fn a_linked_file_that_comes_back_different_mid_setup_is_changed_while_running() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![a](/.attachments/a.png) ![b](/.attachments/b.png)", Some("/Doc.md"))]).await;
    // While the first file is read, the second one turns up on disk: the fetch list is now shorter.
    let b = workspace(tempfile::tempdir().unwrap().keep().as_path());
    let root = b.parent().unwrap().to_path_buf();
    let plant = b.join("requirement/attachments");
    Mock::given(method("GET"))
        .and(path(ITEMS))
        .and(query_param("path", "/.attachments/a.png"))
        .respond_with(move |_: &Request| {
            std::fs::create_dir_all(&plant).unwrap();
            std::fs::write(plant.join("b.png"), b"PLANTED").unwrap();
            ResponseTemplate::new(200).set_body_bytes(b"A".to_vec())
        })
        .mount(&s)
        .await;
    item(&s, "/.attachments/b.png", b"B").await;
    let (code, out) = setup(&s, &root, first()).await;
    assert_eq!(code, 409, "{out}");
    assert!(out["error"].as_str().unwrap().contains("changed while setup ran"), "{out}");
    assert!(!b.join("requirement/Doc.md").exists(), "nothing was written");
    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn downloaded_bytes_are_written_unchanged() {
    let s = MockServer::start().await;
    mount(&s, &[("Doc", "![p](/.attachments/p.png)", Some("/Doc.md"))]).await;
    let bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28];
    assert!(String::from_utf8(bytes.clone()).is_err());
    item(&s, "/.attachments/p.png", &bytes).await;
    let root = tempfile::tempdir().unwrap();
    let (code, out) = setup(&s, root.path(), first()).await;
    assert_eq!(code, 200, "{out}");
    assert_eq!(std::fs::read(workspace(root.path()).join("requirement/attachments/p.png")).unwrap(), bytes);
}
