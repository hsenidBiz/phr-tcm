//! What the new repo holds for each case: the tests `tests/specs` tags
//! (`lines`), and those its coverage record names.

use super::lines;
use crate::pw_repo::new_repo::coverage;
use crate::skills::workspace::join_no_links;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The tests the repo has for one case.
#[derive(Debug, Clone, Default)]
pub struct CaseTests {
    /// The `TCM script:` lines of each tagged test, and how many cases it
    /// is tagged with.
    pub tagged: Vec<(Vec<String>, usize)>,
    /// Every such line of the specs the coverage record names, for a case no
    /// test is tagged with (a tag built when the test runs).
    pub named: BTreeSet<String>,
    /// Test files, from the repo's root.
    pub files: BTreeSet<String>,
    pub title: String,
}

/// `file` (under `tests/`) of the repo, when it is a spec and a plain file there,
/// reached through no link. The name is data: nothing but plain parts.
fn spec_there(clone: &Path, file: &str) -> Option<PathBuf> {
    let mut parts = vec!["tests"];
    for part in Path::new(file).components() {
        match part {
            Component::Normal(p) => parts.push(p.to_str()?),
            _ => return None,
        }
    }
    if !parts.last().is_some_and(|name| lines::is_spec_name(name)) {
        return None;
    }
    let path = join_no_links(clone, &parts).ok()?;
    std::fs::symlink_metadata(&path).ok()?.is_file().then_some(path)
}

fn fingerprints_of(path: &Path) -> BTreeSet<String> {
    let mut bytes = Vec::new();
    match std::fs::File::open(path).and_then(|f| f.take(lines::MAX_BYTES).read_to_end(&mut bytes)) {
        Ok(_) => lines::fingerprints_in(&String::from_utf8_lossy(&bytes)),
        Err(_) => BTreeSet::new(),
    }
}

/// Every case that has a test. A coverage record that cannot be read is
/// logged and left out; one naming a file that is not there counts for nothing.
pub fn tests_of(clone: &Path) -> BTreeMap<i32, CaseTests> {
    tests_of_with(clone, &mut |file| spec_there(clone, file))
}

/// `tests_of`, with the look for a recorded spec as the seam a test drives.
pub fn tests_of_with(
    clone: &Path,
    there: &mut dyn FnMut(&str) -> Option<PathBuf>,
) -> BTreeMap<i32, CaseTests> {
    let mut out: BTreeMap<i32, CaseTests> = BTreeMap::new();
    for (file, tests) in lines::read(clone) {
        for test in tests.iter() {
            for id in &test.ids {
                let case = out.entry(*id).or_default();
                case.tagged.push((test.lines.clone(), test.ids.len()));
                case.files.insert(file.clone());
            }
        }
    }
    let never = |_: &[String], _| Err(String::new());
    // Its own failure is logged; the tags stand without it.
    let sink: crate::pw_repo::process::Sink = Arc::new(|_| {});
    let Ok(record) = coverage::read(clone, None, false, None, &sink, &never) else {
        return out;
    };
    // Many cases can name one file.
    let mut looked: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
    let mut read: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for case in record.cases.into_iter().chain(record.unrecorded) {
        for test in &case.tests {
            let Some(path) = looked.entry(test.file.clone()).or_insert_with_key(|f| there(f)).clone() else { continue };
            let entry = out.entry(case.id).or_default();
            entry.files.insert(format!("tests/{}", test.file));
            entry.title = case.title.clone();
            if entry.tagged.is_empty() {
                entry.named.extend(read.entry(path).or_insert_with_key(|p| fingerprints_of(p)).iter().cloned());
            }
        }
    }
    out
}
