//! Velopack auto-update. The app checks the company repository's GitHub
//! Releases on launch and applies updates only when the user asks
//! (restart-to-update), mirroring v1's non-intrusive update prompt. In dev
//! (not Velopack-installed), UpdateManager::new fails and everything here
//! quietly reports "no update".

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;
use velopack::{sources, UpdateCheck, UpdateInfo, UpdateManager};

/// The company repository. Source and releases live together there; the
/// updater reads only its GitHub Releases. Until 2026-09-09 the feed was
/// `AvinAlwis/azure-devops-test-case-manager-v2-releases`; 1.23.3 to
/// 1.23.6 were published to both so every install crossed over, and from
/// 1.23.7 only this repository is published. The old repo is left as it
/// is on purpose - a straggler that has not launched for months still
/// finds 1.23.6 there and moves here.
pub const REPO_URL: &str = "https://github.com/hsenidBiz/phr-tcm";

/// The `latest/download/` mirror. Kept only as a fallback - see `sources`.
pub const RELEASES_URL: &str = "https://github.com/hsenidBiz/phr-tcm/releases/latest/download/";

/// How long one feed check may take before it counts as failed. A working
/// GitHub answered in about 7 s at worst while this was being diagnosed, so
/// 30 s leaves a wide margin without letting a dead connection hang forever
/// (Velopack's own timeout is "never" and `GithubSource` cannot change it).
pub const RECHECK_LIMIT: Duration = Duration::from_secs(30);

/// How long a download may go without reporting progress before it is
/// abandoned. Deliberately NOT a whole-download limit: the delta route
/// reports only once per finished delta, and once more after the deltas are
/// applied, while a full package reports in 5% steps. A slow but healthy
/// connection can therefore go quiet for well over a minute.
pub const STALL_LIMIT: Duration = Duration::from_secs(180);

/// What a bounded call did.
#[derive(Debug, PartialEq, Eq)]
pub enum Within<T> {
    Done(T),
    TimedOut,
    Panicked,
}

/// Runs `f` on its own thread and waits at most `limit` for its result.
///
/// A timed-out thread cannot be cancelled; it is left to finish on its own
/// and its result is dropped. A panic is reported as `Panicked`, not as a
/// timeout, because the closure died rather than stalled.
pub fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Within<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(limit) {
        Ok(v) => Within::Done(v),
        Err(RecvTimeoutError::Timeout) => Within::TimedOut,
        Err(RecvTimeoutError::Disconnected) => Within::Panicked,
    }
}

/// The slowest connection the delta route is expected to survive, in bytes
/// per second.
pub const MIN_RATE_BYTES_PER_SEC: u64 = 20_000;

/// Shown instead of starting a second download while an abandoned one is
/// still alive and holding Velopack's packages lock.
pub const STUCK_DOWNLOAD: &str = "The last update download is still stuck. Close the app completely (including from the system tray) and open it again, then restart to update.";

/// How long a download may stay silent, given what it will fetch.
///
/// # Why it scales
///
/// A full package reports in 5% steps, so `STALL_LIMIT` is enough. The
/// delta route reports nothing until a WHOLE delta has downloaded and been
/// hashed, so the silence before the first percent is the time to fetch the
/// largest delta. That is allowed at `MIN_RATE_BYTES_PER_SEC`, never less
/// than `STALL_LIMIT`.
pub fn stall_limit(deltas: &[u64]) -> Duration {
    let largest = deltas.iter().copied().max().unwrap_or(0);
    STALL_LIMIT.max(Duration::from_secs(largest / MIN_RATE_BYTES_PER_SEC))
}

