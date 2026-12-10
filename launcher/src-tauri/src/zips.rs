//! The logs zip for a bug report, and the settings zip (export and import).

use crate::builds::BuildId;
use crate::ini::{self, BINDINGS, CONTROLS, LAUNCHER, OPTIONS, SETTINGS};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The files of a settings zip, by their entry name (a path under the package folder).
pub const SETTINGS_FILES: [&str; 4] = [OPTIONS, BINDINGS, LAUNCHER, SETTINGS];
/// LarpCity keeps its graphics in the game (F10) and its keys in controls.ini.
pub const LARPCITY_SETTINGS_FILES: [&str; 3] = [OPTIONS, CONTROLS, LAUNCHER];

pub fn settings_files(build: Option<BuildId>) -> &'static [&'static str] {
    if build == Some(BuildId::LarpCity) { &LARPCITY_SETTINGS_FILES } else { &SETTINGS_FILES }
}

const MAX_SETTINGS_FILE: u64 = 4 * 1024 * 1024;

fn write_zip(to: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", to.display());
    let file = std::fs::File::create(to).map_err(|e| fail(&e))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options).map_err(|e| fail(&e))?;
        zip.write_all(bytes).map_err(|e| fail(&e))?;
    }
    zip.finish().map_err(|e| fail(&e))?;
    Ok(())
}

fn replace_bytes(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    if from.is_empty() {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// Replaces `\Users\<name>` and `/Users/<name>` with `<user>`, byte for byte, so logs that are
/// not UTF-8 stay as they were.
pub fn without_user(bytes: &[u8], user: &str) -> Vec<u8> {
    if user.is_empty() {
        return bytes.to_vec();
    }
    let back = replace_bytes(bytes, format!("\\Users\\{user}").as_bytes(), b"\\Users\\<user>");
    replace_bytes(&back, format!("/Users/{user}").as_bytes(), b"/Users/<user>")
}

/// Applies [`without_user`] with the current Windows user name.
pub fn scrub(text: &str) -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    String::from_utf8_lossy(&without_user(text.as_bytes(), &user)).into_owned()
}

fn entry_name(root: &Path, file: &Path) -> String {
    file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

fn find_in_data(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            find_in_data(&path, out);
        } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("settings.ini") || n.eq_ignore_ascii_case("crashes.log")) {
            out.push(path);
        }
    }
}

/// The files a logs zip holds: `logs\*.log` (and a `.log.err` a closed launcher left), options.ini, and every settings.ini and crashes.log
/// under `data\`.
pub fn log_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("logs"))
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| { let n = n.to_ascii_lowercase(); n.ends_with(".log") || n.ends_with(".log.err") })).collect())
        .unwrap_or_default();
    files.sort();
    let options = ini::path(root, OPTIONS);
    if options.is_file() {
        files.push(options);
    }
    find_in_data(&root.join("data"), &mut files);
    files
}

/// Makes `<root>\larp-logs-<stamp>.zip` with the user name taken out of every file.
pub fn zip_logs(root: &Path, user: &str, stamp: &str) -> Result<PathBuf, String> {
    let files = log_files(root);
    if files.is_empty() {
        return Err("No logs yet: start the game once.".into());
    }
    let mut entries = Vec::new();
    for file in &files {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", entry_name(root, file)))?;
        entries.push((entry_name(root, file), without_user(&bytes, user)));
    }
    let to = root.join(format!("larp-logs-{stamp}.zip"));
    write_zip(&to, &entries)?;
    Ok(to)
}

/// Saves the build's settings files that exist into a zip at `to`.
pub fn export_settings(root: &Path, to: &Path, build: Option<BuildId>) -> Result<(), String> {
    let mut entries = Vec::new();
    for &name in settings_files(build) {
        let file = ini::path(root, name);
        if file.is_file() {
            entries.push((name.to_string(), std::fs::read(&file).map_err(|e| format!("{name}: {e}"))?));
        }
    }
    write_zip(to, &entries)
}

