//! Plans and runs the Skill Finder's changes to Claude Code. Every write is
//! refused in a development build and when Experimental is off, runs one at
//! a time, and only ever touches a plugin the catalogue names, or one of
//! Anthropic's list: from `claude-plugins-official` and no other marketplace,
//! added only when Rust's own copy of the list holds its name, removed only
//! when Claude Code says it is installed for the user.

use std::sync::atomic::{AtomicBool, Ordering};

use super::catalogue::{
    kit_target, recommended, target, terminal_command, Marketplace, Target, OFFICIAL,
};
use super::claude_plugins::{probe, Action, ClaudeCli, Installed, Probe};
use super::official::{official_list, valid_plugin_name, OfficialPlugin};
use super::{
    add_failed, added, marketplace_failed, needs_terminal, needs_terminal_desktop, remove_failed,
    removed, timed_out, ClaudeState, InstallOutcome, Profile, BUSY, CLAUDE_MISSING, TOO_OLD,
    TOO_OLD_DESKTOP, UNKNOWN_TARGET, UNREADABLE,
};
use crate::skills::source::GithubFoundry;

/// What a change needs: the marketplaces to add first, then the plugins.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub add: Vec<Marketplace>,
    pub install: Vec<Target>,
}

/// The kits a profile recommends that are not installed yet and are still
/// published, with each missing marketplace once.
pub fn plan_profile(p: Profile, installed: &[Installed], known: &[String], absent: &[String]) -> Plan {
    let mut plan = Plan { add: vec![], install: vec![] };
    for kit in recommended(p) {
        let Some(t) = kit_target(kit) else { continue };
        if absent.iter().any(|a| a == kit) || installed.iter().any(|i| i.id == t.id()) {
            continue;
        }
        push_target(&mut plan, t, known);
    }
    plan
}

/// A name that could be in Anthropic's list and is not already a pick.
fn could_be_official(marketplace: &str, plugin: &str) -> bool {
    marketplace == OFFICIAL.name && valid_plugin_name(plugin) && target(marketplace, plugin).is_none()
}

/// What `install_in` needs of Anthropic's list for this request: Rust's own
/// copy (read again when there is none), or nothing when the request is not
/// about the list, so no other request reads it.
pub async fn listed_for(
    source: &GithubFoundry,
    marketplace: &str,
    plugin: &str,
) -> Result<Vec<OfficialPlugin>, String> {
    if !could_be_official(marketplace, plugin) {
        return Ok(vec![]);
    }
    official_list(source, false).await
}

fn official_target(plugin: &str) -> Target {
    Target { plugin: plugin.to_string().into(), marketplace: OFFICIAL }
}

pub fn plan_one(t: Target, known: &[String]) -> Plan {
    let mut plan = Plan { add: vec![], install: vec![] };
    push_target(&mut plan, t, known);
    plan
}

fn push_target(plan: &mut Plan, t: Target, known: &[String]) {
    let needed = !known.iter().any(|k| k == t.marketplace.name)
        && !plan.add.iter().any(|m| m.name == t.marketplace.name);
    if needed {
        plan.add.push(t.marketplace);
    }
    plan.install.push(t);
}

static BUSY_FLAG: AtomicBool = AtomicBool::new(false);

/// Held while a change runs; released on drop.
pub struct Claim(());

pub fn try_claim() -> Option<Claim> {
    BUSY_FLAG.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Claim(()))
}

impl Drop for Claim {
    fn drop(&mut self) {
        BUSY_FLAG.store(false, Ordering::Release);
    }
}

/// A failed add that only a terminal can do.
fn terminal_only(t: &Target, message: String, command: Option<String>) -> InstallOutcome {
    InstallOutcome { needs_terminal: true, ..outcome(t, false, message, command) }
}

fn outcome(t: &Target, ok: bool, message: String, terminal: Option<String>) -> InstallOutcome {
    InstallOutcome {
        plugin: t.plugin.to_string(),
        marketplace: t.marketplace.name.to_string(),
        ok,
        message,
        terminal_command: terminal,
        needs_terminal: false,
    }
}

