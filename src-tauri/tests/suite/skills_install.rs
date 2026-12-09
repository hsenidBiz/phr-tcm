use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use v2_lib::skills::install::{
    install, name_taken, remove, update_available, BUSY, DAMAGED, INSTALL_FAILED,
};
use v2_lib::skills::source::{
    AvailableSkill, FoundrySource, Listing, SourceError, TreeEntry, MAX_FILE_BYTES, MAX_SKILL_FILES,
};
use v2_lib::skills::{index, installed_in, InstalledSkill, SkillSource, LOCAL_KIT};

use crate::serial;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const SKILL_PATH: &str = "plugins/qa-kit/skills/phx-a";

#[derive(Default)]
struct FakeFoundry {
    files: HashMap<String, Vec<u8>>,
    fail_on: Option<String>,
    gate: Option<Arc<tokio::sync::Notify>>,
    calls: Mutex<Vec<String>>,
}

impl FoundrySource for FakeFoundry {
    async fn head(&self) -> Result<String, SourceError> {
        Err(SourceError::Failed("unused".into()))
    }
    async fn tree(&self, _commit: &str) -> Result<Vec<TreeEntry>, SourceError> {
        Err(SourceError::Failed("unused".into()))
    }
    async fn file(&self, _commit: &str, path: &str, _cap: u64) -> Result<Vec<u8>, SourceError> {
        self.calls.lock().unwrap().push(path.to_string());
        if let Some(g) = &self.gate {
            g.notified().await;
        }
        if self.fail_on.as_deref().is_some_and(|f| path.ends_with(f)) {
            return Err(SourceError::Failed("boom https://example.invalid/x".into()));
        }
        self.files.get(path).cloned().ok_or_else(|| SourceError::Failed(format!("{path} missing")))
    }
}

fn fake(files: &[(&str, &[u8])]) -> FakeFoundry {
    FakeFoundry {
        files: files.iter().map(|(p, b)| (format!("{SKILL_PATH}/{p}"), b.to_vec())).collect(),
        ..Default::default()
    }
}

fn entries(files: &[(&str, &[u8])]) -> Vec<TreeEntry> {
    files
        .iter()
        .map(|(p, b)| TreeEntry {
            path: format!("{SKILL_PATH}/{p}"),
            kind: "blob".into(),
            sha: "s".into(),
            size: Some(b.len() as u64),
        })
        .collect()
}

fn listing_with(commit: &str, folder_sha: &str, files: Vec<TreeEntry>) -> Listing {
    Listing {
        commit: commit.into(),
        skills: vec![AvailableSkill {
            kit: "qa-kit".into(),
            name: "phx-a".into(),
            path: SKILL_PATH.into(),
            folder_sha: folder_sha.into(),
            mapped: false,
            description: None,
            files,
        }],
    }
}

fn listing(commit: &str, files: &[(&str, &[u8])]) -> Listing {
    listing_with(commit, &format!("sha-{commit}"), entries(files))
}

const MANIFEST: &[u8] = br#"{"schema":1,"skill":"phx-a"}"#;

fn no_incoming(root: &Path) {
    let leftovers: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".incoming-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn a_skill_installs_under_its_commit_and_is_recorded() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a"), ("references/x.md", b"xx"), ("tcm.json", MANIFEST)];
    let got = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    assert_eq!(std::fs::read(root.join("qa-kit/phx-a").join(A).join("references/x.md")).unwrap(), b"xx");
    let rec = installed_in(root, "phx-a").unwrap();
    assert_eq!(rec.commit.as_deref(), Some(A));
    assert!(rec.manifest.is_some());
    assert_eq!(rec.folder_sha.as_deref(), Some(format!("sha-{A}").as_str()));
    assert_eq!(rec, got);
    no_incoming(root);
}

#[tokio::test]
async fn a_tree_path_escaping_the_skill_is_refused() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut tree = entries(&[("SKILL.md", b"# a")]);
    tree.push(TreeEntry {
        path: format!("{SKILL_PATH}/../../../evil.md"),
        kind: "blob".into(),
        sha: "s".into(),
        size: Some(1),
    });
    let f = fake(&[("SKILL.md", b"# a")]);
    let r = install(root, &f, &listing_with(A, "sha", tree), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), DAMAGED);
    assert!(f.calls.lock().unwrap().is_empty());
    assert!(!root.join("qa-kit").exists());
    assert!(std::fs::read_dir(root).unwrap().next().is_none(), "root should hold nothing");
}

#[tokio::test]
async fn a_failed_download_keeps_the_old_version_and_no_temp_folder() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a"), ("references/x.md", b"xx")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    let mut f = fake(files);
    f.fail_on = Some("x.md".into());
    let r = install(root, &f, &listing(B, files), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), INSTALL_FAILED);
    assert!(root.join("qa-kit/phx-a").join(A).join("SKILL.md").is_file());
    assert!(!root.join("qa-kit/phx-a").join(B).exists());
    assert_eq!(installed_in(root, "phx-a").unwrap().commit.as_deref(), Some(A));
    no_incoming(root);
}