/// Puts the settings files of the zip at `from` back, after saving the current ones to
/// `<root>\settings-before-import-<stamp>.zip`. Entry names are only compared with the build's
/// [`settings_files`]; the files written are named by that list, never by the zip. In a LarpCity
/// folder an options.ini whose frame_rate or stream_budget LarpCity refuses is not taken.
pub fn import_settings(root: &Path, from: &Path, stamp: &str, build: Option<BuildId>) -> Result<(), String> {
    let files = settings_files(build);
    let file = std::fs::File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("not a zip: {e}"))?;
    let mut found: Vec<(&str, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let Some(&known) = files.iter().find(|k| k.eq_ignore_ascii_case(&name)) else { continue };
        if found.iter().any(|(k, _)| *k == known) {
            continue;
        }
        if entry.size() > MAX_SETTINGS_FILE {
            return Err(format!("{known} in this zip is too large to be a settings file"));
        }
        let mut bytes = Vec::new();
        entry.by_ref().take(MAX_SETTINGS_FILE + 1).read_to_end(&mut bytes).map_err(|e| format!("{known}: {e}"))?;
        if bytes.len() as u64 > MAX_SETTINGS_FILE {
            return Err(format!("{known} in this zip is too large to be a settings file"));
        }
        found.push((known, bytes));
    }
    if found.is_empty() {
        return Err("There are no larp settings in this zip.".into());
    }
    if build == Some(BuildId::LarpCity) {
        if let Some((_, bytes)) = found.iter().find(|(k, _)| *k == OPTIONS) {
            let lines: Vec<String> = String::from_utf8_lossy(bytes).lines().map(str::to_string).collect();
            let mut used = ini::parse_options(&lines);
            used.retain(|k, _| k == "frame_rate" || k == "stream_budget");
            ini::check_larpcity_options(&used).map_err(|e| format!("This zip's settings are not for LarpCity ({e}). Nothing was imported."))?;
        }
    }
    export_settings(root, &root.join(format!("settings-before-import-{stamp}.zip")), build)?;
    for (name, bytes) in found {
        let to = ini::path(root, name);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{name}: {e}"))?;
        }
        std::fs::write(&to, bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::tests::temp_root;

    fn zip_of(to: &Path, entries: &[(&str, &str)]) {
        let entries: Vec<(String, Vec<u8>)> = entries.iter().map(|(n, t)| (n.to_string(), t.as_bytes().to_vec())).collect();
        write_zip(to, &entries).unwrap();
    }

    fn names(zip: &Path) -> Vec<String> {
        let mut z = ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
        (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect()
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        out.sort();
        out
    }

    #[test]
    fn import_refuses_unknown_entry_names() {
        let root = temp_root("import-bad");
        let package = root.join("package");
        std::fs::create_dir_all(&package).unwrap();
        let zip = root.join("evil.zip");
        zip_of(&zip, &[("../options.ini", "x = 1"), ("bin/launch.ps1", "evil"), ("options.ini.bak", "x"), ("/options.ini", "x"), ("data/7952987A/../../options.ini", "x")]);
        assert_eq!(import_settings(&package, &zip, "stamp", None).unwrap_err(), "There are no larp settings in this zip.");
        assert!(files_in(&package).is_empty());
        assert_eq!(files_in(&root), ["evil.zip", "package"]);
    }

    #[test]
    fn import_writes_only_the_known_files_and_keeps_a_copy() {
        let root = temp_root("import");
        std::fs::write(root.join(OPTIONS), "frame_rate = 30\r\n").unwrap();
        let zip = root.join("settings.zip");
        zip_of(&zip, &[("options.ini", "frame_rate = 60\r\n"), ("data\\7952987A\\settings.ini", "[picture]\r\n"), ("bin/larp.exe", "evil"), ("../launcher.ini", "s")]);
        import_settings(&root, &zip, "20261209-120000", None).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(OPTIONS)).unwrap(), "frame_rate = 60\r\n");
        assert_eq!(std::fs::read_to_string(ini::path(&root, SETTINGS)).unwrap(), "[picture]\r\n");
        assert!(!root.join("bin").exists() && !root.join(LAUNCHER).exists());
        assert!(!root.parent().unwrap().join(LAUNCHER).exists());
        let before = root.join("settings-before-import-20261209-120000.zip");
        assert_eq!(names(&before), ["options.ini"]);
    }

    #[test]
    fn export_uses_forward_slashes() {
        let root = temp_root("export");
        std::fs::write(root.join(BINDINGS), "MoveUp = W\r\n").unwrap();
        crate::ini::write_settings(&root, &[("resolution".to_string(), "default".to_string())].into()).unwrap();
        let to = root.join("out.zip");
        export_settings(&root, &to, None).unwrap();
        assert_eq!(names(&to), ["bindings.ini", "data/7952987A/settings.ini"]);
    }

    #[test]
    fn larpcity_settings_are_its_own_files_and_refuse_a_default_frame_rate() {
        let root = temp_root("import-city");
        std::fs::write(root.join(OPTIONS), "frame_rate = 30\r\n").unwrap();
        std::fs::write(root.join(BINDINGS), "MoveUp = W\r\n").unwrap();
        std::fs::write(root.join(CONTROLS), "move_up = W\r\n").unwrap();
        let out = root.join("out.zip");
        export_settings(&root, &out, Some(BuildId::LarpCity)).unwrap();
        assert_eq!(names(&out), ["options.ini", "controls.ini"]);

        let amd = root.join("amd.zip");
        zip_of(&amd, &[("options.ini", "frame_rate = default\r\nxess_fg = 2\r\n"), ("bindings.ini", "MoveUp = Z\r\n")]);
        let err = import_settings(&root, &amd, "s1", Some(BuildId::LarpCity)).unwrap_err();
        assert!(err.contains("not for LarpCity"), "{err}");
        assert_eq!(std::fs::read_to_string(root.join(OPTIONS)).unwrap(), "frame_rate = 30\r\n");

        let city = root.join("city.zip");
        zip_of(&city, &[("options.ini", "frame_rate = 40\r\nstream_budget = default\r\n"), ("controls.ini", "move_up = Z\r\n"), ("data/7952987A/settings.ini", "x")]);
        import_settings(&root, &city, "s2", Some(BuildId::LarpCity)).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(CONTROLS)).unwrap(), "move_up = Z\r\n");
        assert!(!ini::path(&root, SETTINGS).exists());
        assert_eq!(std::fs::read_to_string(root.join(BINDINGS)).unwrap(), "MoveUp = W\r\n");
    }

    #[test]
    fn logs_zip_keeps_paths_and_takes_out_the_user() {
        let root = temp_root("logs");
        assert_eq!(zip_logs(&root, "pat", "s").unwrap_err(), "No logs yet: start the game once.");
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(root.join("logs").join("play.log"), b"C:\\Users\\pat\\x /Users/pat/y \xff Users\\patty").unwrap();
        std::fs::write(root.join("logs").join("notes.txt"), "no").unwrap();
        std::fs::write(root.join("logs").join(crate::shaders::BUILD_LOG), "preload: nothing listed").unwrap();
        std::fs::write(root.join("logs").join(crate::shaders::ASIDE), "set aside during a build").unwrap();
        for dir in ["data/7952987A", "data/other"] {
            let d = ini::path(&root, dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("settings.ini"), "[picture]").unwrap();
        }
        let zip = zip_logs(&root, "pat", "20261209-101010").unwrap();
        assert_eq!(zip, root.join("larp-logs-20261209-101010.zip"));
        assert_eq!(names(&zip), ["logs/play.log", "logs/shader-build.log", "data/7952987A/settings.ini", "data/other/settings.ini"]);
        let mut z = ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        let mut text = Vec::new();
        z.by_name("logs/play.log").unwrap().read_to_end(&mut text).unwrap();
        assert_eq!(text, b"C:\\Users\\<user>\\x /Users/<user>/y \xff Users\\patty");
    }
}
