//! The package's text files, read and written line by line with the same rules as the old
//! PowerShell launcher: every line the launcher does not set, comments included, is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type Map = BTreeMap<String, String>;

pub const OPTIONS: &str = "options.ini";
pub const BINDINGS: &str = "bindings.ini";
pub const LAUNCHER: &str = "launcher.ini";
pub const GAME_DIR: &str = "game-dir.txt";
pub const SETTINGS: &str = "data/7952987A/settings.ini";
pub const GAME_EXE: &str = "game_scarlett_master.exe";
/// LarpCity's keys file, in place of bindings.ini.
pub const CONTROLS: &str = "controls.ini";

/// A file's lines and whether it started with a UTF-8 byte-order mark.
pub struct Lines {
    pub lines: Vec<String>,
    pub bom: bool,
}

pub fn path(root: &Path, name: &str) -> PathBuf {
    name.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
}

/// The file's lines, or no lines when it does not exist.
pub fn load(file: &Path) -> Lines {
    let Ok(bytes) = std::fs::read(file) else { return Lines { lines: Vec::new(), bom: false } };
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let text = String::from_utf8_lossy(if bom { &bytes[3..] } else { &bytes });
    Lines { lines: text.lines().map(str::to_string).collect(), bom }
}

/// Writes CRLF lines, as PowerShell's `Set-Content` and `WriteAllLines` do.
pub fn store(file: &Path, lines: &[String], bom: bool) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut out = String::new();
    if bom {
        out.push('\u{feff}');
    }
    for line in lines {
        out.push_str(line);
        out.push_str("\r\n");
    }
    std::fs::write(file, out).map_err(|e| format!("{}: {e}", file.display()))
}

/// `^\s*key\s*=`, case-insensitive like PowerShell's `-match`.
fn is_key_line(line: &str, key: &str) -> bool {
    let t = line.trim_start();
    t.get(..key.len()).is_some_and(|head| head.eq_ignore_ascii_case(key)) && t[key.len()..].trim_start().starts_with('=')
}

fn find(lines: &[String], key: &str) -> Option<usize> {
    lines.iter().position(|l| is_key_line(l, key))
}

fn first_line(file: &Path) -> Option<String> {
    load(file).lines.into_iter().next().map(|l| l.trim().to_string())
}

/// options.ini: `;` and `#` start a comment; keys and values are lowercased.
pub fn parse_options(lines: &[String]) -> Map {
    let mut map = Map::new();
    for line in lines {
        let t = line.split([';', '#']).next().unwrap_or("").trim();
        if let Some((k, v)) = t.split_once('=') {
            map.insert(k.trim().to_lowercase(), v.trim().to_lowercase());
        }
    }
    map
}

pub fn set_options(lines: &mut Vec<String>, values: &Map) {
    for (k, v) in values {
        let set = format!("{k} = {v}");
        match find(lines, k) {
            Some(at) => lines[at] = set,
            None => lines.push(set),
        }
    }
}

/// settings.ini: `;` starts a comment, `[section]` lines are skipped; keys are lowercased.
pub fn parse_settings(lines: &[String]) -> Map {
    let mut map = Map::new();
    for line in lines {
        let t = line.trim_start_matches('\u{feff}').split(';').next().unwrap_or("").trim();
        if t.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            map.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    map
}

/// A key without a line goes right under `[picture]`, where the game puts its settings.
pub fn set_settings(lines: &mut Vec<String>, values: &Map) {
    if lines.is_empty() {
        lines.push("[picture]".into());
    }
    for (k, v) in values {
        let set = format!("{k} = {v}");
        if let Some(at) = find(lines, k) {
            lines[at] = set;
            continue;
        }
        match lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[picture]")) {
            Some(section) => lines.insert(section + 1, set),
            None => {
                lines.insert(0, set);
                lines.insert(0, "[picture]".into());
            }
        }
    }
}

/// bindings.ini: `Control = key, key`; `#` starts a comment; keys as written, the first line wins.
pub fn parse_bindings(lines: &[String]) -> Map {
    let mut map = Map::new();
    for line in lines {
        let t = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = t.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                map.entry(k.to_string()).or_insert_with(|| v.trim().to_string());
            }
        }
    }
    map
}