/// Tracks one download thread against the shared "abandoned" flag.
///
/// `abandoned` is shared by every download (it lives in `UpdateState`);
/// `done` is fresh for each. The thread holds a `DownloadGuard` whose drop
/// sets `done` and then clears `abandoned`, panic or not. `declare_stall`
/// sets `abandoned` and then reads `done`.
///
/// # Why SeqCst closes the race
///
/// Both sides store then load, so in the single total order of SeqCst
/// operations either main sees `done == true` (and clears the flag itself)
/// or main read `done == false`, meaning the thread's drop comes later and
/// its `abandoned.store(false)` lands after main's `store(true)`. Either
/// way the flag cannot stay set once the thread has ended.
#[derive(Default, Clone)]
pub struct DownloadWatch {
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    abandoned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Held by the download thread for its whole life.
pub struct DownloadGuard {
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    abandoned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for DownloadGuard {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::SeqCst;
        self.done.store(true, SeqCst);
        self.abandoned.store(false, SeqCst);
    }
}

impl DownloadWatch {
    /// A watch for a new download: a fresh `done`, the given shared `abandoned`.
    pub fn around(abandoned: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        DownloadWatch { done: Default::default(), abandoned }
    }

    /// Create inside the download thread, before the download starts.
    pub fn guard(&self) -> DownloadGuard {
        DownloadGuard { done: self.done.clone(), abandoned: self.abandoned.clone() }
    }

    /// The download went silent and is being left behind.
    pub fn declare_stall(&self) {
        use std::sync::atomic::Ordering::SeqCst;
        self.abandoned.store(true, SeqCst);
        if self.done.load(SeqCst) {
            self.abandoned.store(false, SeqCst);
        }
    }

