//! Building shaders ahead of time (`RX6800_PRELOAD=1`) and clearing the shader cache.

use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const PRELOAD_ENV: &str = "RX6800_PRELOAD";
pub const PLAY_LOG: &str = "play.log";
pub const PLAY_LOG_ERR: &str = "play.log.err";
pub const BUILD_LOG: &str = "shader-build.log";
/// Not a `.log`, so a logs zip made during a build does not pick it up twice.
pub const ASIDE: &str = "play.log.before-shader-build";
/// An aside that [`recover`] could not place: kept rather than deleted on a guess.
pub const ASIDE_KEPT: &str = "play.log.kept-from-shader-build";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const RENAME_TRIES: u32 = 30;
const ETA_MIN_SECONDS: f64 = 10.0;

/// One `preload:` line of larp.exe.
#[derive(Clone, Debug, PartialEq)]
pub enum Preload {
    Progress { finished: u64, total: u64 },
    Done { compiled: u64, reused: u64, seconds: f64 },
    Nothing,
    Failed(String),
}

fn number(text: &str, unit: &str) -> Option<u64> {
    text.trim().strip_suffix(unit)?.trim().parse().ok()
}

/// Reads a `preload:` line; other lines are `None`.
pub fn parse(line: &str) -> Option<Preload> {
    let at = line.find("preload:")?;
    if !line[..at].chars().last().is_none_or(|c| c.is_whitespace() || c == ']') {
        return None;
    }
    let rest = line[at + "preload:".len()..].trim();
    if rest == "nothing listed" {
        return Some(Preload::Nothing);
    }
    if let Some(reason) = rest.strip_prefix("failed:") {
        return Some(Preload::Failed(reason.trim().to_string()));
    }
    if let Some(done) = rest.strip_prefix("done,") {
        let parts: Vec<&str> = done.split(',').collect();
        let [compiled, reused, seconds] = parts[..] else { return None };
        let seconds = seconds.trim().strip_suffix('s')?.trim().parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0)?;
        return Some(Preload::Done { compiled: number(compiled, "compiled")?, reused: number(reused, "reused")?, seconds });
    }
    let (finished, total) = rest.split_once(" of ")?;
    Some(Preload::Progress { finished: finished.trim().parse().ok()?, total: total.trim().parse().ok()? })
}

fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect()
}

/// Follows a log that another process appends to, returning complete lines only. A file that
/// shrank was rewritten and is read again from its start. PowerShell 5.1's `>` writes UTF-16LE,
/// so that is told apart from UTF-8 by the first bytes.
#[derive(Default)]
pub struct Follower {
    offset: u64,
    utf16: Option<bool>,
    partial: Vec<u8>,
}

impl Follower {
    pub fn poll(&mut self, path: &Path) -> Vec<String> {
        let Ok(mut file) = File::open(path) else { return Vec::new() };
        let Ok(len) = file.metadata().map(|m| m.len()) else { return Vec::new() };
        if len < self.offset {
            *self = Self::default();
        }
        if len == self.offset {
            return Vec::new();
        }
        let mut bytes = Vec::new();
        if file.seek(SeekFrom::Start(self.offset)).is_err() || file.take(len - self.offset).read_to_end(&mut bytes).is_err() {
            return Vec::new();
        }
        self.offset += bytes.len() as u64;
        self.push(&bytes)
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.partial.extend_from_slice(bytes);
        if self.utf16.is_none() {
            let p = &self.partial;
            if p.len() < 3 && !p.starts_with(&[0xFF, 0xFE]) {
                return Vec::new();
            }
            if p.starts_with(&[0xFF, 0xFE]) {
                self.utf16 = Some(true);
                self.partial.drain(..2);
            } else if p.starts_with(&[0xEF, 0xBB, 0xBF]) {
                self.utf16 = Some(false);
                self.partial.drain(..3);
            } else {
                self.utf16 = Some(p[1] == 0);
            }
        }
        let mut lines = Vec::new();
        if self.utf16 == Some(true) {
            let units = utf16_units(&self.partial);
            let mut start = 0;
            for (i, &u) in units.iter().enumerate() {
                if u == u16::from(b'\n') {
                    lines.push(String::from_utf16_lossy(&units[start..i]));
                    start = i + 1;
                }
            }
            self.partial.drain(..start * 2);
        } else {
            let mut start = 0;
            for (i, &b) in self.partial.iter().enumerate() {
                if b == b'\n' {
                    lines.push(String::from_utf8_lossy(&self.partial[start..i]).into_owned());
                    start = i + 1;
                }
            }
            self.partial.drain(..start);
        }
        lines.into_iter().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect()
    }