const NAMED_KEYS: [&str; 12] = ["Space", "Enter", "Esc", "Tab", "Shift", "Ctrl", "Alt", "Backspace", "Up", "Down", "Left", "Right"];

/// `^([A-Za-z0-9]|Space|Enter|...|Mouse[1-5])$`, case-insensitive like the old launcher.
fn is_key_name(key: &str) -> bool {
    if key.len() == 1 {
        return key.bytes().all(|b| b.is_ascii_alphanumeric());
    }
    if let Some(n) = key.get(..5).filter(|m| m.eq_ignore_ascii_case("mouse")).and(key.get(5..)) {
        return matches!(n, "1" | "2" | "3" | "4" | "5");
    }
    NAMED_KEYS.iter().any(|k| k.eq_ignore_ascii_case(key))
}

fn split_keys(value: &str) -> Vec<&str> {
    value.split(',').map(str::trim).filter(|k| !k.is_empty()).collect()
}

/// Every control name is a plain word and every key a known key name.
pub fn check_bindings(values: &Map) -> Result<(), String> {
    for (control, value) in values {
        if !is_name(control, |c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("bindings.ini: not a control name: {control:?}"));
        }
        let bad: Vec<&str> = split_keys(value).into_iter().filter(|k| !is_key_name(k)).collect();
        if !bad.is_empty() {
            return Err(format!("{control}: not a key: {}", bad.join(", ")));
        }
    }
    Ok(())
}

/// An empty value removes the control's line.
pub fn set_bindings(lines: &mut Vec<String>, values: &Map) {
    for (control, value) in values {
        let keys = split_keys(value);
        let at = find(lines, control);
        if keys.is_empty() {
            if let Some(at) = at {
                lines.remove(at);
            }
            continue;
        }
        let set = format!("{control} = {}", keys.join(", "));
        match at {
            Some(at) => lines[at] = set,
            None => lines.push(set),
        }
    }
}

fn launcher_switch(lines: &[String], key: &str) -> Option<bool> {
    let value = lines.iter().skip(1).find(|l| is_key_line(l, key)).and_then(|l| l.split_once('='))?.1.trim().to_string();
    Some(value.eq_ignore_ascii_case("on"))
}

/// launcher.ini: line 1 is the console (`x` or `s`), a later line `intro = on|off`.
pub fn parse_launcher(lines: &[String]) -> (String, bool) {
    let console = match lines.first().map(|l| l.trim().to_lowercase()) {
        Some(c) if c == "s" => "s",
        _ => "x",
    };
    (console.into(), launcher_switch(lines, "intro").unwrap_or(false))
}

/// launcher.ini's `update_check = on|off`: whether the launcher looks for a new release when it
/// starts. On unless the line says off.
pub fn parse_update_check(lines: &[String]) -> bool {
    launcher_switch(lines, "update_check").unwrap_or(true)
}

fn set_launcher_switch(lines: &mut Vec<String>, key: &str, on: bool) {
    let set = format!("{key} = {}", if on { "on" } else { "off" });
    match lines.iter().skip(1).position(|l| is_key_line(l, key)) {
        Some(at) => lines[at + 1] = set,
        None => lines.push(set),
    }
}

/// A missing `update_check` line is only added to say off, so files stay as they were.
pub fn set_launcher(lines: &mut Vec<String>, console: &str, intro: bool, update_check: bool) {
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines[0] = console.into();
    set_launcher_switch(lines, "intro", intro);
    if !update_check || lines.iter().skip(1).any(|l| is_key_line(l, "update_check")) {
        set_launcher_switch(lines, "update_check", update_check);
    }
}

fn is_name(s: &str, ok: impl Fn(char) -> bool) -> bool {
    !s.is_empty() && s.chars().all(ok)
}

/// Keys are `^[a-z0-9_]+$`; values hold no line break, no `=` and nothing the reader would cut
/// off as a comment.
pub fn check_values(file: &str, values: &Map, comment: &[char]) -> Result<(), String> {
    for (k, v) in values {
        if !is_name(k, |c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Err(format!("{file}: not a key name: {k:?}"));
        }
        if v.contains(['\r', '\n', '=']) || v.contains(comment) {
            return Err(format!("{file}: {k} cannot be {v:?}"));
        }
    }
    Ok(())
}