#[tokio::test]
async fn an_update_replaces_the_old_commit() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    install(root, &fake(files), &listing(B, files), "qa-kit", "phx-a").await.unwrap();
    let left: Vec<String> = std::fs::read_dir(root.join("qa-kit/phx-a"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, vec![B.to_string()]);
    assert_eq!(installed_in(root, "phx-a").unwrap().commit.as_deref(), Some(B));
}

#[tokio::test]
async fn update_available_follows_the_folder_sha() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let installed = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    assert!(!update_available(&installed, &listing(A, files)));
    assert!(update_available(&installed, &listing(B, files)));
    assert!(!update_available(&installed, &Listing { commit: B.into(), skills: vec![] }));
    let local = InstalledSkill { source: SkillSource::LocalFolder, ..installed };
    assert!(!update_available(&local, &listing(B, files)));
}

#[tokio::test]
async fn oversize_and_too_many_files_are_refused_before_download() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let f = fake(&[("SKILL.md", b"# a")]);
    let mut big = entries(&[("SKILL.md", b"# a")]);
    big[0].size = Some(MAX_FILE_BYTES + 1);
    let r = install(root, &f, &listing_with(A, "s", big), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), DAMAGED);
    let many: Vec<TreeEntry> = (0..=MAX_SKILL_FILES)
        .map(|i| TreeEntry { path: format!("{SKILL_PATH}/f{i}.md"), kind: "blob".into(), sha: "s".into(), size: Some(1) })
        .collect();
    let r = install(root, &f, &listing_with(A, "s", many), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), DAMAGED);
    assert!(f.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_manifest_is_not_installed() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bad: &[u8] = br#"{"schema":1,"skill":"phx-a","replaces":{"scripts/x.py":"run_shell"}}"#;
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a"), ("tcm.json", bad)];
    let r = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await;
    assert!(r.unwrap_err().contains("run_shell"));
    assert!(installed_in(root, "phx-a").is_none());
    assert!(!root.join("qa-kit/phx-a").join(A).exists());
    no_incoming(root);
}

#[tokio::test]
async fn a_missing_skill_md_is_refused() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("references/x.md", b"xx")];
    let r = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), DAMAGED);
    assert!(installed_in(root, "phx-a").is_none());
    no_incoming(root);
}

#[tokio::test]
async fn remove_deletes_a_foundry_copy_but_never_a_local_folder() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    remove(root, "phx-a").unwrap();
    assert!(!root.join("qa-kit/phx-a").exists());
    assert!(installed_in(root, "phx-a").is_none());

    let own = tempfile::tempdir().unwrap();
    std::fs::write(own.path().join("SKILL.md"), "# mine").unwrap();
    index::upsert(
        root,
        InstalledSkill {
            kit: LOCAL_KIT.into(),
            name: "mine".into(),
            source: SkillSource::LocalFolder,
            commit: None,
            dir: own.path().to_path_buf(),
            manifest: None,
            folder_sha: None,
        },
    )
    .unwrap();
    remove(root, "mine").unwrap();
    assert!(own.path().join("SKILL.md").is_file());
    assert!(installed_in(root, "mine").is_none());
    remove(root, "never-there").unwrap();
}

#[tokio::test]
async fn a_second_install_while_one_runs_is_busy() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let gate = Arc::new(tokio::sync::Notify::new());
    let mut f = fake(files);
    f.gate = Some(gate.clone());
    let l = listing(A, files);
    let first = install(root, &f, &l, "qa-kit", "phx-a");
    let second = async {
        let r = install(root, &f, &l, "qa-kit", "phx-a").await;
        gate.notify_one();
        r
    };
    let (a, b) = tokio::join!(first, second);
    assert_eq!(b.unwrap_err(), BUSY);
    assert!(a.is_ok(), "{a:?}");
}

#[tokio::test]
async fn names_already_taken_locally_are_refused() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let own = tempfile::tempdir().unwrap();
    index::upsert(
        root,
        InstalledSkill {
            kit: LOCAL_KIT.into(),
            name: "phx-a".into(),
            source: SkillSource::LocalFolder,
            commit: None,
            dir: own.path().to_path_buf(),
            manifest: None,
            folder_sha: None,
        },
    )
    .unwrap();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let r = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), name_taken("phx-a"));
}

fn leftovers(root: &Path) {
    let n: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with(".incoming-") || n.starts_with(".outgoing-")
        })
        .collect();
    assert!(n.is_empty(), "{n:?}");
}