    pub fn is_abandoned(&self) -> bool {
        self.abandoned.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// `stall_limit` for the plan in hand: the deltas count only while patching.
pub fn stall_limit_for(plan: &ProgressPlan) -> Duration {
    if plan.patching() {
        stall_limit(&plan.deltas)
    } else {
        STALL_LIMIT
    }
}

/// How a progress stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpEnd {
    /// The sender was dropped: the download call returned.
    Finished,
    /// Nothing arrived for the whole stall limit while the sender lived.
    Stalled,
}

/// Feeds each percent from `rx` to `on_percent` until the sender drops or
/// `stall` passes with no value. Every value restarts the clock.
///
/// The download runs on its own thread with an unbounded channel, so slow
/// reporting here never throttles Velopack's read loop.
pub fn pump_until_stall(rx: Receiver<i16>, stall: Duration, mut on_percent: impl FnMut(i16)) -> PumpEnd {
    loop {
        match rx.recv_timeout(stall) {
            Ok(p) => on_percent(p),
            Err(RecvTimeoutError::Disconnected) => return PumpEnd::Finished,
            Err(RecvTimeoutError::Timeout) => return PumpEnd::Stalled,
        }
    }
}

#[derive(Default)]
pub struct UpdateState {
    pub pending: Mutex<Option<UpdateInfo>>,
    /// Set while a download abandoned after a stall is still running. That
    /// thread holds Velopack's packages lock, so a retry would only fail on
    /// the lock; it clears itself when the thread finally ends.
    pub abandoned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Where to look for releases, in the order they are tried.
///
/// # Why the GitHub API comes first
///
/// `latest/download/` is a MOVING pointer, and a download takes two
/// requests through it: one for the feed, one for the package. Those two
/// can disagree. Measured on 2026-08-01, minutes after 1.18.10 was
/// published: a client fetched a feed still naming 1.18.9, then asked
/// `latest/download/...1.18.9-full.nupkg` and got a 404, because `latest`
/// had already moved on and 1.18.9's asset only exists under 1.18.9's own
/// release. Re-checking immediately before the download (1.18.4) narrowed
/// that window but could not close it - both requests still go through the
/// same moving pointer, and the feed is served through a cache.
///
/// `GithubSource` reads the releases list from the API and downloads each
/// asset from ITS OWN release's url, which never moves. A feed one release
/// behind then downloads a file that still exists instead of 404ing.
///
/// The old mirror stays as a second try: it needs only github.com, so a
/// network that allows the site but blocks `api.github.com` keeps working
/// exactly as well as it did before.
///
/// Built from `source_plan`, so the tested plan is what actually runs.
pub fn sources(beta: bool) -> Vec<(&'static str, Box<dyn sources::UpdateSource>)> {
    source_plan(beta)
        .into_iter()
        .map(|(name, prerelease)| -> (&'static str, Box<dyn sources::UpdateSource>) {
            if name == GITHUB_API {
                // No token: hsenidBiz/phr-tcm is public (checked 2026-09-08: gh
                // repo view --json isPrivate -> false) and MUST stay so - both
                // sources are this host, so a private repo takes every install
                // to FEED_UNREACHABLE. This ships to machines we do not
                // control; there is nothing safe to embed.
                //
                // `prerelease` (the plan's reading of `beta`) adds prereleases
                // - the Settings switch; stable installs never see a beta.
                (name, Box::new(sources::GithubSource::new(REPO_URL, None, prerelease)))
            } else {
                // The mirror takes no prerelease flag: GitHub points
                // `latest/download` at the newest non-prerelease, so it
                // never serves a beta whatever the plan says.
                (name, Box::new(sources::HttpSource::new(RELEASES_URL)))
            }
        })
        .collect()
}

const GITHUB_API: &str = "github api";
const LATEST_DOWNLOAD: &str = "latest/download";

/// Each source's name and whether it reads prereleases (betas), in the
/// order they are tried. Pure, so the beta switch's effect is tested -
/// and `sources` is built from it, so the test covers what runs.
pub fn source_plan(beta: bool) -> Vec<(&'static str, bool)> {
    vec![(GITHUB_API, beta), (LATEST_DOWNLOAD, false)]
}

/// One manager per reachable source. Empty means "not a Velopack install"
/// (a dev build), which is the app's cue to offer no update UX at all.
fn managers(beta: bool) -> Vec<(&'static str, UpdateManager)> {
    sources(beta)
        .into_iter()
        .filter_map(|(name, src)| UpdateManager::new_boxed(src, None, None).ok().map(|um| (name, um)))
        .collect()
}

/// The outcome of an update check - all THREE of them.
///
/// This used to be an Option, so "a newer version exists", "you are up to
/// date", "this build cannot update itself" and "the feed was unreachable"
/// collapsed into two answers. The app told the last two "You are on the
/// latest version", which is a claim it had not checked and could not make.
#[derive(Debug, Default, Clone, serde::Serialize, specta::Type)]
pub struct UpdateStatus {
    /// The newer version, when there is one.
    pub available: Option<String>,
    /// Why no check happened. When this is set, `available` being None
    /// means "unknown", NOT "up to date".
    pub blocked: Option<String>,
    /// A version a previous "Restart to update" tried and failed to reach.
    ///
    /// The apply happens after this process has exited, so the only way
    /// the app can know it failed is forensically: `note_attempt` records
    /// the target version just before the hand-off, and the next launch
    /// finds itself still on the old version. Without this the failure is
    /// invisible - the app restarts, the banner comes back, and the user
    /// is left to wonder whether clicking it did anything at all.
    pub failed_attempt: Option<String>,
}

/// The file that remembers what the last "Restart to update" aimed for.
const ATTEMPT_FILE: &str = "update-attempt.txt";

/// Records that this process is about to hand off to Update.exe to become
/// `version`. Written just before the hand-off; read by the NEXT launch.
pub fn note_attempt(data_dir: &std::path::Path, version: &str) {
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(data_dir.join(ATTEMPT_FILE), version);
}

/// The version the previous apply tried and failed to reach, if any.
///
/// "Failed" is judged by outcome, not by error codes: the marker names a
/// version strictly newer than the one now running, so the hand-off to
/// Update.exe cannot have worked. A marker the app has caught up with (or
/// one that does not parse) is deleted; a failed one is KEPT, so the
/// explanation survives further restarts until an update actually lands -
/// the next `note_attempt` overwrites it anyway.
pub fn failed_attempt(data_dir: &std::path::Path, running: &str) -> Option<String> {
    let path = data_dir.join(ATTEMPT_FILE);
    let target = std::fs::read_to_string(&path).ok()?;
    let target = target.trim().to_string();
    match (parse_version(&target), parse_version(running)) {
        (Some(t), Some(r)) if t > r => Some(target),
        _ => {
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

/// A version as Velopack orders it: semver, so `1.26.0-beta.2` sits
/// between `1.26.0-beta.1` and `1.26.0`. Anything else is None - a marker
/// this cannot read is not worth alarming anyone over.
pub fn parse_version(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v.trim()).ok()
}

/// Whether `v` is a beta build (`X.Y.Z-beta.N`).
pub fn is_beta(v: &str) -> bool {
    parse_version(v).is_some_and(|p| p.pre.as_str().starts_with("beta."))
}

/// A source could not be reached.
///
/// Velopack's own error is `error sending request for url (https://...)` -
/// the feed URL and nothing actionable. It goes to the log, where a bug
/// report can find it; this is what the person in front of the app gets.
/// Lowercase because `updateToast.ts` renders it after "Could not check
/// for updates: ".
pub const FEED_UNREACHABLE: &str =
    "the update server could not be reached. Check your internet connection and try again. Settings → Logs has the details.";

/// The feed parsed but named no package. Not a network problem, so it gets
/// its own wording rather than advice about connections.
pub const FEED_EMPTY: &str = "the update feed listed no releases.";

/// What one source said when asked.
///
/// `Failed` carries USER-FACING prose, not the underlying error - the raw
/// error is logged at the point it happens, and `resolve` puts this
/// straight into `blocked`.
pub enum Attempt {
    Available(Box<UpdateInfo>),
    UpToDate,
    Failed(String),
}

/// What one source's answer means. `RemoteIsEmpty` is a failed attempt, not
/// "up to date", so the next source is asked - see `check`.
pub fn attempt_from(name: &str, r: Result<UpdateCheck, velopack::Error>) -> Attempt {
    match r {
        Ok(UpdateCheck::UpdateAvailable(info)) => Attempt::Available(info),
        // The feed parsed but named no `Full` asset - not the same as
        // "checked and you're current". Treat it as a failed attempt so
        // `resolve` falls through to the next source instead of telling
        // someone whose feed just came back empty that they're up to
        // date, a claim this has not actually verified.
        Ok(UpdateCheck::RemoteIsEmpty) => Attempt::Failed(FEED_EMPTY.into()),
        Ok(_) => Attempt::UpToDate,
        Err(e) => {
            crate::applog::warn(format!("update check failed via {name}: {e}"));
            Attempt::Failed(FEED_UNREACHABLE.into())
        }
    }
}

/// Ask each source in turn, stopping at the first that answers.
///
/// A source that ANSWERS settles it, whichever way it answers - "you are up
/// to date" is a real answer and the fallback is not asked to second-guess
/// it. Only a source that could not be reached moves on to the next.
pub fn check(state: &UpdateState, beta: bool) -> UpdateStatus {
    let mut attempts = Vec::new();
    for (name, um) in managers(beta) {
        let probe = um.clone();
        let a = match within(RECHECK_LIMIT, move || probe.check_for_updates()) {
            Within::Done(r) => attempt_from(name, r),
            Within::TimedOut => {
                crate::applog::warn(format!("update check timed out via {name}"));
                Attempt::Failed(FEED_UNREACHABLE.into())
            }
            Within::Panicked => {
                crate::applog::warn(format!("update check panicked via {name}"));
                Attempt::Failed(FEED_UNREACHABLE.into())
            }
        };
        let stop = !matches!(a, Attempt::Failed(_));
        attempts.push((name, a));
        if stop {
            break;
        }
    }
    resolve(attempts, state)
}

/// The status a run of attempts adds up to. Pure, so the four-way split
/// (no attempts / an update / up to date / unreachable) is testable
/// without an install.
pub fn resolve(attempts: Vec<(&'static str, Attempt)>, state: &UpdateState) -> UpdateStatus {
    if attempts.is_empty() {
        return UpdateStatus {
            blocked: Some("This build does not update itself - it was not installed by the installer.".into()),
            ..UpdateStatus::default()
        };
    }
    let mut last = None;
    for (_, a) in attempts {
        match a {
            Attempt::Available(info) => {
                let version = info.TargetFullRelease.Version.clone();
                *state.pending.lock().unwrap() = Some(*info);
                return UpdateStatus { available: Some(version), ..UpdateStatus::default() };
            }
            Attempt::UpToDate => return UpdateStatus::default(),
            Attempt::Failed(e) => last = Some(e),
        }
    }
    UpdateStatus {
        blocked: Some(last.unwrap_or_else(|| "no source answered.".into())),
        ..UpdateStatus::default()
    }
}

/// How far a download has got, as the app reports it to the user.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// 0-100, straight from Velopack.
    pub percent: i16,
    /// Bytes, DERIVED from `percent` (see `bytes_at`) - not a byte counter.
    pub downloaded: u64,
    /// Bytes, exact: the size the release feed gives for what is being
    /// downloaded - the deltas when Velopack patches, else the package.
    pub total: u64,
}

/// What a download will fetch, and how its percentages turn into bytes.
///
/// Velopack patches when the update names a base release and at least one
/// delta (`download_updates` in its `manager.rs`), and then downloads only
/// the deltas - 4.1 MB where the package is 14.9. That route reports no
/// byte progress: 0 before, `floor(i / n * 70)` after each of `n` deltas,
/// 70 once they are all down and 100 once they are applied. If a delta will
/// not apply it falls back to the full package, whose progress comes in
/// steps of 5 from its own downloader; a percentage the delta route never
/// sends is how that is noticed, and from then on the full package's size
/// is the total.
pub struct ProgressPlan {
    full: u64,
    deltas: Vec<u64>,
    fell_back: bool,
}

impl ProgressPlan {
    pub fn for_update(info: &UpdateInfo) -> Self {
        let deltas = if info.BaseRelease.is_some() {
            info.DeltasToTarget.iter().map(|d| d.Size).collect()
        } else {
            vec![]
        };
        ProgressPlan { full: info.TargetFullRelease.Size, deltas, fell_back: false }
    }

    fn patching(&self) -> bool {
        !self.deltas.is_empty() && !self.fell_back
    }

    /// The bytes this download fetches, as it stands.
    pub fn total(&self) -> u64 {
        if self.patching() {
            self.deltas.iter().fold(0u64, |a, &d| a.saturating_add(d))
        } else {
            self.full
        }
    }

    /// Whether the delta route can send `percent`.
    fn delta_step(&self, percent: i16) -> bool {
        let n = self.deltas.len();
        percent == 70 || percent == 100 || (0..n).any(|i| (i as f64 / n as f64 * 70.0) as i16 == percent)
    }

    pub fn at(&mut self, percent: i16) -> Progress {
        if self.patching() && !self.delta_step(percent) {
            self.fell_back = true;
        }
        let total = self.total();
        let downloaded = if self.patching() {
            // The deltas are down at 70; below it, 70 is the whole of them.
            bytes_at(((i32::from(percent.clamp(0, 70)) * 100) / 70) as i16, total)
        } else {
            bytes_at(percent, total)
        };
        Progress { percent, downloaded, total }
    }
}

/// The byte figure behind a percentage of a known total.
///
/// Velopack's downloader counts real bytes but only reports whole percent
/// floored to the nearest 5 (`download.rs`), so this is a lower bound that
/// can lag the true count by up to 5% of the package. The TOTAL is exact -
/// it comes from the feed, not from this - which is what makes the pair
/// worth showing: "12.5 MB of 24.8 MB" is honest about the destination even
/// when the numerator is stepping.
pub fn bytes_at(percent: i16, total: u64) -> u64 {
    let p = percent.clamp(0, 100) as u64;
    // Multiply before dividing: `total / 100 * p` throws away the remainder
    // on every package whose size is not a multiple of 100.
    (total / 100).saturating_mul(p) + (total % 100) * p / 100
}

/// Download the pending update and restart into it.
///
/// `on_progress` is called from the download thread as well as from this
/// one, so it has to be cheap and thread-safe - emitting a Tauri event is
/// both. It is always called at least twice: once at 0% (which is how the
/// UI learns the size before a single byte lands) and once at 100% before
/// the restart, so a package that was already on disk still resolves the
/// bar instead of leaving it stuck at zero.
///
/// # Why this asks the feed again instead of trusting `pending`
///
/// The stored `UpdateInfo` can be an hour old - the check runs hourly and
/// the banner then sits there until someone notices it - so the version it
/// names may already have been superseded. Re-asking costs one request.
///
/// It is no longer load-bearing the way it was in 1.18.4, when it was the
/// only defence against `latest/download/` moving out from under a stale
/// banner. `sources` explains why that defence could never be complete and
/// what replaced it.
///
/// # Why each source gets its own attempt
///
/// A source that can find the feed but not the package is exactly the 404
/// that started all this. Trying the next source with the same
/// `UpdateInfo` costs one more request and turns that into a download that
/// works, because the two sources resolve the same filename differently.
///
/// # Limits
///
/// Velopack never times a request out, so this does: the re-check gives up
/// after `RECHECK_LIMIT`, and a download that reports no progress for
/// `STALL_LIMIT` is abandoned. A stalled download ends the whole attempt
/// instead of moving to the next source, because the abandoned one may
/// still be writing into the same packages folder.
pub fn download_and_apply(
    state: &UpdateState,
    data_dir: Option<std::path::PathBuf>,
    beta: bool,
    on_progress: impl Fn(Progress) + Send + Sync + 'static,
) -> Result<(), String> {
    if state.abandoned.load(std::sync::atomic::Ordering::SeqCst) {
        crate::applog::warn("update: refused, an abandoned download is still running");
        return Err(STUCK_DOWNLOAD.into());
    }
    let mans = managers(beta);
    if mans.is_empty() {
        return Err("not a Velopack install".into());
    }

    crate::applog::info(format!("update: starting ({} sources, beta={beta})", mans.len()));
    let report = std::sync::Arc::new(on_progress);
    let mut last = String::new();
    for (name, um) in mans {
        match try_source(name, &um, state, data_dir.as_deref(), &report) {
            Ok(()) => return Ok(()), // never returns: the app restarts
            Err(Refusal::UpToDate) => {
                *state.pending.lock().unwrap() = None;
                return Err("This build is already up to date.".into());
            }
            Err(Refusal::Failed(e)) => {
                crate::applog::warn(format!("update via {name} failed: {e}"));
                last = e;
            }
            Err(Refusal::Stalled(e)) => return Err(e),
        }
    }
    Err(last)
}

/// Why one source did not produce a running new version.
enum Refusal {
    /// The feed says there is nothing newer. Every source would say the
    /// same, so this stops the loop instead of continuing it.
    UpToDate,
    Failed(String),
    /// The download went silent and was abandoned. Ends the whole attempt:
    /// the abandoned download may still be writing into the packages
    /// folder, so another source must not start beside it.
    Stalled(String),
}

fn try_source(
    name: &str,
    um: &UpdateManager,
    state: &UpdateState,
    data_dir: Option<&std::path::Path>,
    report: &std::sync::Arc<impl Fn(Progress) + Send + Sync + 'static>,
) -> Result<(), Refusal> {
    crate::applog::info(format!("update: re-checking via {name}"));
    let could_not_start = || Refusal::Failed("the update could not be started - check for updates again.".into());
    let probe = um.clone();
    let info = match within(RECHECK_LIMIT, move || probe.check_for_updates()) {
        Within::Done(Ok(UpdateCheck::UpdateAvailable(fresh))) => {
            let fresh = *fresh;
            *state.pending.lock().unwrap() = Some(fresh.clone());
            fresh
        }
        // Already current - someone updated this install another way, or
        // the release was pulled. Saying so is better than downloading
        // nothing and calling it a failure.
        Within::Done(Ok(_)) => return Err(Refusal::UpToDate),
        // A re-check that could not run is not itself a reason to refuse.
        // Fall back to what the banner was built from and let the download
        // report its own problem.
        Within::Done(Err(e)) => {
            crate::applog::warn(format!("re-check before update failed: {e}"));
            state.pending.lock().unwrap().clone().ok_or_else(could_not_start)?
        }
        Within::TimedOut => {
            crate::applog::warn(format!(
                "update: re-check via {name} timed out after {} s; using the release the banner found",
                RECHECK_LIMIT.as_secs()
            ));
            state.pending.lock().unwrap().clone().ok_or_else(could_not_start)?
        }
        Within::Panicked => {
            crate::applog::warn(format!(
                "update: re-check via {name} panicked; using the release the banner found"
            ));
            state.pending.lock().unwrap().clone().ok_or_else(could_not_start)?
        }
    };

    // Name the version in both failures. "http 404" on its own cannot tell
    // you whether the feed is unreachable or whether it moved out from
    // under a stale banner, and that distinction is the whole bug above.
    let version = info.TargetFullRelease.Version.clone();
    let plan = std::sync::Arc::new(std::sync::Mutex::new(ProgressPlan::for_update(&info)));
    let total = plan.lock().unwrap().total();

    let stall = stall_limit_for(&plan.lock().unwrap());
    crate::applog::info(format!(
        "update: downloading {version} via {name} ({total} bytes, stall limit {} s)",
        stall.as_secs()
    ));
    report(Progress { percent: 0, downloaded: 0, total });

    // Velopack sends percentages synchronously from inside the read loop, so
    // anything slow on the receiving end would throttle the download itself.
    // The download therefore runs on its own thread, owning the sender, and
    // this thread drains the (unbounded) channel and watches for a stall.
    let (tx, rx) = std::sync::mpsc::channel::<i16>();
    let watch = DownloadWatch::around(std::sync::Arc::clone(&state.abandoned));
    let download = {
        let um = um.clone();
        let info = info.clone();
        let guard = watch.guard();
        std::thread::spawn(move || {
            // Dropped when the thread ends, however it ends.
            let _guard = guard;
            um.download_updates(&info, Some(tx))
        })
    };
    let end = pump_until_stall(rx, stall, |percent| {
        let progress = plan.lock().unwrap().at(percent);
        report(progress);
    });
    let message = format!(
        "version {version} could not be downloaded. Check your internet connection and try again. Settings → Logs has the details."
    );
    if end == PumpEnd::Stalled {
        // Not joined: it is stuck, and cannot be cancelled.
        watch.declare_stall();
        crate::applog::warn(format!(
            "update: no download progress for {} s on {version} via {name}; giving up",
            stall.as_secs()
        ));
        return Err(Refusal::Stalled(message));
    }
    match download.join() {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            crate::applog::warn(format!("downloading {version} failed: {e}"));
            return Err(Refusal::Failed(message));
        }
        Err(_) => {
            crate::applog::warn(format!("downloading {version} failed: the download thread panicked"));
            return Err(Refusal::Failed(message));
        }
    }
    crate::applog::info(format!("update: downloaded {version}"));

    let total = plan.lock().unwrap().total();
    report(Progress { percent: 100, downloaded: total, total });
    // The last thing written before the hand-off: if the next launch is
    // still older than this version, the apply below must have failed - a
    // fact that process can learn no other way, because this one is about
    // to exit and Update.exe reports its failures only to its own log.
    if let Some(dir) = data_dir {
        note_attempt(dir, &version);
    }
    // The restart below may end this process without the exit event.
    crate::cache::flush();
    // The package is on disk now, so a failure here is not something the
    // next source could fix - but it is still reported as one failure among
    // the sources rather than specially, because the caller's job is only to
    // say what went wrong.
    crate::applog::info(format!("update: applying {version}"));
    um.apply_updates_and_restart(&info.TargetFullRelease)
        .map_err(|e| {
            crate::applog::warn(format!("applying {version} failed: {e}"));
            Refusal::Failed(format!(
                "version {version} downloaded but could not be installed. Restart the app and try again. Settings → Logs has the details."
            ))
        })
}