/// LarpCity's launch.ps1 reads only `frame_rate` (30, 40 or 60: anything else, `default` too,
/// stops the start) and `stream_budget` (`default` or a number of MB).
pub fn check_larpcity_options(values: &Map) -> Result<(), String> {
    for (k, v) in values {
        let ok = match k.as_str() {
            "frame_rate" => matches!(v.as_str(), "30" | "40" | "60"),
            "stream_budget" => v == "default" || (v.len() <= 7 && v.starts_with(|c: char| ('1'..='9').contains(&c)) && v.bytes().all(|b| b.is_ascii_digit())),
            _ => return Err(format!("{OPTIONS}: LarpCity has no option {k:?}")),
        };
        if !ok {
            let allowed = if k == "frame_rate" { "30, 40 or 60" } else { "default or a number of MB" };
            return Err(format!("{OPTIONS}: in LarpCity {k} is {allowed}, not {v:?}"));
        }
    }
    Ok(())
}

pub fn read_options(root: &Path) -> Map {
    parse_options(&load(&path(root, OPTIONS)).lines)
}

pub fn read_settings(root: &Path) -> Map {
    parse_settings(&load(&path(root, SETTINGS)).lines)
}

pub fn read_bindings(root: &Path) -> Map {
    parse_bindings(&load(&path(root, BINDINGS)).lines)
}

/// `(console, intro)`, or `None` when there is no launcher.ini (the first run).
pub fn read_launcher(root: &Path) -> Option<(String, bool)> {
    let file = path(root, LAUNCHER);
    file.is_file().then(|| parse_launcher(&load(&file).lines))
}

pub fn write_options(root: &Path, values: &Map) -> Result<(), String> {
    if values.is_empty() {
        return Ok(());
    }
    let file = path(root, OPTIONS);
    let mut f = load(&file);
    set_options(&mut f.lines, values);
    store(&file, &f.lines, f.bom)
}

pub fn write_settings(root: &Path, values: &Map) -> Result<(), String> {
    if values.is_empty() {
        return Ok(());
    }
    let file = path(root, SETTINGS);
    let mut f = load(&file);
    set_settings(&mut f.lines, values);
    store(&file, &f.lines, false)
}

/// Without a bindings.ini and with every value empty nothing is written: an empty file would
/// unbind every key.
pub fn write_bindings(root: &Path, values: &Map) -> Result<(), String> {
    check_bindings(values)?;
    let file = path(root, BINDINGS);
    let nothing_typed = values.values().all(|v| split_keys(v).is_empty());
    if values.is_empty() || (!file.is_file() && nothing_typed) {
        return Ok(());
    }
    let mut f = load(&file);
    set_bindings(&mut f.lines, values);
    store(&file, &f.lines, false)
}

pub fn read_update_check(root: &Path) -> bool {
    parse_update_check(&load(&path(root, LAUNCHER)).lines)
}

pub fn write_launcher(root: &Path, console: &str, intro: bool, update_check: bool) -> Result<(), String> {
    let file = path(root, LAUNCHER);
    let mut f = load(&file);
    set_launcher(&mut f.lines, console, intro, update_check);
    store(&file, &f.lines, false)
}

/// The folder named on game-dir.txt's first line, if any.
pub fn read_game_dir(root: &Path) -> Option<PathBuf> {
    first_line(&path(root, GAME_DIR)).filter(|l| !l.is_empty()).map(PathBuf::from)
}

/// With a byte-order mark: launch.ps1 runs under Windows PowerShell 5.1, which reads a file without
/// one as ANSI and so loses non-ASCII letters in the folder's path.
pub fn write_game_dir(root: &Path, dir: &Path) -> Result<(), String> {
    store(&path(root, GAME_DIR), &[dir.to_string_lossy().into_owned()], true)
}

pub fn read_build(root: &Path) -> String {
    first_line(&root.join("BUILD.txt")).unwrap_or_default()
}

