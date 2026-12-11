//! The screen's two read-only views: the design's titles and tags are the ones the
//! upload sends, and a picture is read only from a workspace's attachments folder.

use std::path::Path;

use base64::Engine as _;
use v2_lib::skills::workspace::screen_reads::{design_cases_in, picture_in, MAX_PICTURE_BYTES, NOT_A_PICTURE};
use v2_lib::skills::workspace::view::{upload_in, BAD_PATH, TOO_BIG};

use super::skill_upload::{ctx, mock_pbi, read_queue, two_cases, workspace, MODULE, PBI};

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

#[tokio::test]
async fn design_cases_match_what_the_upload_sends() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let (_server, c) = mock_pbi(&[]).await;
    upload_in(&ctx(PBI), &c, root.path(), "feature", Some(MODULE)).await.unwrap();
    let queue = read_queue(&dir);
    let sent = queue["test_cases"].as_array().unwrap();

    let got = design_cases_in(root.path(), "org", "feature", Some(PBI)).unwrap();
    assert_eq!(got.len(), sent.len());
    for (view, entry) in got.iter().zip(sent) {
        assert_eq!(view.id, entry["design_id"].as_str().unwrap());
        assert_eq!(view.title, entry["title"].as_str().unwrap());
        assert_eq!(view.tags.join("; "), entry["tags"].as_str().unwrap());
    }
    assert!(got[0].tags.contains(&PBI.to_string()));

    let without = design_cases_in(root.path(), "org", "feature", None).unwrap();
    assert!(!without[0].tags.contains(&PBI.to_string()));
    assert_eq!(without[0].title, got[0].title);
}

#[test]
fn a_picture_is_read_only_from_an_attachments_folder() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    for rel in ["test-analysis/x.png", "requirement/x.png", "requirement/attachments/x.exe", "requirement/attachments/x"] {
        put(&dir, rel, b"data");
    }
    put(root.path(), "x.png", b"outside");
    for bad in ["test-analysis/x.png", "requirement/x.png", "requirement/attachments/../../x.png", "../x.png", "attachments/x.png"] {
        assert_eq!(picture_in(root.path(), "org", "feature", bad), Err(BAD_PATH.to_string()), "{bad}");
    }
    for bad in ["requirement/attachments/x.exe", "requirement/attachments/x"] {
        assert_eq!(picture_in(root.path(), "org", "feature", bad), Err(NOT_A_PICTURE.to_string()), "{bad}");
    }
    assert!(picture_in(root.path(), "other-org", "feature", "requirement/attachments/x.exe").is_err());

    put(&dir, "solution/attachments/big.png", &vec![0u8; MAX_PICTURE_BYTES as usize + 1]);
    assert_eq!(picture_in(root.path(), "org", "feature", "solution/attachments/big.png"), Err(TOO_BIG.to_string()));
    put(&dir, "solution/attachments/ok.png", &vec![0u8; MAX_PICTURE_BYTES as usize]);
    assert!(picture_in(root.path(), "org", "feature", "solution/attachments/ok.png").is_ok());
}

#[cfg(windows)]
#[test]
fn a_picture_folder_that_is_a_junction_is_not_followed() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let outside = tempfile::tempdir().unwrap();
    put(outside.path(), "x.png", b"outside");
    put(&dir, "requirement/keep.md", b"x");
    super::skill_draw_entry::junction(&dir.join("requirement").join("attachments"), outside.path());
    let err = picture_in(root.path(), "org", "feature", "requirement/attachments/x.png").expect_err("read through a junction");
    assert!(err.contains("link"), "{err}");
}

#[test]
fn a_picture_comes_back_as_its_bytes() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let bytes = [0x89u8, b'P', b'N', b'G', 0, 1, 2, 255];
    put(&dir, "requirement/attachments/Shot.PNG", &bytes);
    put(&dir, "solution/attachments/a.jpg", b"j");
    put(&dir, "solution/attachments/b.svg", b"<svg/>");
    let got = picture_in(root.path(), "org", "feature", "requirement/attachments/Shot.PNG").unwrap();
    assert_eq!(got.mime, "image/png");
    assert_eq!(base64::engine::general_purpose::STANDARD.decode(got.data).unwrap(), bytes);
    assert_eq!(picture_in(root.path(), "org", "feature", "solution/attachments/a.jpg").unwrap().mime, "image/jpeg");
    assert_eq!(picture_in(root.path(), "org", "feature", "solution/attachments/b.svg").unwrap().mime, "image/svg+xml");
    assert!(picture_in(root.path(), "org", "feature", "requirement/attachments/missing.png").is_err());
}

#[tokio::test]
async fn a_design_case_says_whether_it_already_has_an_ado_id() {
    let root = tempfile::tempdir().unwrap();
    let dir = workspace(root.path(), &two_cases());
    let before = design_cases_in(root.path(), "org", "feature", Some(PBI)).unwrap();
    assert!(before.iter().all(|c| !c.uploaded));
    let mut reg = v2_lib::skills::workspace::load(&dir).unwrap().unwrap();
    reg.stages.upload.cases.insert("TC01".into(), 41871);
    v2_lib::skills::workspace::save(&dir, &mut reg).unwrap();
    let after = design_cases_in(root.path(), "org", "feature", Some(PBI)).unwrap();
    assert_eq!(after.iter().map(|c| (c.id.as_str(), c.uploaded)).collect::<Vec<_>>(), [("TC01", true), ("TC02", false)]);
}
