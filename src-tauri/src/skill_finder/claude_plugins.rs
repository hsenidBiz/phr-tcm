//! Runs `claude plugin ...` for the Skill Finder and reads what it prints.
//! Every argument comes from the catalogue or, for one of Anthropic's plugins,
//! is a name that passed `official::valid_plugin_name`. Each is passed as its
//! own string: there is no shell command line and nothing is ever
//! auto-accepted.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Map, Value};

use super::catalogue::{Marketplace, Target};
use super::ClaudeState;

/// The oldest `claude` whose `plugin` commands take `--json` and `--scope`.
pub const MIN_VERSION: &str = "2.1.287";

/// A console window would flash on every call without this.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One plugin installed for the user, as `claude plugin list` reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub id: String,
    pub enabled: bool,
}

/// How a `claude plugin` change ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Done,
    /// `claude` wants the person to run the command in a terminal.
    NeedsTerminal,
    TimedOut,
    Failed,
}

/// What `probe` found out about `claude` and the user's plugins.
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub state: ClaudeState,
    pub installed: Vec<Installed>,
    pub marketplaces: Vec<String>,
}

/// A way to run `claude`: the program, where to run it, and how long a read
/// (`quick`) or a change (`slow`) may take.
pub struct ClaudeCli {
    program: PathBuf,
    cwd: Option<PathBuf>,
    quick: Duration,
    slow: Duration,
    desktop: bool,
}

/// What a finished run printed.
struct Finished {
    exit_ok: bool,
    code: i32,
    stdout: String,
    stderr: String,
}

enum RunError {
    TimedOut,
    NotStarted,
}

impl ClaudeCli {
    /// The installed `claude`, run from the home folder when there is one.
    /// Looks at files and spawns `where`, so call it off an async worker.
    pub fn find() -> Option<Self> {
        let found = crate::claude_cli::find()?;
        let home = crate::claude_cli::home_dir();
        let cwd = (!home.is_empty()).then(|| PathBuf::from(home));
        Some(Self { cwd, desktop: found.desktop, ..Self::at(found.program) })
    }

    pub fn at(program: PathBuf) -> Self {
        Self { program, cwd: None, quick: Duration::from_secs(60), slow: Duration::from_secs(300), desktop: false }
    }

    /// Marks this as Claude Desktop's copy.
    pub fn from_desktop(mut self) -> Self {
        self.desktop = true;
        self
    }

    pub fn is_desktop(&self) -> bool {
        self.desktop
    }

    pub fn with_timeouts(mut self, quick: Duration, slow: Duration) -> Self {
        self.quick = quick;
        self.slow = slow;
        self
    }

    /// Runs `claude <args>`. A `.cmd` shim is run by std through `cmd.exe`
    /// with safe escaping, so the arguments stay separate. On a timeout only
    /// that shell is killed; a node process behind an npm shim can outlive it.
    async fn run(&self, args: &[&str], timeout: Duration) -> Result<Finished, RunError> {
        let mut command = tokio::process::Command::new(&self.program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);

        let child = command.spawn().map_err(|e| {
            crate::applog::warn(format!("skill finder: claude {}: could not start: {e}", args.join(" ")));
            RunError::NotStarted
        })?;
        match tokio::time::timeout(timeout, child.wait_with_output()).await {
            Err(_) => {
                crate::applog::warn(format!("skill finder: claude {}: timed out", args.join(" ")));
                Err(RunError::TimedOut)
            }
            Ok(Err(e)) => {
                crate::applog::warn(format!("skill finder: claude {}: {e}", args.join(" ")));
                Err(RunError::NotStarted)
            }
            Ok(Ok(out)) => Ok(Finished {
                exit_ok: out.status.success(),
                code: out.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            }),
        }
    }

    /// A change: run it, read the outcome, log anything but `Done`.
    async fn act(&self, args: &[&str]) -> Action {
        match self.run(args, self.slow).await {
            Err(RunError::TimedOut) => Action::TimedOut,
            Err(RunError::NotStarted) => Action::Failed,
            Ok(f) => {
                let action = read_action(f.exit_ok, &f.stdout, &f.stderr);
                if action != Action::Done {
                    crate::applog::warn(format!(
                        "skill finder: claude {}: exit {}, stdout {}, stderr {}",
                        args.join(" "),
                        f.code,
                        cap_log(&f.stdout),
                        cap_log(&f.stderr)
                    ));
                }
                action
            }
        }
    }

    /// A read: stdout of a run that exited cleanly.
    async fn read(&self, args: &[&str]) -> Result<String, String> {
        match self.run(args, self.quick).await {
            Err(RunError::TimedOut) => Err("claude did not answer in time".to_string()),
            Err(RunError::NotStarted) => Err("claude could not be started".to_string()),
            Ok(f) if f.exit_ok => Ok(f.stdout),
            Ok(f) => {
                crate::applog::warn(format!(
                    "skill finder: claude {}: exit {}, stdout {}, stderr {}",
                    args.join(" "),
                    f.code,
                    cap_log(&f.stdout),
                    cap_log(&f.stderr)
                ));
                Err("claude did not answer as expected".to_string())
            }
        }
    }

    pub async fn version(&self) -> Result<semver::Version, String> {
        let out = self.read(&["--version"]).await?;
        parse_version(&out).ok_or_else(|| "claude did not report a version".to_string())
    }