/// The package's start script; the launcher changes only its `LARP_PRESENT_SIZE` line.
pub const LAUNCH: &str = "bin/launch.ps1";
const PRESENT_SIZE: &str = "$env:LARP_PRESENT_SIZE";
const PRESENT_SIZES: [&str; 2] = ["largest", "game"];

fn mentions_present_size(line: &str) -> bool {
    let t = line.trim_start();
    !t.starts_with('#') && t.to_ascii_lowercase().contains("larp_present_size")
}

/// `$env:LARP_PRESENT_SIZE = 'value'` alone on its line, as larp-rx6800's own install has it.
fn present_size_of(line: &str) -> Option<String> {
    let t = line.trim();
    let rest = t.get(..PRESENT_SIZE.len()).filter(|head| head.eq_ignore_ascii_case(PRESENT_SIZE)).and(t.get(PRESENT_SIZE.len()..))?;
    let quoted = rest.trim_start().strip_prefix('=')?.trim();
    let value = quoted.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).or_else(|| quoted.strip_prefix('"').and_then(|v| v.strip_suffix('"')))?;
    is_name(value, |c| c.is_ascii_alphanumeric()).then(|| value.to_ascii_lowercase())
}

/// The script clears every inherited `LARP_*` variable; a line set before that would be lost.
fn clears_larp_switches(line: &str) -> bool {
    let t = line.trim_start().to_ascii_lowercase();
    !t.starts_with('#') && t.contains("env:larp_*") && t.contains("remove-item")
}

/// `LARP_PRESENT_SIZE` as launch.ps1 sets it: `largest` (larp's default) without a line, `None` when
/// the launcher cannot change it (no such script, a line it does not understand, or no line that
/// clears the inherited switches to put a new line after).
pub fn parse_present_size(lines: &[String]) -> Option<String> {
    let mut mentions = lines.iter().filter(|l| mentions_present_size(l));
    match (mentions.next(), mentions.next()) {
        (None, _) => lines.iter().any(|l| clears_larp_switches(l)).then(|| PRESENT_SIZES[0].to_string()),
        (Some(line), None) => present_size_of(line),
        _ => None,
    }
}

/// Sets the line, or puts one right after the line that clears the inherited switches. Returns
/// whether anything changed: a value equal to the script's leaves the file alone.
pub fn set_present_size(lines: &mut Vec<String>, value: &str) -> Result<bool, String> {
    let now = parse_present_size(lines).ok_or("bin\\launch.ps1 sets LARP_PRESENT_SIZE in a way the launcher does not change; change it there by hand.")?;
    if now == value {
        return Ok(false);
    }
    if !PRESENT_SIZES.contains(&value) {
        return Err(format!("LARP_PRESENT_SIZE is largest or game, not {value:?}."));
    }
    let set = format!("{PRESENT_SIZE} = '{value}'");
    match lines.iter().position(|l| mentions_present_size(l)) {
        Some(at) => {
            let indent = &lines[at][..lines[at].len() - lines[at].trim_start().len()];
            lines[at] = format!("{indent}{set}");
        }
        None => {
            let at = lines.iter().position(|l| clears_larp_switches(l)).ok_or("bin\\launch.ps1 does not clear the LARP_ switches.")?;
            lines.insert(at + 1, set);
        }
    }
    Ok(true)
}

/// launch.ps1's bytes, or `None` when it is missing or not UTF-8 (rewriting it as UTF-8 would change
/// what Windows PowerShell reads).
fn load_launch(root: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path(root, LAUNCH)).ok()?;
    std::str::from_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes)).is_ok().then_some(bytes)
}

fn launch_text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)).unwrap_or_default()
}

pub fn read_present_size(root: &Path) -> Option<String> {
    let lines: Vec<String> = launch_text(&load_launch(root)?).lines().map(str::to_string).collect();
    parse_present_size(&lines)
}

