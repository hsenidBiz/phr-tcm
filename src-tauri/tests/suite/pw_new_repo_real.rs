//! The new repo's runs against a real Playwright, on a made-up project with
//! the repo's chain of stages. No test opens a browser or a site.
//!
//! Ignored: it needs Node on PATH and `TCM_PW_NODE_MODULES`, a `node_modules`
//! folder with `@playwright/test` in it. That folder is only read, through a
//! junction, and **the junction itself is removed before the temp folder is**,
//! so nothing recursive ever reaches into it.
//!
//! `TCM_PW_NODE_MODULES=<folder> cargo test --test suite pw_new_repo_real:: -- --ignored --nocapture`

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use v2_lib::pw_repo::new_repo::{listing, reports, running};
use v2_lib::pw_repo::process::{self, Launch, RunEvent, RunId, Sink};
use v2_lib::pw_repo::runner::{BrowserMode, LastResult, ListedTest, NotRunnable, ReportStats, RunAction, RunStart};

/// The junction to the real `node_modules`: the link alone is removed.
struct Junction(PathBuf);

impl Junction {
    fn new(link: PathBuf, target: &Path) -> Junction {
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(target).output().unwrap();
        assert!(made.status.success(), "the junction was not made");
        Junction(link)
    }
}

impl Drop for Junction {
    fn drop(&mut self) {
        // `remove_dir` removes a junction and never what it points at.
        if let Err(e) = fs::remove_dir(&self.0) {
            eprintln!("the node_modules junction was left behind: {e}");
        }
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const CONFIG: &str = r#"import { defineConfig } from '@playwright/test';
const SERIAL = /@(sys-param|sign-in)(?![\w-])/;
export default defineConfig({
  testDir: './tests',
  workers: 1,
  reporter: [['line']],
  projects: [
    { name: 'setup', testMatch: /stages[\\/]auth\.setup\.ts$/ },
    { name: 'capabilities', testMatch: /stages[\\/]capabilities\.setup\.ts$/, dependencies: ['setup'], teardown: 'cleanup' },
    { name: 'pool', testMatch: /stages[\\/]pool\.setup\.ts$/, dependencies: ['capabilities'] },
    { name: 'chromium', dependencies: ['pool'], grepInvert: SERIAL },
    { name: 'sys-param', grep: SERIAL, dependencies: ['chromium'], workers: 1 },
    { name: 'cleanup', testMatch: /stages[\\/]cleanup\.teardown\.ts$/ },
  ],
});
"#;

fn stage(name: &str, body: &str) -> String {
    format!("import {{ test }} from '@playwright/test';\nimport {{ mark, broken }} from '../mark';\ntest('{name} stage', async () => {{ mark('{name}'); {body} }});\n")
}

/// The made-up project. What ran is appended to `ran`; while `flag` exists
/// the sign-in stage fails. Both are outside the project.
fn project(root: &Path, ran: &Path, flag: &Path) {
    let js = |p: &Path| serde_json::to_string(&p.to_string_lossy()).unwrap();
    write(root, "playwright.config.ts", CONFIG);
    write(
        root,
        "tests/mark.ts",
        &format!(
            "import fs from 'fs';\nexport function mark(what: string) {{ fs.appendFileSync({}, what + '\\n'); }}\nexport function broken() {{ return fs.existsSync({}); }}\n",
            js(ran),
            js(flag)
        ),
    );
    write(root, "tests/stages/auth.setup.ts", &stage("setup", "if (broken()) throw new Error('made-up sign-in failure');"));
    write(root, "tests/stages/capabilities.setup.ts", &stage("capabilities", ""));
    write(root, "tests/stages/pool.setup.ts", &stage("pool", ""));
    write(root, "tests/stages/cleanup.teardown.ts", &stage("cleanup", ""));
    write(
        root,
        "tests/specs/sl/admin/area-one/things.spec.ts",
        r#"import { test } from '@playwright/test';
import { mark } from '../../../../mark';
test.describe('Things', () => {
  test('a thing passes', { tag: '@tc-101' }, async () => { mark('passes'); });
  test('a thing fails', { tag: ['@tc-102', '@smoke'] }, async () => { mark('fails'); throw new Error('made-up failure'); });
  test('another thing passes', async () => { mark('other'); });
});
"#,
    );
    write(
        root,
        "tests/specs/sl/admin/area-one/settings.spec.ts",
        r#"import { test } from '@playwright/test';
import { mark } from '../../../../mark';
test('a setting flips', { tag: ['@sys-param', '@tc-103'] }, async () => { mark('settings'); });
test('kept > whole', async () => { mark('widened'); });
"#,
    );
    write(root, "tests/reporters/run-log.ts", "export default class RunLog { onBegin() {} }\n");
    write(root, "specs/releases.json", "{}");
    write(root, "test-cases/coverage-map.json", "{}");
    write(root, "profiles/qa_alpha/profile.json", r#"{"appVersion":"1.0"}"#);
    write(root, ".env.qa_alpha", "");
}

/// Every file of the project but the linked modules and Playwright's own
/// results folder.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let name = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if name == "node_modules" || name == "test-results" {
                continue;
            }
            if e.path().is_dir() {
                walk(root, &e.path(), out);
            } else {
                out.push((name, fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn collect() -> (Sink, Receiver<RunEvent>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    });
    (sink, rx)
}

/// Run `run`'s output, printed, up to its end.
fn wait_for(rx: &Receiver<RunEvent>, run: RunId) {
    loop {
        match rx.recv_timeout(Duration::from_secs(120)).expect("the run ends") {
            RunEvent::Output { run: of, line } if of == run => println!("  | {line}"),
            RunEvent::Done { run: of, code } if of == run => {
                println!("  exit {code:?}");
                return;
            }
            _ => {}
        }
    }
}

#[cfg(windows)]
#[test]
#[ignore = "needs Node and TCM_PW_NODE_MODULES"]
fn a_real_playwright_runs_the_picks_and_their_stages() {
    let _h = crate::serial::held_browsers();
    let _g = crate::serial::pw_repo();
    let modules = PathBuf::from(std::env::var_os("TCM_PW_NODE_MODULES").expect("TCM_PW_NODE_MODULES"));
    let count = || fs::read_dir(&modules).unwrap().count();
    let modules_before = count();
    {
        // Dropped in reverse: the junction goes before the folder holding it.
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("made up repo");
        let ran = temp.path().join("ran.txt");
        let flag = temp.path().join("break-sign-in");
        project(&repo, &ran, &flag);
        let _link = Junction::new(repo.join("node_modules"), &modules);
        reports::set_dir(temp.path().join("app data").join("pw-reports"));

        let launch = |args: &[String], extra| {
            Launch::new_repo(&repo, "qa_alpha", args, extra, process::resolve_here).map(|l| l.waiting(process::SLOT_WAIT))
        };
        let (show, rx) = collect();
        let before = files(&repo);
        let took = || {
            let lines: Vec<String> = fs::read_to_string(&ran).unwrap_or_default().lines().map(str::to_string).collect();
            let _ = fs::remove_file(&ran);
            lines
        };

        // The list.
        let listed = listing::list(&repo, "qa_alpha", false, None, &show, &launch).unwrap();
        let by = |title: &str| listed.tests.iter().find(|t| t.title == title).unwrap().clone();
        for t in &listed.tests {
            println!("listed: {} | {} | {:?} | {:?}", t.file, t.title_path.join(" > "), t.ado_ids, t.not_runnable);
        }
        assert_eq!(listed.tests.len(), 5);
        assert_eq!(listed.load_errors, Vec::<String>::new());
        assert_eq!(by("a setting flips").not_runnable, Some(NotRunnable::SettingsTest));
        assert_eq!((by("a thing fails").ado_ids, by("a thing fails").not_runnable), (vec![102], None));
        assert!(took().is_empty(), "listing runs nothing");

        let run = |picked: &[String], action| {
            println!("--- {action:?}, {} ticked", picked.len());
            let started = running::run(&repo, "qa_alpha", picked, action, BrowserMode::Hidden, true, None, &show, &launch)?;
            let RunStart::Started { run, command, summary, repo_run, .. } = started else { panic!("{started:?}") };
            println!("  $ {command}\n  {summary}");
            wait_for(&rx, run);
            let id = repo_run.unwrap().run_id;
            let report = reports::list(&repo).into_iter().find(|r| r.run_id == id).expect("the run's report is kept");
            println!("  report {id}: {:?}", report.stats);
            assert_eq!(report.env.as_deref(), Some("qa_alpha"));
            assert!(reports::report_index(&repo, &id).unwrap().is_file());
            assert!(reports::folder(&repo).unwrap().join(format!("{id}.json")).is_file());
            Ok::<(String, ReportStats), String>((summary, report.stats.expect("the report reads")))
        };
        let numbers = |s: &ReportStats| (s.passed, s.failed, s.skipped, s.setup_failed);
        // One picked test runs exactly that test and the stages.
        let one = vec![by("a thing passes").id];
        let (summary, stats) = run(&one, RunAction::Picked).unwrap();
        assert_eq!(summary, "1 selected · 1 matched");
        assert_eq!(took(), ["setup", "capabilities", "pool", "passes", "cleanup"]);
        assert_eq!(numbers(&stats), (1, 0, 0, false));

        // A later list reads the run's report, and Playwright's own record of
        // failures plays no part.
        let two = vec![by("a thing passes").id, by("a thing fails").id];
        let (_, stats) = run(&two, RunAction::Picked).unwrap();
        assert_eq!(took(), ["setup", "capabilities", "pool", "passes", "fails", "cleanup"]);
        assert_eq!(numbers(&stats), (1, 1, 0, false));
        let again = listing::list(&repo, "qa_alpha", false, None, &show, &launch).unwrap();
        let result = |tests: &[ListedTest], title: &str| tests.iter().find(|t| t.title == title).unwrap().last_result;
        assert_eq!(result(&again.tests, "a thing passes"), Some(LastResult::Passed));
        assert_eq!(result(&again.tests, "a thing fails"), Some(LastResult::Failed));
        fs::remove_file(repo.join("test-results/.last-run.json")).unwrap();

        let (summary, stats) = run(&[], RunAction::Failed).unwrap();
        assert_eq!(summary, "1 selected · 1 matched");
        assert_eq!(took(), ["setup", "capabilities", "pool", "fails", "cleanup"]);
        assert_eq!(numbers(&stats), (0, 1, 0, false));

        // A title the list cannot address runs its spec, without the settings test.
        let (summary, stats) = run(&[by("kept > whole").id], RunAction::Picked).unwrap();
        assert_eq!(summary, "1 selected · 1 matched");
        assert_eq!(took(), ["setup", "capabilities", "pool", "widened", "cleanup"]);
        assert_eq!(numbers(&stats), (1, 0, 0, false));

        // Run all leaves the settings test out.
        let (summary, stats) = run(&[], RunAction::All).unwrap();
        assert_eq!(summary, "4 selected · 4 matched");
        let lines = took();
        assert!(!lines.contains(&"settings".to_string()), "{lines:?}");
        assert_eq!(lines.len(), 8, "{lines:?}");
        assert_eq!(numbers(&stats), (3, 1, 0, false));

        // A sign-in that throws: no test ran, and Re-run failures says why.
        fs::write(&flag, "").unwrap();
        let (_, stats) = run(&one, RunAction::Picked).unwrap();
        assert_eq!(numbers(&stats), (0, 0, 1, true));
        assert_eq!(took(), ["setup", "cleanup"], "the teardown still runs");
        assert_eq!(run(&[], RunAction::Failed).unwrap_err(), running::SETUP_FAILED_LAST);
        let after = listing::list(&repo, "qa_alpha", false, None, &show, &launch).unwrap();
        assert_eq!(result(&after.tests, "a thing passes"), Some(LastResult::Passed), "a failed sign-in hides nothing");

        assert_eq!(files(&repo), before, "nothing but Playwright's results folder was written");
    }
    println!("node_modules entries: {modules_before} before, {} after", count());
    assert_eq!(count(), modules_before);
}