    /// The last line, which has no line end.
    pub fn rest(&self) -> String {
        if self.utf16 == Some(true) {
            let units = utf16_units(&self.partial);
            String::from_utf16_lossy(&units).trim_end().to_string()
        } else {
            String::from_utf8_lossy(&self.partial).trim_end().to_string()
        }
    }
}

/// The time left once the build has run long enough for its rate to mean something.
pub fn eta_seconds(elapsed: f64, finished_since: u64, left: u64) -> Option<u64> {
    if elapsed < ETA_MIN_SECONDS || finished_since == 0 {
        return None;
    }
    Some((left as f64 * elapsed / finished_since as f64).round() as u64)
}

/// What a build has said so far.
#[derive(Default)]
pub struct Outcome {
    pub progress: Option<(u64, u64)>,
    pub end: Option<Preload>,
    first: Option<(Instant, u64)>,
}

impl Outcome {
    pub fn take(&mut self, line: &str, now: Instant) {
        match parse(line) {
            Some(Preload::Progress { finished, total }) => {
                if self.first.is_none() {
                    self.first = Some((now, finished));
                }
                self.progress = Some((finished, total));
            }
            Some(end) => self.end = Some(end),
            None => {}
        }
    }

    pub fn eta(&self, now: Instant) -> Option<u64> {
        let (t0, f0) = self.first?;
        let (finished, total) = self.progress?;
        eta_seconds(now.duration_since(t0).as_secs_f64(), finished.saturating_sub(f0), total.saturating_sub(finished))
    }
}

pub fn duration_text(seconds: f64) -> String {
    let s = seconds.round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// The message of a build's last line, `None` for a progress line.
pub fn end_message(end: &Preload) -> Option<(&'static str, String)> {
    match end {
        Preload::Progress { .. } => None,
        Preload::Done { compiled, reused, seconds } => Some(("idle", format!("Shaders are built ({compiled} built, {reused} already there, {}).", duration_text(*seconds)))),
        Preload::Nothing => Some(("idle", "Nothing to build yet. Play once, then build shaders after an update.".into())),
        Preload::Failed(reason) => Some(("error", format!("The shader build failed: {}. See logs\\{BUILD_LOG} for details.", reason.trim_end_matches('.')))),
    }
}

fn rename_retrying(from: &Path, to: &Path) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(_) if tries < RENAME_TRIES => {
                tries += 1;
                // larp.exe's handles can outlive a `taskkill /T` by a moment.
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("{} -> {}: {e}", from.display(), to.display())),
        }
    }
}

fn is_build_log(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    let mut f = Follower::default();
    let mut lines = f.push(&bytes);
    lines.push(f.rest());
    lines.iter().any(|l| parse(l).is_some())
}

/// Moves play.log aside before a build, which rewrites it. An aside left by a launcher that
/// ended during a build is dealt with first, so it is never overwritten.
pub fn set_aside(logs: &Path) -> Result<(), String> {
    recover(logs)?;
    let play = logs.join(PLAY_LOG);
    if play.exists() {
        rename_retrying(&play, &logs.join(ASIDE)).map_err(|e| format!("Could not set play.log aside: {e}"))?;
    }
    Ok(())
}

/// After a build: its play.log becomes shader-build.log and the earlier play.log comes back.
pub fn restore(logs: &Path) -> Result<(), String> {
    let play = logs.join(PLAY_LOG);
    if play.exists() {
        rename_retrying(&play, &logs.join(BUILD_LOG))?;
    }
    let aside = logs.join(ASIDE);
    if aside.exists() {
        rename_retrying(&aside, &play)?;
    }
    Ok(())
}

/// Finishes the restore of a build the launcher did not see end. If play.log is not a build's,
/// the game probably ran since; the aside is then kept under another name, since a build
/// killed before its first `preload:` line looks the same.
pub fn recover(logs: &Path) -> Result<(), String> {
    let aside = logs.join(ASIDE);
    if !aside.exists() {
        return Ok(());
    }
    let play = logs.join(PLAY_LOG);
    if play.exists() && !is_build_log(&play) {
        return rename_retrying(&aside, &logs.join(ASIDE_KEPT));
    }
    restore(logs)
}