/// The launch.ps1 to write for `value`, or `None` when it already sets that; nothing is written
/// here, so a save can check every file before it changes any. Every other byte stays as it was,
/// line endings included (larp-amd ships the script with LF, and with CRLF in places).
pub fn plan_present_size(root: &Path, value: &str) -> Result<Option<Vec<u8>>, String> {
    let bytes = load_launch(root).ok_or("bin\\launch.ps1 is missing or not UTF-8 text.")?;
    let text = launch_text(&bytes);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let before = lines.clone();
    if !set_present_size(&mut lines, value)? {
        return Ok(None);
    }
    let mut parts: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let at = before.iter().zip(&lines).position(|(a, b)| a != b).unwrap_or(before.len());
    let eol = |part: &str| if part.ends_with("\r\n") { "\r\n" } else if part.ends_with('\n') { "\n" } else { "" };
    if lines.len() == before.len() {
        let end = eol(&parts[at]);
        parts[at] = format!("{}{end}", lines[at]);
    } else {
        let mut end = eol(&parts[at - 1]);
        if end.is_empty() {
            end = "\r\n";
            parts[at - 1].push_str(end);
        }
        parts.insert(at, format!("{}{end}", lines[at]));
    }
    let bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { "\u{feff}" } else { "" };
    Ok(Some(format!("{bom}{}", parts.concat()).into_bytes()))
}

