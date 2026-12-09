//! Starts the game through `bin\launch.ps1` and follows it until it ends.

use crate::zips::scrub;
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STDERR_KEPT: usize = 40;

/// The `status` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: &'static str,
    pub message: String,
}

/// The running launch.ps1, if any.
#[derive(Default)]
pub struct Runner {
    pid: Mutex<Option<u32>>,
    stopping: AtomicBool,
}

impl Runner {
    pub fn running(&self) -> bool {
        self.pid.lock().unwrap().is_some()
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

/// The message for a launch that failed: PowerShell prints a thrown message first, then
/// `At <script>:<line> char:<n>` and `+ ...` lines, which say nothing to a player.
pub fn failure(code: Option<i32>, stderr: &[String]) -> String {
    let said: Vec<&str> = stderr
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('+') && !(l.starts_with("At ") && l.contains(" char:")))
        .collect();
    let tail = said[said.len().saturating_sub(3)..].join(" ");
    let code = code.map_or("unknown".to_string(), |c| c.to_string());
    let said = if tail.is_empty() { String::new() } else { format!(": {}", tail.trim_end_matches('.')) };
    format!("The game ended with exit code {code}{said}. See logs\\play.log for details.")
}

/// Spawns launch.ps1 and reports through `emit` until it ends. The caller has checked the
/// package and the game folder.
pub fn start<E>(emit: E, root: &Path, runner: Arc<Runner>, console: &str, intro: bool) -> Result<(), String>
where
    E: Fn(Status) + Send + 'static,
{
    let mut pid = runner.pid.lock().unwrap();
    if pid.is_some() {
        return Err("The game is already running.".into());
    }
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(root.join("bin").join("launch.ps1"));
    if console == "s" {
        cmd.arg("-SeriesS");
    }
    if intro {
        cmd.arg("-Intro");
    }
    cmd.current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW);
    let child = cmd.spawn().map_err(|e| format!("Could not start PowerShell: {e}"))?;
    *pid = Some(child.id());
    runner.stopping.store(false, Ordering::SeqCst);
    drop(pid);
    emit(Status { state: "running", message: "Starting the game".into() });
    std::thread::spawn(move || watch(emit, runner, child));
    Ok(())
}

fn watch(emit: impl Fn(Status), runner: Arc<Runner>, mut child: Child) {
    let stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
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
    });
    if let Some(stdout) = child.stdout.take() {
        each_line(stdout, |line| emit(Status { state: "running", message: scrub(line.trim()) }));
    }
    let status = child.wait();
    let errors = errors.join().unwrap_or_default();
    *runner.pid.lock().unwrap() = None;
    let (state, message) = if runner.stopping.swap(false, Ordering::SeqCst) {
        ("idle", "Stopped".to_string())
    } else {
        match status {
            Ok(s) if s.success() => ("idle", "Ready".to_string()),
            Ok(s) => ("error", scrub(&failure(s.code(), &errors))),
            Err(e) => ("error", format!("Lost track of the game: {e}")),
        }
    };
    emit(Status { state, message });
}

/// Ends launch.ps1 and everything it started.
pub fn stop(runner: &Runner) {
    let Some(pid) = *runner.pid.lock().unwrap() else { return };
    runner.stopping.store(true, Ordering::SeqCst);
    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(CREATE_NO_WINDOW).status();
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

    #[test]
    fn a_clean_exit_is_ready() {
        let (got, _) = run_stub("param([switch]$Intro, [switch]$SeriesS)\r\nWrite-Host \"S=$SeriesS I=$Intro\"\r\nexit 0\r\n", "x", false);
        assert!(got.iter().any(|s| s.message == "S=False I=False"));
        let last = got.last().unwrap();
        assert_eq!((last.state, last.message.as_str()), ("idle", "Ready"));
    }
}
