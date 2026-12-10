//! Starts the game through `bin\launch.ps1` and follows it until it ends.

use crate::shaders::{self, Outcome, PRELOAD_ENV};
use crate::zips::scrub;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STDERR_KEPT: usize = 40;
const BUILD_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub finished: u64,
    pub total: u64,
    pub eta_seconds: Option<u64>,
}

/// The `status` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: &'static str,
    pub message: String,
    /// The status is the shader build's, not the game's.
    pub build: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
}

impl Status {
    fn game(state: &'static str, message: String) -> Self {
        Status { state, message, build: false, progress: None }
    }

    fn build(state: &'static str, message: String, progress: Option<Progress>) -> Self {
        Status { state, message, build: true, progress }
    }
}

#[derive(Clone, Copy)]
enum Active {
    Game(u32),
    Build(u32),
    Clearing,
    Updating,
    /// Installing another build, or switching to one.
    Installing,
}

/// What the package is busy with: the game, a shader build, clearing the cache, an update or a
/// build install, one at a time.
#[derive(Default)]
pub struct Runner {
    active: Mutex<Option<Active>>,
    stopping: AtomicBool,
}

impl Runner {
    /// The game is running (not a shader build).
    pub fn running(&self) -> bool {
        matches!(*self.active.lock().unwrap(), Some(Active::Game(_)))
    }

    pub fn building(&self) -> bool {
        matches!(*self.active.lock().unwrap(), Some(Active::Build(_)))
    }

    /// An update, a roll back, a build install or a switch.
    pub fn updating(&self) -> bool {
        matches!(*self.active.lock().unwrap(), Some(Active::Updating | Active::Installing))
    }

    fn claim(self: &Arc<Self>, what: Active) -> Result<BusyGuard, String> {
        let mut active = self.active.lock().unwrap();
        idle(&active)?;
        *active = Some(what);
        Ok(BusyGuard(self.clone()))
    }

    /// Holds the runner busy until the returned guard is dropped.
    pub fn claim_clearing(self: &Arc<Self>) -> Result<BusyGuard, String> {
        self.claim(Active::Clearing)
    }

    /// Holds the runner busy until the returned guard is dropped.
    pub fn claim_updating(self: &Arc<Self>) -> Result<BusyGuard, String> {
        self.claim(Active::Updating)
    }

    /// Holds the runner busy until the returned guard is dropped.
    pub fn claim_installing(self: &Arc<Self>) -> Result<BusyGuard, String> {
        self.claim(Active::Installing)
    }
}

pub struct BusyGuard(Arc<Runner>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        *self.0.active.lock().unwrap() = None;
    }
}

fn idle(active: &Option<Active>) -> Result<(), String> {
    match active {
        None => Ok(()),
        Some(Active::Game(_)) => Err("The game is already running.".into()),
        Some(Active::Build(_)) => Err("Shaders are being built: stop that first.".into()),
        Some(Active::Clearing) => Err("The shader cache is being cleared.".into()),
        Some(Active::Updating) => Err("An update is being installed.".into()),
        Some(Active::Installing) => Err("A build is being installed.".into()),
    }
}

fn each_line(from: impl Read, mut f: impl FnMut(String)) {
    for line in BufReader::new(from).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line).trim_end().to_string();
        if !line.is_empty() {
            f(line);
        }
    }
}

fn said(stderr: &[String]) -> String {
    let said: Vec<&str> = stderr
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('+') && !(l.starts_with("At ") && l.contains(" char:")))
        .collect();
    let tail = said[said.len().saturating_sub(3)..].join(" ");
    if tail.is_empty() { String::new() } else { format!(": {}", tail.trim_end_matches('.')) }
}

/// The message for a launch that failed: PowerShell prints a thrown message first, then
/// `At <script>:<line> char:<n>` and `+ ...` lines, which say nothing to a player.
pub fn failure(code: Option<i32>, stderr: &[String]) -> String {
    let code = code.map_or("unknown".to_string(), |c| c.to_string());
    format!("The game ended with exit code {code}{}. See logs\\play.log for details.", said(stderr))
}