    /// The plugins installed at user scope.
    pub async fn installed(&self) -> Result<Vec<Installed>, String> {
        let out = self.read(&["plugin", "list", "--json"]).await?;
        let rows = json_array(&out).ok_or_else(|| "claude's plugin list could not be read".to_string())?;
        Ok(rows
            .iter()
            .filter(|r| r.get("scope").and_then(Value::as_str) == Some("user"))
            .filter_map(|r| {
                Some(Installed {
                    id: r.get("id")?.as_str()?.to_string(),
                    enabled: r.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                })
            })
            .collect())
    }

    pub async fn marketplaces(&self) -> Result<Vec<String>, String> {
        let out = self.read(&["plugin", "marketplace", "list", "--json"]).await?;
        let rows =
            json_array(&out).ok_or_else(|| "claude's marketplace list could not be read".to_string())?;
        Ok(rows
            .iter()
            .filter_map(|r| r.get("name").and_then(Value::as_str).map(str::to_string))
            .collect())
    }

    pub async fn add_marketplace(&self, m: Marketplace) -> Action {
        self.act(&["plugin", "marketplace", "add", m.repo, "--scope", "user", "--json"]).await
    }

    pub async fn install(&self, t: &Target) -> Action {
        self.act(&["plugin", "install", &t.id(), "--scope", "user", "--json"]).await
    }

    pub async fn uninstall(&self, t: &Target) -> Action {
        self.act(&["plugin", "uninstall", &t.id(), "--scope", "user", "--json"]).await
    }
}

/// What `claude` is, and what is installed. A version too old for `--json`
/// still gets its lists read, best effort, so installed kits show as added.
pub async fn probe(cli: Option<&ClaudeCli>) -> Probe {
    let Some(cli) = cli else {
        return Probe { state: ClaudeState::Missing, installed: vec![], marketplaces: vec![] };
    };
    let Ok(version) = cli.version().await else {
        return Probe { state: ClaudeState::Unreadable, installed: vec![], marketplaces: vec![] };
    };
    let installed = cli.installed().await;
    let marketplaces = cli.marketplaces().await;
    if !meets_floor(&version) {
        return Probe {
            state: ClaudeState::TooOld { version: version.to_string(), desktop: cli.is_desktop() },
            installed: installed.unwrap_or_default(),
            marketplaces: marketplaces.unwrap_or_default(),
        };
    }
    match (installed, marketplaces) {
        (Ok(installed), Ok(marketplaces)) => Probe {
            state: ClaudeState::Ready { version: version.to_string(), desktop: cli.is_desktop() },
            installed,
            marketplaces,
        },
        _ => Probe { state: ClaudeState::Unreadable, installed: vec![], marketplaces: vec![] },
    }
}

/// The most a log line carries of one stream of CLI output.
pub const LOG_CAP: usize = 2000;

/// `s` trimmed and cut to at most `LOG_CAP` characters, with a marker when
/// it was cut. The raw output goes to the log only, never to the screen.
pub fn cap_log(s: &str) -> String {
    let s = s.trim();
    match s.char_indices().nth(LOG_CAP) {
        Some((end, _)) => format!("{}... (cut)", &s[..end]),
        None => s.to_string(),
    }
}

/// The first whitespace-separated word of the first non-empty line, as a version.
pub fn parse_version(stdout: &str) -> Option<semver::Version> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    semver::Version::parse(line.split_whitespace().next()?).ok()
}

pub fn meets_floor(v: &semver::Version) -> bool {
    semver::Version::parse(MIN_VERSION).is_ok_and(|floor| *v >= floor)
}

/// The last non-empty line, when it is a JSON object. Update notices and
/// other noise come before it.
pub fn last_json_object(stdout: &str) -> Option<Map<String, Value>> {
    let line = stdout.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    match serde_json::from_str::<Value>(line).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The JSON array that starts at the first line beginning with `[`.
pub fn json_array(stdout: &str) -> Option<Vec<Value>> {
    let mut start = None;
    let mut offset = 0;
    for line in stdout.split_inclusive('\n') {
        if line.trim().starts_with('[') {
            start = Some(offset);
            break;
        }
        offset += line.len();
    }
    match serde_json::from_str::<Value>(&stdout[start?..]).ok()? {
        Value::Array(rows) => Some(rows),
        _ => None,
    }
}

/// How a change ended, from the exit code and what was printed.
///
/// A marketplace-declared command that Claude Code displayed but did not run
/// needs a terminal. Two signals say so: the documented one, a failed
/// last-line JSON object carrying a `shownCommand` key, and, as a fallback,
/// the refusal wording ("Run this command now" / "--accept-command") in the
/// output.
pub fn read_action(exit_ok: bool, stdout: &str, stderr: &str) -> Action {
    let object = last_json_object(stdout);
    let outcome_ok = object
        .as_ref()
        .is_some_and(|o| o.get("outcome").and_then(Value::as_str) == Some("ok"));
    let not_ok = !exit_ok || (object.is_some() && !outcome_ok);
    let refused = |s: &str| s.contains("Run this command now") || s.contains("--accept-command");
    let shown = object.as_ref().is_some_and(|o| o.get("shownCommand").is_some());
    if not_ok && (shown || refused(stdout) || refused(stderr)) {
        return Action::NeedsTerminal;
    }
    match object {
        Some(o) => {
            let already =
                o.get("failureCode").and_then(Value::as_str) == Some("already_in_goal_state");
            if outcome_ok || already {
                Action::Done
            } else {
                Action::Failed
            }
        }
        None if exit_ok => Action::Done,
        None => Action::Failed,
    }
}