/// Whether `larp.exe run --help` names `--preload`; `None` if it could not be asked.
pub fn supports_preload(exe: &Path) -> Option<bool> {
    let mut child = Command::new(exe)
        .args(["run", "--help"])
        .env_remove(PRELOAD_ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut text);
            }
            text
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < PROBE_TIMEOUT => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let text = [out.join().unwrap_or_default(), err.join().unwrap_or_default()].concat();
    Some(String::from_utf8_lossy(&text).contains("--preload"))
}

/// The folders "Clear shader cache" empties: `cache\shaders` and every folder in
/// `cache\pipelines` whose name starts with `blobs` (larp-amd's `blobs`, LarpCity's
/// `blobs-windows-v1-<adapter>-<driver>-plain`). The pipeline lists beside them stay: they are
/// what a build or a first start works from.
pub fn cache_dirs(root: &Path) -> Vec<PathBuf> {
    let cache = root.join("cache");
    let pipelines = cache.join("pipelines");
    let mut dirs = vec![cache.join("shaders")];
    if let Ok(entries) = std::fs::read_dir(&pipelines) {
        let mut blobs: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("blobs"))
            .map(|e| e.path())
            .collect();
        blobs.sort();
        dirs.extend(blobs);
    }
    dirs
}

#[derive(Default, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CacheSize {
    pub bytes: u64,
    pub files: u64,
}

#[derive(Default, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    pub freed_bytes: u64,
    pub files: u64,
    /// Files that could not be removed.
    pub failed: u64,
}

fn add_size(dir: &Path, size: &mut CacheSize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            add_size(&entry.path(), size);
        } else if kind.is_file() {
            size.bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            size.files += 1;
        }
    }
}

pub fn cache_size(root: &Path) -> CacheSize {
    let mut size = CacheSize::default();
    for dir in cache_dirs(root) {
        add_size(&dir, &mut size);
    }
    size
}

fn remove_contents(dir: &Path, done: &mut Cleared) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            remove_contents(&path, done);
            let _ = std::fs::remove_dir(&path);
        } else if kind.is_symlink() {
            // A link is removed, never followed; a directory link needs remove_dir on Windows.
            if std::fs::remove_file(&path).is_err() {
                let _ = std::fs::remove_dir(&path);
            }
        } else {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(&path).is_ok() {
                done.freed_bytes += len;
                done.files += 1;
            } else {
                done.failed += 1;
            }
        }
    }
}