pub fn write_launch(root: &Path, script: &[u8]) -> Result<(), String> {
    let file = path(root, LAUNCH);
    std::fs::write(&file, script).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A new empty folder under the system's temp folder.
    pub fn temp_root(name: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("larp-launcher-test-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn map(pairs: &[(&str, &str)]) -> Map {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn raw(file: &Path) -> Vec<u8> {
        std::fs::read(file).unwrap()
    }

    #[test]
    fn options_keep_comments_and_other_lines() {
        let root = temp_root("options");
        let file = path(&root, OPTIONS);
        std::fs::write(&file, "\u{feff}; larp options\r\nFrame_Rate = 30 ; capped\r\npipeline_wait = 8 # smoother\r\n\r\nnot a line\r\n").unwrap();
        let read = read_options(&root);
        assert_eq!(read, map(&[("frame_rate", "30"), ("pipeline_wait", "8")]));

        write_options(&root, &map(&[("frame_rate", "60"), ("xess_fg", "off")])).unwrap();
        let bytes = raw(&file);
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "a BOM the file had is kept");
        assert_eq!(
            String::from_utf8_lossy(&bytes[3..]),
            "; larp options\r\nframe_rate = 60\r\npipeline_wait = 8 # smoother\r\n\r\nnot a line\r\nxess_fg = off\r\n"
        );
        assert_eq!(read_options(&root).get("xess_fg").map(String::as_str), Some("off"));
    }

    #[test]
    fn options_match_the_whole_key() {
        let mut lines = vec!["frame_rate_x = 1".to_string()];
        set_options(&mut lines, &map(&[("frame_rate", "60")]));
        assert_eq!(lines, ["frame_rate_x = 1", "frame_rate = 60"]);
    }

    #[test]
    fn settings_go_under_picture_and_lose_the_bom() {
        let root = temp_root("settings");
        let file = path(&root, SETTINGS);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "\u{feff}[audio]\r\nvolume = 5 ; loud\r\n[picture]\r\nUpscaler = FSR\r\n").unwrap();
        assert_eq!(read_settings(&root), map(&[("volume", "5"), ("upscaler", "FSR")]));

        write_settings(&root, &map(&[("upscaler", "dlss"), ("language", "zh-CN")])).unwrap();
        let bytes = raw(&file);
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_eq!(String::from_utf8(bytes).unwrap(), "[audio]\r\nvolume = 5 ; loud\r\n[picture]\r\nlanguage = zh-CN\r\nupscaler = dlss\r\n");
    }

    #[test]
    fn settings_create_picture_and_the_folder() {
        let root = temp_root("settings-new");
        write_settings(&root, &map(&[("resolution", "2560x1440")])).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, SETTINGS)).unwrap(), "[picture]\r\nresolution = 2560x1440\r\n");

        let mut lines = vec!["[audio]".to_string(), "volume = 5".to_string()];
        set_settings(&mut lines, &map(&[("borderless", "on")]));
        assert_eq!(lines, ["[picture]", "borderless = on", "[audio]", "volume = 5"]);
    }

    #[test]
    fn bindings_replace_remove_and_append() {
        let root = temp_root("bindings");
        let file = path(&root, BINDINGS);
        std::fs::write(&file, "# keys\r\nMoveUp = W # forward\r\nRT = Mouse1\r\nA = Shift, Enter\r\n").unwrap();
        assert_eq!(read_bindings(&root), map(&[("A", "Shift, Enter"), ("MoveUp", "W"), ("RT", "Mouse1")]));

        write_bindings(&root, &map(&[("MoveUp", "z,  Up"), ("RT", ""), ("Y", "F"), ("LB", "")])).unwrap();
        let bytes = raw(&file);
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_eq!(String::from_utf8(bytes).unwrap(), "# keys\r\nMoveUp = z, Up\r\nA = Shift, Enter\r\nY = F\r\n");
    }

    #[test]
    fn bindings_are_not_created_empty() {
        let root = temp_root("bindings-none");
        write_bindings(&root, &map(&[("MoveUp", ""), ("RT", " , ")])).unwrap();
        assert!(!path(&root, BINDINGS).exists());
        write_bindings(&root, &map(&[("MoveUp", "W")])).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, BINDINGS)).unwrap(), "MoveUp = W\r\n");
    }

    #[test]
    fn bindings_name_the_bad_key() {
        for good in ["a", "Z", "7", "space", "Mouse5", "BACKSPACE", "Esc"] {
            assert!(is_key_name(good), "{good}");
        }
        for bad in ["F1", "Mouse6", "Mouse", "LeftShift", "é", ""] {
            assert!(!is_key_name(bad), "{bad}");
        }
        let root = temp_root("bindings-bad");
        let err = write_bindings(&root, &map(&[("MoveUp", "W, F1, Mouse9")])).unwrap_err();
        assert_eq!(err, "MoveUp: not a key: F1, Mouse9");
        assert!(check_bindings(&map(&[("Move Up", "W")])).is_err());
        assert!(!path(&root, BINDINGS).exists());
    }

    #[test]
    fn launcher_ini_round_trip() {
        let root = temp_root("launcher");
        assert_eq!(read_launcher(&root), None);
        assert!(read_update_check(&root));
        write_launcher(&root, "s", true, true).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, LAUNCHER)).unwrap(), "s\r\nintro = on\r\n");
        assert_eq!(read_launcher(&root), Some(("s".into(), true)));

        std::fs::write(path(&root, LAUNCHER), "X\r\n; mine\r\nIntro = ON\r\n").unwrap();
        assert_eq!(read_launcher(&root), Some(("x".into(), true)));
        write_launcher(&root, "x", false, true).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, LAUNCHER)).unwrap(), "x\r\n; mine\r\nintro = off\r\n");

        std::fs::write(path(&root, LAUNCHER), "s").unwrap();
        assert_eq!(read_launcher(&root), Some(("s".into(), false)));
        assert!(read_update_check(&root));
    }

    #[test]
    fn the_update_check_line_sits_beside_the_console_and_intro() {
        let root = temp_root("launcher-update");
        std::fs::write(path(&root, LAUNCHER), "s\r\n").unwrap();
        write_launcher(&root, "s", false, false).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, LAUNCHER)).unwrap(), "s\r\nintro = off\r\nupdate_check = off\r\n");
        assert_eq!(read_launcher(&root), Some(("s".into(), false)));
        assert!(!read_update_check(&root));
        write_launcher(&root, "x", true, true).unwrap();
        assert_eq!(std::fs::read_to_string(path(&root, LAUNCHER)).unwrap(), "x\r\nintro = on\r\nupdate_check = on\r\n");
        assert!(read_update_check(&root));
    }

    #[test]
    fn values_that_would_break_a_file_are_refused() {
        assert!(check_values(OPTIONS, &map(&[("frame_rate", "60")]), &[';', '#']).is_ok());
        assert!(check_values(OPTIONS, &map(&[("frame_rate", "60\r\nx = 1")]), &[';', '#']).is_err());
        assert!(check_values(OPTIONS, &map(&[("frame_rate", "a=b")]), &[';', '#']).is_err());
        assert!(check_values(OPTIONS, &map(&[("Frame_Rate", "60")]), &[';', '#']).is_err());
        assert!(check_values(OPTIONS, &map(&[("frame_rate", "6;0")]), &[';', '#']).is_err());
        assert!(check_values(SETTINGS, &map(&[("upscaler_mode", "ultra performance")]), &[';']).is_ok());
    }

    #[test]
    fn larpcity_options_never_take_default_and_keep_other_lines() {
        assert!(check_larpcity_options(&map(&[("frame_rate", "60"), ("stream_budget", "2000")])).is_ok());
        assert!(check_larpcity_options(&map(&[("stream_budget", "default")])).is_ok());
        for bad in [
            map(&[("frame_rate", "default")]),
            map(&[("frame_rate", "45")]),
            map(&[("frame_rate", "")]),
            map(&[("stream_budget", "0")]),
            map(&[("stream_budget", "12345678")]),
            map(&[("stream_budget", "2k")]),
            map(&[("xess_fg", "off")]),
        ] {
            assert!(check_larpcity_options(&bad).is_err(), "{bad:?}");
        }
        let root = temp_root("options-city");
        std::fs::write(path(&root, OPTIONS), "; What series-x.cmd and series-s.cmd start the game with\r\n\r\n; Frames a second\r\nframe_rate = 60\r\n\r\n; budget\r\nstream_budget = default\r\nmy_note = kept\r\n").unwrap();
        let values = map(&[("frame_rate", "40"), ("stream_budget", "3000")]);
        check_larpcity_options(&values).unwrap();
        write_options(&root, &values).unwrap();
        assert_eq!(
            std::fs::read_to_string(path(&root, OPTIONS)).unwrap(),
            "; What series-x.cmd and series-s.cmd start the game with\r\n\r\n; Frames a second\r\nframe_rate = 40\r\n\r\n; budget\r\nstream_budget = 3000\r\nmy_note = kept\r\n"
        );
    }

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|l| l.to_string()).collect()
    }

    const CLEAR: &str = "Get-ChildItem env:LARP_* | ForEach-Object { Remove-Item \"env:$($_.Name)\" }";

    #[test]
    fn present_size_goes_after_the_clearing_line_only_when_it_changes() {
        let mut script = lines(&["# LARP_PRESENT_SIZE is not set here", CLEAR, "$env:LARP_CACHE_DIR = 'c'"]);
        assert_eq!(parse_present_size(&script).as_deref(), Some("largest"));
        assert_eq!(set_present_size(&mut script, "largest"), Ok(false));
        assert_eq!(set_present_size(&mut script, "game"), Ok(true));
        assert_eq!(script, lines(&["# LARP_PRESENT_SIZE is not set here", CLEAR, "$env:LARP_PRESENT_SIZE = 'game'", "$env:LARP_CACHE_DIR = 'c'"]));
        assert_eq!(parse_present_size(&script).as_deref(), Some("game"));
        assert_eq!(set_present_size(&mut script, "game"), Ok(false));
        assert_eq!(set_present_size(&mut script, "largest"), Ok(true));
        assert_eq!(script[2], "$env:LARP_PRESENT_SIZE = 'largest'");
        assert!(set_present_size(&mut script, "4k").is_err());
    }

    #[test]
    fn a_hand_set_present_size_is_changed_in_place() {
        let mut script = lines(&[CLEAR, "$env:LARP_RT_WHOLE = '1'", "  $Env:larp_present_size = \"GAME\"", "$env:LARP_TAKEN_FILL = '0'"]);
        assert_eq!(parse_present_size(&script).as_deref(), Some("game"));
        assert_eq!(set_present_size(&mut script, "game"), Ok(false));
        assert_eq!(set_present_size(&mut script, "largest"), Ok(true));
        assert_eq!(script, lines(&[CLEAR, "$env:LARP_RT_WHOLE = '1'", "  $env:LARP_PRESENT_SIZE = 'largest'", "$env:LARP_TAKEN_FILL = '0'"]));
    }

    #[test]
    fn present_size_set_some_other_way_is_left_alone() {
        for script in [
            lines(&["$env:LARP_CACHE_DIR = 'c'"]),
            lines(&[CLEAR, "if ($x) { $env:LARP_PRESENT_SIZE = 'game' }"]),
            lines(&[CLEAR, "$env:LARP_PRESENT_SIZE = $opt['present']"]),
            lines(&[CLEAR, "$env:LARP_PRESENT_SIZE = 'game'", "$env:LARP_PRESENT_SIZE = 'largest'"]),
        ] {
            assert_eq!(parse_present_size(&script), None, "{script:?}");
            let mut copy = script.clone();
            assert!(set_present_size(&mut copy, "game").is_err());
            assert_eq!(copy, script);
        }
    }

    #[test]
    fn present_size_keeps_the_rest_of_launch_ps1() {
        let root = temp_root("launch");
        assert_eq!(read_present_size(&root), None);
        assert!(plan_present_size(&root, "game").is_err());
        let file = path(&root, LAUNCH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("\u{feff}param([switch]$Intro)\r\n{CLEAR}\r\n$env:LARP_CACHE_DIR = 'c'\r\n")).unwrap();
        assert_eq!(read_present_size(&root).as_deref(), Some("largest"));
        assert!(plan_present_size(&root, "largest").unwrap().is_none());
        write_launch(&root, &plan_present_size(&root, "game").unwrap().unwrap()).unwrap();
        assert_eq!(raw(&file), format!("\u{feff}param([switch]$Intro)\r\n{CLEAR}\r\n$env:LARP_PRESENT_SIZE = 'game'\r\n$env:LARP_CACHE_DIR = 'c'\r\n").as_bytes());
        std::fs::write(&file, b"# caf\xe9\r\nGet-ChildItem env:LARP_* | Remove-Item\r\n").unwrap();
        assert_eq!(read_present_size(&root), None);
    }

    #[test]
    fn present_size_keeps_the_scripts_own_line_endings() {
        let root = temp_root("launch-lf");
        let file = path(&root, LAUNCH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("a\r\n{CLEAR}\n$env:LARP_RT_WHOLE = '1'\n")).unwrap();
        write_launch(&root, &plan_present_size(&root, "game").unwrap().unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("a\r\n{CLEAR}\n$env:LARP_PRESENT_SIZE = 'game'\n$env:LARP_RT_WHOLE = '1'\n"));
        write_launch(&root, &plan_present_size(&root, "largest").unwrap().unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("a\r\n{CLEAR}\n$env:LARP_PRESENT_SIZE = 'largest'\n$env:LARP_RT_WHOLE = '1'\n"));
        std::fs::write(&file, CLEAR).unwrap();
        write_launch(&root, &plan_present_size(&root, "game").unwrap().unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{CLEAR}\r\n$env:LARP_PRESENT_SIZE = 'game'\r\n"));
    }

    #[test]
    fn the_present_size_line_survives_the_clearing_in_powershell() {
        let root = temp_root("launch-run");
        let file = path(&root, LAUNCH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("{CLEAR}\r\nif ([Environment]::GetEnvironmentVariable('LARP_' + 'PRESENT_SIZE') -ne 'game') {{ exit 3 }}\r\nexit 0\r\n")).unwrap();
        let run = || {
            std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&file)
                .env("LARP_PRESENT_SIZE", "game")
                .status()
                .unwrap()
                .code()
        };
        assert_eq!(run(), Some(3), "an inherited LARP_PRESENT_SIZE is cleared");
        write_launch(&root, &plan_present_size(&root, "game").unwrap().unwrap()).unwrap();
        assert_eq!(run(), Some(0));
    }

    #[test]
    fn game_dir_is_written_with_a_bom_and_read_with_or_without() {
        let root = temp_root("game-dir");
        assert_eq!(read_game_dir(&root), None);
        std::fs::write(path(&root, GAME_DIR), "\u{feff}D:\\Games\\Title  \r\n").unwrap();
        assert_eq!(read_game_dir(&root), Some(PathBuf::from("D:\\Games\\Title")));
        write_game_dir(&root, Path::new("E:\\Game")).unwrap();
        assert_eq!(raw(&path(&root, GAME_DIR)), "\u{feff}E:\\Game\r\n".as_bytes());
        assert_eq!(read_game_dir(&root), Some(PathBuf::from("E:\\Game")));
    }
}