#[tokio::test]
async fn a_failed_reinstall_of_the_same_commit_keeps_the_live_copy() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a"), ("references/x.md", b"xx")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    let mut f = fake(files);
    f.fail_on = Some("x.md".into());
    let r = install(root, &f, &listing(A, files), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), INSTALL_FAILED);
    assert!(root.join("qa-kit/phx-a").join(A).join("SKILL.md").is_file());
    assert_eq!(installed_in(root, "phx-a").unwrap().commit.as_deref(), Some(A));
    leftovers(root);
}

#[tokio::test]
async fn a_reinstall_of_the_same_commit_succeeds() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    assert!(root.join("qa-kit/phx-a").join(A).join("SKILL.md").is_file());
    assert_eq!(installed_in(root, "phx-a").unwrap().commit.as_deref(), Some(A));
    leftovers(root);
}

#[tokio::test]
async fn remove_is_busy_while_an_install_runs() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let gate = Arc::new(tokio::sync::Notify::new());
    let mut f = fake(files);
    f.gate = Some(gate.clone());
    let l = listing(A, files);
    let first = install(root, &f, &l, "qa-kit", "phx-a");
    let second = async {
        let r = remove(root, "phx-a");
        gate.notify_one();
        r
    };
    let (a, b) = tokio::join!(first, second);
    assert_eq!(b.unwrap_err(), BUSY);
    assert!(a.is_ok());
}

#[tokio::test]
async fn the_same_name_under_another_kit_removes_the_old_kit_folder() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    let path = "plugins/other-kit/skills/phx-a";
    let mut f = FakeFoundry::default();
    f.files.insert(format!("{path}/SKILL.md"), b"# b".to_vec());
    let mut l = listing(B, files);
    l.skills[0].kit = "other-kit".into();
    l.skills[0].path = path.into();
    l.skills[0].files[0].path = format!("{path}/SKILL.md");
    install(root, &f, &l, "other-kit", "phx-a").await.unwrap();
    assert!(!root.join("qa-kit/phx-a").exists());
    assert!(root.join("other-kit/phx-a").join(B).join("SKILL.md").is_file());
    assert_eq!(installed_in(root, "phx-a").unwrap().kit, "other-kit");
}

#[tokio::test]
async fn a_disk_failure_says_so_instead_of_blaming_the_connection() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("qa-kit"), "in the way").unwrap();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let r = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await;
    let e = r.unwrap_err();
    assert!(e.contains("saved on this computer"), "{e}");
    leftovers(root);
}

#[tokio::test]
async fn the_total_size_cap_refuses_before_download() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let f = fake(&[("SKILL.md", b"# a")]);
    let tree: Vec<TreeEntry> = (0..5)
        .map(|i| TreeEntry {
            path: format!("{SKILL_PATH}/f{i}.md"),
            kind: "blob".into(),
            sha: "s".into(),
            size: Some(MAX_FILE_BYTES),
        })
        .collect();
    let r = install(root, &f, &listing_with(A, "s", tree), "qa-kit", "phx-a").await;
    assert_eq!(r.unwrap_err(), DAMAGED);
    assert!(f.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_upsert_rolls_the_new_copy_back() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    std::fs::write(root.join("index.json"), "not json").unwrap();
    let r = install(root, &fake(files), &listing(B, files), "qa-kit", "phx-a").await;
    let err = r.unwrap_err();
    assert!(err.contains("list of installed skills"), "{err}");
    assert!(!root.join("qa-kit/phx-a").join(B).exists());
    assert!(root.join("qa-kit/phx-a").join(A).join("SKILL.md").is_file());
    leftovers(root);
}

#[tokio::test]
async fn a_failed_upsert_on_the_same_commit_restores_the_old_copy() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await.unwrap();
    std::fs::write(root.join("index.json"), "not json").unwrap();
    let r = install(root, &fake(files), &listing(A, files), "qa-kit", "phx-a").await;
    let err = r.unwrap_err();
    assert!(err.contains("list of installed skills"), "{err}");
    assert!(root.join("qa-kit/phx-a").join(A).join("SKILL.md").is_file());
    leftovers(root);
}

#[tokio::test]
async fn a_case_only_kit_rename_keeps_the_fresh_install() {
    let _g = serial::skills();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files: &[(&str, &[u8])] = &[("SKILL.md", b"# a")];
    let mut first = listing(A, files);
    first.skills[0].kit = "QA-Kit".into();
    install(root, &fake(files), &first, "QA-Kit", "phx-a").await.unwrap();
    let got = install(root, &fake(files), &listing(B, files), "qa-kit", "phx-a").await.unwrap();
    assert!(got.dir.join("SKILL.md").is_file());
    let rec = installed_in(root, "phx-a").unwrap();
    assert_eq!(rec.dir, got.dir);
    assert!(rec.dir.join("SKILL.md").is_file());
}