/// Runs the plan: each marketplace just before the first plugin that needs
/// it. A failed marketplace fails its plugins; a failure never stops the next.
pub async fn run_plan(cli: &ClaudeCli, plan: &Plan) -> Vec<InstallOutcome> {
    let mut tried: Vec<&'static str> = vec![];
    let mut failed: Vec<&'static str> = vec![];
    let mut out = vec![];
    for t in &plan.install {
        let m = t.marketplace;
        let needs_add = plan.add.iter().any(|a| a.name == m.name);
        if needs_add && !tried.contains(&m.name) {
            tried.push(m.name);
            if cli.add_marketplace(m).await != Action::Done {
                failed.push(m.name);
            }
        }
        if failed.contains(&m.name) {
            out.push(outcome(t, false, marketplace_failed(m.repo, &t.plugin), None));
            continue;
        }
        out.push(match cli.install(t).await {
            Action::Done => outcome(t, true, added(&t.plugin), None),
            Action::Failed => outcome(t, false, add_failed(&t.plugin), None),
            Action::TimedOut => outcome(t, false, timed_out(&t.plugin), None),
            Action::NeedsTerminal if cli.is_desktop() => {
                terminal_only(t, needs_terminal_desktop(&t.plugin), None)
            }
            Action::NeedsTerminal => {
                terminal_only(t, needs_terminal(&t.plugin), Some(terminal_command(t)))
            }
        });
    }
    out
}

/// The shared guards: Experimental, then the development build.
fn guard(dev: bool, experimental: bool) -> Result<(), String> {
    crate::experimental::require_on(experimental)?;
    match crate::dev_identity::ai_tools_refusal(dev) {
        Some(sentence) => Err(sentence.to_string()),
        None => Ok(()),
    }
}

/// The claim is held by the caller; this reads what `claude` is.
async fn ready<'a>(cli: Option<&'a ClaudeCli>) -> Result<(&'a ClaudeCli, Probe), String> {
    let Some(cli) = cli else { return Err(CLAUDE_MISSING.to_string()) };
    let p = probe(Some(cli)).await;
    match p.state {
        ClaudeState::TooOld { desktop, .. } => {
            Err(if desktop { TOO_OLD_DESKTOP } else { TOO_OLD }.to_string())
        }
        ClaudeState::Unreadable => Err(UNREADABLE.to_string()),
        ClaudeState::Missing => Err(CLAUDE_MISSING.to_string()),
        ClaudeState::Ready { .. } => Ok((cli, p)),
    }
}

pub async fn install_in(
    cli: Option<&ClaudeCli>,
    marketplace: &str,
    plugin: &str,
    listed: &[OfficialPlugin],
    dev: bool,
    experimental: bool,
) -> Result<InstallOutcome, String> {
    guard(dev, experimental)?;
    let t = target(marketplace, plugin)
        .or_else(|| {
            let held = could_be_official(marketplace, plugin) && listed.iter().any(|p| p.name == plugin);
            held.then(|| official_target(plugin))
        })
        .ok_or_else(|| UNKNOWN_TARGET.to_string())?;
    let _claim = try_claim().ok_or_else(|| BUSY.to_string())?;
    let (cli, p) = ready(cli).await?;
    if p.installed.iter().any(|i| i.id == t.id()) {
        return Ok(outcome(&t, true, added(&t.plugin), None));
    }
    let plan = plan_one(t, &p.marketplaces);
    let mut outcomes = run_plan(cli, &plan).await;
    outcomes.pop().ok_or_else(|| UNKNOWN_TARGET.to_string())
}

pub async fn install_profile_in(
    cli: Option<&ClaudeCli>,
    profile: Profile,
    absent: &[String],
    dev: bool,
    experimental: bool,
) -> Result<Vec<InstallOutcome>, String> {
    guard(dev, experimental)?;
    let _claim = try_claim().ok_or_else(|| BUSY.to_string())?;
    let (cli, p) = ready(cli).await?;
    let plan = plan_profile(profile, &p.installed, &p.marketplaces, absent);
    Ok(run_plan(cli, &plan).await)
}

pub async fn uninstall_in(
    cli: Option<&ClaudeCli>,
    marketplace: &str,
    plugin: &str,
    dev: bool,
    experimental: bool,
) -> Result<InstallOutcome, String> {
    guard(dev, experimental)?;
    let known = target(marketplace, plugin);
    if known.is_none() && !could_be_official(marketplace, plugin) {
        return Err(UNKNOWN_TARGET.to_string());
    }
    let _claim = try_claim().ok_or_else(|| BUSY.to_string())?;
    let (cli, p) = ready(cli).await?;
    let t = match known {
        Some(t) => t,
        None => {
            let t = official_target(plugin);
            if !p.installed.iter().any(|i| i.id == t.id()) {
                return Err(UNKNOWN_TARGET.to_string());
            }
            t
        }
    };
    Ok(match cli.uninstall(&t).await {
        Action::Done => outcome(&t, true, removed(&t.plugin), None),
        Action::TimedOut => outcome(&t, false, timed_out(&t.plugin), None),
        Action::Failed | Action::NeedsTerminal => outcome(&t, false, remove_failed(&t.plugin), None),
    })
}
