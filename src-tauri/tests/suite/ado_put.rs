//! The PUT tripwire: only `ado/wiki_write.rs` may send an HTTP PUT. Modelled on
//! `ado::client_source_has_no_delete_calls`.

fn rust_sources() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    out
}

/// A bare `.put(` is not banned: `SecretStore::put` and `cache::put` are not HTTP, and the bare
/// string "PUT" is data in browser/, autorun/ and ai_bridge. The scan runs on the text with all
/// whitespace removed, so a call split across lines by rustfmt is caught too.
#[test]
fn only_wiki_write_sends_put() {
    let mut scanned = 0;
    for (rel, src) in rust_sources() {
        if rel == "ado/wiki_write.rs" {
            continue;
        }
        scanned += 1;
        let flat: String = src.split_whitespace().collect();
        let mut banned = vec!["Method::PUT", "http.put(", "client.put(", "http_client().put(", "b\"PUT\""];
        if rel != "ado/transport.rs" {
            banned.push("http.request(");
        }
        for bad in banned {
            assert!(!flat.contains(bad), "{rel} must never issue a PUT request ({bad}) - only ado/wiki_write.rs may");
        }
    }
    assert!(scanned > 300, "only {scanned} files scanned - is the walk looking in src/?");
}

#[test]
fn wiki_write_is_the_put_file() {
    let src = include_str!("../../src/ado/wiki_write.rs");
    let flat: String = src.split_whitespace().collect();
    assert!(flat.contains("self.http.put(") && src.contains("_apis/wiki/wikis/"));
    let low = src.to_lowercase();
    assert!(!low.contains("_apis/wit/workitems/$"), "wiki_write must never create a work item");
    let mut urls = 0;
    for line in low.lines().filter(|l| l.contains("_apis/")) {
        urls += 1;
        let wiki = line.contains("/_apis/wiki/wikis/");
        let comment = line.contains("/_apis/wit/workitems/") && line.contains("/comments");
        assert!(wiki || comment, "unexpected endpoint in wiki_write.rs: {line}");
    }
    assert!(urls >= 2, "expected the wiki and comment URLs to be found");
}

#[test]
fn transport_allow_list_unchanged() {
    let src = include_str!("../../src/ado/transport.rs");
    assert!(src.contains("reqwest::Method::GET | reqwest::Method::POST | reqwest::Method::PATCH"));
    assert!(!src.contains("Method::PUT"));
}