/// The message for a build that ended without a `preload:` line saying how.
pub fn build_failure(code: Option<i32>, stderr: &[String]) -> String {
    let log = shaders::BUILD_LOG;
    match code {
        Some(0) => format!("The shader build ended without saying it was done. See logs\\{log} for details."),
        code => {
            let code = code.map_or("unknown".to_string(), |c| c.to_string());
            format!("The shader build ended with exit code {code}{}. See logs\\{log} for details.", said(stderr))
        }
    }
}

fn launch_command(root: &Path, console: &str, intro: bool) -> Command {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(root.join("bin").join("launch.ps1"));
    if console == "s" {
        cmd.arg("-SeriesS");
    }
    if intro {
        cmd.arg("-Intro");
    }
    cmd.current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn keep_stderr(child: &mut Child) -> JoinHandle<Vec<String>> {
    let stderr = child.stderr.take();
    std::thread::spawn(move || {
        let mut kept: Vec<String> = Vec::new();
        if let Some(stderr) = stderr {
            each_line(stderr, |line| {
                if kept.len() == STDERR_KEPT {
                    kept.remove(0);
                }
                kept.push(line);
            });
        }
        kept
    })
}

/// Spawns launch.ps1 and reports through `emit` until it ends. The caller has checked the
/// package and the game folder.
pub fn start<E>(emit: E, root: &Path, runner: Arc<Runner>, console: &str, intro: bool) -> Result<(), String>
where
    E: Fn(Status) + Send + 'static,
{
    let mut active = runner.active.lock().unwrap();
    idle(&active)?;
    let child = launch_command(root, console, intro).spawn().map_err(|e| format!("Could not start PowerShell: {e}"))?;
    *active = Some(Active::Game(child.id()));
    runner.stopping.store(false, Ordering::SeqCst);
    drop(active);
    emit(Status::game("running", "Starting the game".into()));
    let logs = root.join("logs");
    std::thread::spawn(move || watch(emit, runner, child, logs));
    Ok(())
}

/// launch.ps1 sends larp.exe's error output to logs\play.log.err and appends it to play.log when
/// larp.exe ends. Stop ends the script first, so the launcher does that step in its place.
fn join_error_log(logs: &Path) {
    let err = logs.join(shaders::PLAY_LOG_ERR);
    // larp.exe's handles can outlive a `taskkill /T` by a moment.
    for _ in 0..30 {
        let Ok(bytes) = std::fs::read(&err) else { return };
        let appended = OpenOptions::new().append(true).create(true).open(logs.join(shaders::PLAY_LOG)).and_then(|mut log| log.write_all(&bytes));
        if appended.is_ok() && std::fs::remove_file(&err).is_ok() {
            return;
        }
        if appended.is_ok() {
            let _ = std::fs::write(&err, b"");
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn watch(emit: impl Fn(Status), runner: Arc<Runner>, mut child: Child, logs: PathBuf) {
    let errors = keep_stderr(&mut child);
    if let Some(stdout) = child.stdout.take() {
        each_line(stdout, |line| emit(Status::game("running", scrub(line.trim()))));
    }
    let status = child.wait();
    let errors = errors.join().unwrap_or_default();
    join_error_log(&logs);
    *runner.active.lock().unwrap() = None;
    let (state, message) = if runner.stopping.swap(false, Ordering::SeqCst) {
        ("idle", "Stopped".to_string())
    } else {
        match status {
            Ok(s) if s.success() => ("idle", "Ready".to_string()),
            Ok(s) => ("error", scrub(&failure(s.code(), &errors))),
            Err(e) => ("error", format!("Lost track of the game: {e}")),
        }
    };
    emit(Status::game(state, message));
}

/// Runs launch.ps1 with `RX6800_PRELOAD=1`, so larp.exe builds the listed shaders and pipelines
/// without starting the game, following its `preload:` lines in logs\play.log. The earlier
/// play.log is kept and the build's ends up in logs\shader-build.log.
pub fn build<E>(emit: E, root: &Path, runner: Arc<Runner>, console: &str, intro: bool) -> Result<(), String>
where
    E: Fn(Status) + Send + 'static,
{
    let mut active = runner.active.lock().unwrap();
    idle(&active)?;
    let logs = root.join("logs");
    shaders::set_aside(&logs).map_err(|e| scrub(&e))?;
    let mut cmd = launch_command(root, console, intro);
    cmd.env(PRELOAD_ENV, "1");
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = shaders::restore(&logs);
            return Err(format!("Could not start PowerShell: {e}"));
        }
    };
    *active = Some(Active::Build(child.id()));
    runner.stopping.store(false, Ordering::SeqCst);
    drop(active);
    emit(Status::build("building", "Building shaders".into(), None));
    std::thread::spawn(move || watch_build(emit, runner, child, logs));
    Ok(())
}

fn watch_build(emit: impl Fn(Status), runner: Arc<Runner>, mut child: Child, logs: PathBuf) {
    let errors = keep_stderr(&mut child);
    let stdout = child.stdout.take();
    let drain = std::thread::spawn(move || {
        if let Some(stdout) = stdout {
            each_line(stdout, |_| {});
        }
    });
    let play = logs.join(shaders::PLAY_LOG);
    let mut follower = shaders::Follower::default();
    let mut outcome = Outcome::default();
    let mut shown = None;
    let status = loop {
        let now = Instant::now();
        for line in follower.poll(&play) {
            outcome.take(&line, now);
        }
        if let Some((finished, total)) = outcome.progress {
            let progress = Progress { finished, total, eta_seconds: outcome.eta(now) };
            if shown != Some((finished, total, progress.eta_seconds)) {
                shown = Some((finished, total, progress.eta_seconds));
                emit(Status::build("building", "Building shaders".into(), Some(progress)));
            }
        }
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Ok(None) => std::thread::sleep(BUILD_POLL),
            Err(e) => break Err(e),
        }
    };
    let _ = drain.join();
    let errors = errors.join().unwrap_or_default();
    let now = Instant::now();
    for line in follower.poll(&play) {
        outcome.take(&line, now);
    }
    outcome.take(&follower.rest(), now);
    join_error_log(&logs);
    let restored = shaders::restore(&logs);
    let stopped = runner.stopping.swap(false, Ordering::SeqCst);
    let (state, mut message) = match (outcome.end.as_ref().and_then(shaders::end_message), stopped, status) {
        (Some(end), _, _) => end,
        (None, true, _) => ("idle", "Stopped. The shaders built so far are kept: Build shaders goes on from there.".to_string()),
        (None, false, Ok(s)) => ("error", build_failure(s.code(), &errors)),
        (None, false, Err(e)) => ("error", format!("Lost track of the shader build: {e}")),
    };
    if let Err(e) = restored {
        message = format!("{message} The earlier play.log could not be put back ({e}); the launcher tries again at its next build or start.");
    }
    *runner.active.lock().unwrap() = None;
    emit(Status::build(state, scrub(&message), None));
}

/// Ends launch.ps1 and everything it started: the game or a shader build.
pub fn stop(runner: &Runner) {
    let pid = match *runner.active.lock().unwrap() {
        Some(Active::Game(pid) | Active::Build(pid)) => pid,
        _ => return,
    };
    runner.stopping.store(true, Ordering::SeqCst);
    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(CREATE_NO_WINDOW).status();
}

/// Stops a shader build and waits until its watcher has put play.log back, at most `limit`.
/// For the launcher's exit: a build left running would keep the graphics card busy with no
/// window to stop it.
pub fn stop_build_and_wait(runner: &Runner, limit: Duration) {
    if !runner.building() {
        return;
    }
    stop(runner);
    let started = Instant::now();
    while runner.building() && started.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::tests::temp_root;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn failure_keeps_the_thrown_message() {
        let stderr: Vec<String> = [
            "C:\\pkg\\options.ini: frame_rate is default, 30, 40 or 60, not 99",
            "At C:\\pkg\\bin\\launch.ps1:33 char:5",
            "+     throw \"${ini}: frame_rate is default, 30, 40 or 60, not $($opt[' ...",
            "+     ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~",
            "    + CategoryInfo          : OperationStopped: (...) [], RuntimeException",
            "    + FullyQualifiedErrorId : C:\\pkg\\options.ini: frame_rate is default",
        ]
        .map(String::from)
        .into();
        assert_eq!(
            failure(Some(1), &stderr),
            "The game ended with exit code 1: C:\\pkg\\options.ini: frame_rate is default, 30, 40 or 60, not 99. See logs\\play.log for details."
        );
        assert_eq!(failure(Some(-1073741819), &[]), "The game ended with exit code -1073741819. See logs\\play.log for details.");
    }

    #[test]
    fn stop_ends_the_script_as_stopped() {
        let root = temp_root("stop");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "Write-Host up\r\nStart-Sleep -Seconds 60\r\n").unwrap();
        let (tx, rx) = mpsc::channel();
        let runner = Arc::new(Runner::default());
        start(move |s| tx.send(s).unwrap(), &root, runner.clone(), "x", false).unwrap();
        assert!(start(|_| {}, &root, runner.clone(), "x", false).is_err());
        while rx.recv_timeout(Duration::from_secs(30)).unwrap().message != "up" {}
        stop(&runner);
        let last = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((last.state, last.message.as_str()), ("idle", "Stopped"));
        assert!(!runner.running());
    }

    #[test]
    fn stop_joins_the_error_log_the_script_left() {
        let root = temp_root("stop-err");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let script = "$logs = Join-Path (Split-Path -Parent $PSScriptRoot) 'logs'\r\nNew-Item -ItemType Directory -Force $logs | Out-Null\r\nSet-Content (Join-Path $logs 'play.log') 'out'\r\nSet-Content (Join-Path $logs 'play.log.err') 'err'\r\nWrite-Host up\r\nStart-Sleep -Seconds 60\r\n";
        std::fs::write(root.join("bin").join("launch.ps1"), script).unwrap();
        let (tx, rx) = mpsc::channel();
        let runner = Arc::new(Runner::default());
        start(move |s| tx.send(s).unwrap(), &root, runner.clone(), "x", false).unwrap();
        while rx.recv_timeout(Duration::from_secs(30)).unwrap().message != "up" {}
        stop(&runner);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().message, "Stopped");
        let log = std::fs::read_to_string(root.join("logs").join("play.log")).unwrap();
        assert!(log.contains("out") && log.contains("err"), "{log:?}");
        assert!(!root.join("logs").join("play.log.err").exists());
    }

    fn run_stub(script: &str, console: &str, intro: bool) -> (Vec<Status>, Arc<Runner>) {
        let root = temp_root("run");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), script).unwrap();
        let (tx, rx) = mpsc::channel();
        let runner = Arc::new(Runner::default());
        start(move |s| tx.send(s).unwrap(), &root, runner.clone(), console, intro).unwrap();
        assert!(runner.running());
        let mut got = Vec::new();
        while let Ok(s) = rx.recv_timeout(Duration::from_secs(60)) {
            let last = s.state != "running";
            got.push(s);
            if last {
                break;
            }
        }
        (got, runner)
    }

    #[test]
    fn a_throwing_launch_script_reports_its_message() {
        let script = "param([switch]$Intro, [switch]$SeriesS)\r\n$ErrorActionPreference = 'Stop'\r\n\
            $null = Get-CimInstance Win32_OperatingSystem\r\n\
            Write-Host \"switches: S=$SeriesS I=$Intro\"\r\n\
            throw 'options.ini: frame_rate is default, 30, 40 or 60, not 99'\r\n";
        let (got, runner) = run_stub(script, "s", true);
        assert!(!runner.running());
        assert!(got.iter().any(|s| s.state == "running" && s.message == "switches: S=True I=True"), "{:?}", got.iter().map(|s| &s.message).collect::<Vec<_>>());
        let last = got.last().unwrap();
        assert_eq!(last.state, "error");
        assert_eq!(last.message, "The game ended with exit code 1: options.ini: frame_rate is default, 30, 40 or 60, not 99. See logs\\play.log for details.");
    }

    fn build_stub(name: &str, script: &str, play_log: Option<&str>) -> (PathBuf, mpsc::Receiver<Status>, Arc<Runner>) {
        let root = temp_root(name);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), script).unwrap();
        if let Some(text) = play_log {
            std::fs::write(root.join("logs").join("play.log"), text).unwrap();
        }
        let (tx, rx) = mpsc::channel();
        let runner = Arc::new(Runner::default());
        build(move |s| tx.send(s).unwrap(), &root, runner.clone(), "s", false).unwrap();
        (root, rx, runner)
    }

    fn until_end(rx: &mpsc::Receiver<Status>) -> Vec<Status> {
        let mut got = Vec::new();
        while let Ok(s) = rx.recv_timeout(Duration::from_secs(60)) {
            let last = s.state != "building";
            got.push(s);
            if last {
                break;
            }
        }
        got
    }

    const PRELOAD_STUB: &str = "param([switch]$Intro, [switch]$SeriesS)\r\n\
        if ($env:RX6800_PRELOAD -ne '1' -or -not $SeriesS) { exit 3 }\r\n\
        $log = Join-Path $PSScriptRoot '..\\logs\\play.log'\r\n\
        Set-Content -Path $log -Value 'larp run'\r\n\
        foreach ($n in 1..3) { Start-Sleep -Milliseconds 300; Add-Content -Path $log -Value \"preload: $n of 4\" }\r\n";

    #[test]
    fn a_build_reports_progress_and_keeps_the_play_log() {
        let script = format!("{PRELOAD_STUB}Add-Content -Path $log -Value 'preload: done, 3 compiled, 1 reused, 2.2 s'\r\nexit 0\r\n");
        let (root, rx, runner) = build_stub("build", &script, Some("the last game\r\n"));
        assert!(runner.building() && !runner.running());
        assert!(start(|_| {}, &root, runner.clone(), "x", false).is_err());
        let got = until_end(&rx);
        assert!(got.iter().all(|s| s.build));
        let seen: Vec<(u64, u64)> = got.iter().filter_map(|s| s.progress.map(|p| (p.finished, p.total))).collect();
        assert!(seen.contains(&(3, 4)), "{seen:?}");
        let last = got.last().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("idle", "Shaders are built (3 built, 1 already there, 2 s)."));
        assert!(!runner.building());
        let logs = root.join("logs");
        assert_eq!(std::fs::read_to_string(logs.join("play.log")).unwrap(), "the last game\r\n");
        assert!(std::fs::read_to_string(logs.join("shader-build.log")).unwrap().contains("preload: done"));
        assert!(!logs.join(shaders::ASIDE).exists());
    }

    #[test]
    fn a_failed_build_says_why() {
        let script = format!("{PRELOAD_STUB}Add-Content -Path $log -Value 'preload: failed: out of video memory'\r\nexit 1\r\n");
        let (root, rx, _) = build_stub("build-failed", &script, None);
        let last = until_end(&rx).pop().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("error", "The shader build failed: out of video memory. See logs\\shader-build.log for details."));
        assert!(!root.join("logs").join("play.log").exists());
    }

    #[test]
    fn a_build_that_says_nothing_is_an_error() {
        let (_, rx, _) = build_stub("build-silent", "exit 0\r\n", None);
        let last = until_end(&rx).pop().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("error", "The shader build ended without saying it was done. See logs\\shader-build.log for details."));
        let (_, rx, _) = build_stub("build-nothing", "param([switch]$SeriesS)\r\nSet-Content -Path (Join-Path $PSScriptRoot '..\\logs\\play.log') -Value 'preload: nothing listed'\r\n", None);
        let last = until_end(&rx).pop().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("idle", "Nothing to build yet. Play once, then build shaders after an update."));
    }

    #[test]
    fn a_stopped_build_puts_the_play_log_back() {
        let script = format!("{PRELOAD_STUB}Start-Sleep -Seconds 60\r\n");
        let (root, rx, runner) = build_stub("build-stop", &script, Some("the last game\r\n"));
        while rx.recv_timeout(Duration::from_secs(30)).unwrap().progress.is_none_or(|p| p.finished < 2) {}
        stop(&runner);
        let last = until_end(&rx).pop().unwrap();
        assert_eq!(last.state, "idle");
        assert!(last.message.starts_with("Stopped."), "{}", last.message);
        assert!(!runner.building());
        let logs = root.join("logs");
        assert_eq!(std::fs::read_to_string(logs.join("play.log")).unwrap(), "the last game\r\n");
        assert!(std::fs::read_to_string(logs.join("shader-build.log")).unwrap().contains("preload: 2 of 4"));
    }

    #[test]
    fn exit_stops_a_build_and_puts_the_play_log_back() {
        let script = format!("{PRELOAD_STUB}Start-Sleep -Seconds 60\r\n");
        let (root, rx, runner) = build_stub("build-exit", &script, Some("the last game\r\n"));
        while rx.recv_timeout(Duration::from_secs(30)).unwrap().progress.is_none() {}
        stop_build_and_wait(&runner, Duration::from_secs(20));
        assert!(!runner.building());
        assert_eq!(std::fs::read_to_string(root.join("logs").join("play.log")).unwrap(), "the last game\r\n");
    }

    #[test]
    fn clearing_holds_the_runner() {
        let runner = Arc::new(Runner::default());
        let guard = runner.claim_clearing().unwrap();
        assert!(runner.claim_clearing().is_err());
        assert!(start(|_| {}, &temp_root("clearing"), runner.clone(), "x", false).is_err());
        drop(guard);
        assert!(runner.claim_clearing().is_ok());
    }

    #[test]
    fn updating_holds_the_runner() {
        let runner = Arc::new(Runner::default());
        let guard = runner.claim_updating().unwrap();
        assert!(runner.updating() && !runner.running() && !runner.building());
        assert!(runner.claim_clearing().is_err() && runner.claim_updating().is_err());
        assert!(start(|_| {}, &temp_root("updating"), runner.clone(), "x", false).is_err());
        drop(guard);
        assert!(runner.claim_updating().is_ok());
    }

    #[test]
    fn installing_holds_the_runner() {
        let runner = Arc::new(Runner::default());
        let guard = runner.claim_installing().unwrap();
        assert!(runner.updating());
        assert!(runner.claim_clearing().is_err() && runner.claim_updating().is_err() && runner.claim_installing().is_err());
        assert!(start(|_| {}, &temp_root("installing"), runner.clone(), "x", false).is_err());
        drop(guard);
        let clearing = runner.claim_clearing().unwrap();
        assert!(runner.claim_installing().is_err());
        drop(clearing);
    }

    #[test]
    fn a_clean_exit_is_ready() {
        let (got, _) = run_stub("param([switch]$Intro, [switch]$SeriesS)\r\nWrite-Host \"S=$SeriesS I=$Intro\"\r\nexit 0\r\n", "x", false);
        assert!(got.iter().any(|s| s.message == "S=False I=False"));
        let last = got.last().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("idle", "Ready"));
    }
}