/// Deletes what is in `cache\shaders` and `cache\pipelines\blobs`; the folders stay.
pub fn clear_cache(root: &Path) -> Cleared {
    let mut done = Cleared::default();
    for dir in cache_dirs(root) {
        remove_contents(&dir, &mut done);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::tests::temp_root;

    #[test]
    fn parses_the_preload_lines() {
        assert_eq!(parse("preload: 120 of 5000"), Some(Preload::Progress { finished: 120, total: 5000 }));
        assert_eq!(parse("  preload: 0 of 0  "), Some(Preload::Progress { finished: 0, total: 0 }));
        assert_eq!(parse("[12:00:01] preload: 7 of 9"), Some(Preload::Progress { finished: 7, total: 9 }));
        assert_eq!(parse("preload: done, 4812 compiled, 188 reused, 312.4 s"), Some(Preload::Done { compiled: 4812, reused: 188, seconds: 312.4 }));
        assert_eq!(parse("preload: done, 0 compiled, 5 reused, 2 s"), Some(Preload::Done { compiled: 0, reused: 5, seconds: 2.0 }));
        assert_eq!(parse("preload: nothing listed"), Some(Preload::Nothing));
        assert_eq!(parse("preload: failed: device lost: 0x887A0005"), Some(Preload::Failed("device lost: 0x887A0005".into())));
        for other in ["", "pipeline: 3 of 4", "nopreload: 1 of 2", "preload: 1 of", "preload: x of 2", "preload: 12 of 34xx", "preload: done, 1 compiled, 2 s", "preload: done, a compiled, 1 reused, 2 s"] {
            assert_eq!(parse(other), None, "{other:?}");
        }
    }

    #[test]
    fn follower_returns_complete_lines_only() {
        let mut f = Follower::default();
        assert_eq!(f.push(b"start\r\npreload: 12 of 3"), ["start"]);
        assert_eq!(f.push(b"4\r\n"), ["preload: 12 of 34"]);
        assert!(f.push(b"preload: 13").is_empty());
        assert_eq!(f.push(b" of 34\n\n"), ["preload: 13 of 34"]);
    }

    #[test]
    fn follower_reads_utf16_in_any_chunks() {
        let text: Vec<u8> = [0xFF, 0xFE].into_iter().chain("a\r\npreload: 5 of 9\r\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let mut f = Follower::default();
        let mut got = Vec::new();
        for chunk in text.chunks(3) {
            got.extend(f.push(chunk));
        }
        assert_eq!(got, ["a", "preload: 5 of 9"]);
        let mut no_bom = Follower::default();
        let bytes: Vec<u8> = "preload: nothing listed\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(no_bom.push(&bytes), ["preload: nothing listed"]);
    }

    #[test]
    fn follower_starts_over_when_the_file_is_rewritten() {
        let root = temp_root("follow");
        let log = root.join(PLAY_LOG);
        let mut f = Follower::default();
        assert!(f.poll(&log).is_empty());
        std::fs::write(&log, "old line one\r\nold line two\r\n").unwrap();
        assert_eq!(f.poll(&log), ["old line one", "old line two"]);
        assert!(f.poll(&log).is_empty());
        std::fs::write(&log, "preload: 1 of 2\r\n").unwrap();
        assert_eq!(f.poll(&log), ["preload: 1 of 2"]);
    }

    #[test]
    fn eta_needs_time_and_progress() {
        assert_eq!(eta_seconds(5.0, 100, 100), None);
        assert_eq!(eta_seconds(20.0, 0, 100), None);
        assert_eq!(eta_seconds(20.0, 100, 400), Some(80));
        let mut o = Outcome::default();
        let t0 = Instant::now();
        o.take("preload: 100 of 1000", t0);
        o.take("preload: 300 of 1000", t0 + Duration::from_secs(20));
        assert_eq!(o.eta(t0 + Duration::from_secs(20)), Some(70));
        assert_eq!(o.progress, Some((300, 1000)));
        assert!(o.end.is_none());
    }

    #[test]
    fn end_messages() {
        assert_eq!(end_message(&Preload::Done { compiled: 10, reused: 2, seconds: 125.4 }).unwrap(), ("idle", "Shaders are built (10 built, 2 already there, 2 min 5 s).".into()));
        assert_eq!(end_message(&Preload::Failed("out of memory.".into())).unwrap().0, "error");
        assert_eq!(end_message(&Preload::Failed("out of memory.".into())).unwrap().1, "The shader build failed: out of memory. See logs\\shader-build.log for details.");
        assert_eq!(duration_text(42.4), "42 s");
        assert_eq!(duration_text(3725.0), "1 h 2 min");
    }

    fn read(path: PathBuf) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn play_log_is_set_aside_and_put_back() {
        let logs = temp_root("swap");
        std::fs::write(logs.join(PLAY_LOG), "the last game").unwrap();
        std::fs::write(logs.join(BUILD_LOG), "an older build").unwrap();
        set_aside(&logs).unwrap();
        assert!(!logs.join(PLAY_LOG).exists());
        assert_eq!(read(logs.join(ASIDE)), "the last game");
        std::fs::write(logs.join(PLAY_LOG), "preload: done, 1 compiled, 0 reused, 1 s\r\n").unwrap();
        restore(&logs).unwrap();
        assert_eq!(read(logs.join(PLAY_LOG)), "the last game");
        assert_eq!(read(logs.join(BUILD_LOG)), "preload: done, 1 compiled, 0 reused, 1 s\r\n");
        assert!(!logs.join(ASIDE).exists());
    }

    #[test]
    fn without_an_earlier_play_log_only_the_build_log_is_left() {
        let logs = temp_root("swap-none");
        set_aside(&logs).unwrap();
        assert!(!logs.join(ASIDE).exists());
        std::fs::write(logs.join(PLAY_LOG), "preload: nothing listed\r\n").unwrap();
        restore(&logs).unwrap();
        assert!(!logs.join(PLAY_LOG).exists());
        assert_eq!(read(logs.join(BUILD_LOG)), "preload: nothing listed\r\n");
    }

    #[test]
    fn a_left_aside_is_recovered_and_never_overwritten() {
        let logs = temp_root("swap-left");
        std::fs::write(logs.join(ASIDE), "the last game").unwrap();
        std::fs::write(logs.join(PLAY_LOG), "preload: 3 of 9").unwrap();
        set_aside(&logs).unwrap();
        assert_eq!(read(logs.join(BUILD_LOG)), "preload: 3 of 9");
        assert_eq!(read(logs.join(ASIDE)), "the last game");
        assert!(!logs.join(PLAY_LOG).exists());

        let logs = temp_root("swap-played");
        std::fs::write(logs.join(ASIDE), "an older game").unwrap();
        std::fs::write(logs.join(PLAY_LOG), "a newer game\r\n").unwrap();
        recover(&logs).unwrap();
        assert_eq!(read(logs.join(PLAY_LOG)), "a newer game\r\n");
        assert_eq!(read(logs.join(ASIDE_KEPT)), "an older game");
        assert!(!logs.join(ASIDE).exists() && !logs.join(BUILD_LOG).exists());
    }

    #[test]
    fn the_probe_looks_for_preload_in_the_help() {
        let root = temp_root("probe");
        let new = root.join("new.cmd");
        std::fs::write(&new, "@echo off\r\nif \"%1 %2\"==\"run --help\" echo       --preload   Build the listed shaders\r\n").unwrap();
        let old = root.join("old.cmd");
        std::fs::write(&old, "@echo off\r\necho Usage: larp run [OPTIONS] 1>&2\r\n").unwrap();
        assert_eq!(supports_preload(&new), Some(true));
        assert_eq!(supports_preload(&old), Some(false));
        assert_eq!(supports_preload(&root.join("missing.exe")), None);
    }

    fn put(path: PathBuf, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    #[test]
    fn clearing_leaves_the_lists_and_other_caches() {
        let root = temp_root("clear");
        let cache = root.join("cache");
        let kept = [
            "pipelines/created-pipelines.bin",
            "pipelines/created-shaders.bin",
            "pipelines/drawn-pipelines.txt",
            "pipelines/dispatched-pipelines.txt",
            "pipelines/quad-pipelines.txt",
            "dstorage/a.bin",
            "images/b.bin",
        ];
        for name in kept {
            put(cache.join(name), 7);
        }
        put(cache.join("shaders/ab/0123"), 100);
        put(cache.join("shaders/ab/4567"), 50);
        put(cache.join("shaders/cd/89ab"), 25);
        put(cache.join("shaders/loose"), 1);
        put(cache.join("pipelines/blobs/ef/cdef"), 1000);
        assert_eq!(cache_size(&root), CacheSize { bytes: 1176, files: 5 });

        assert_eq!(clear_cache(&root), Cleared { freed_bytes: 1176, files: 5, failed: 0 });
        assert_eq!(cache_size(&root), CacheSize::default());
        for dir in cache_dirs(&root) {
            assert!(dir.is_dir());
            assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
        }
        for name in kept {
            assert_eq!(std::fs::read(cache.join(name)).unwrap().len(), 7, "{name}");
        }
        assert_eq!(clear_cache(&temp_root("clear-empty")), Cleared::default());
    }

    #[test]
    fn clearing_takes_larpcitys_blobs_folders_too() {
        let root = temp_root("clear-city");
        let cache = root.join("cache");
        let kept = ["pipelines/drawn-pipelines.txt", "pipelines/other/a.bin", "pipelines/notblobs/b.bin", "dstorage/a.bin", "images/b.bin"];
        for name in kept {
            put(cache.join(name), 3);
        }
        put(cache.join("pipelines/blobs-windows-v1-10de-2684-581.57-plain/ab/cd"), 100);
        put(cache.join("pipelines/blobs-windows-v1-1002-73bf-32.0.21-plain/ef"), 10);
        put(cache.join("pipelines/blobs/x"), 1);
        put(cache.join("pipelines/blobs-file-not-folder"), 5);
        put(cache.join("shaders/s"), 20);
        assert_eq!(cache_dirs(&root).len(), 4);
        assert_eq!(cache_size(&root), CacheSize { bytes: 131, files: 4 });
        assert_eq!(clear_cache(&root), Cleared { freed_bytes: 131, files: 4, failed: 0 });
        for name in kept {
            assert!(cache.join(name).is_file(), "{name}");
        }
        assert!(cache.join("pipelines/blobs-file-not-folder").is_file());
        assert!(cache.join("pipelines/blobs-windows-v1-10de-2684-581.57-plain").is_dir());
    }
}
