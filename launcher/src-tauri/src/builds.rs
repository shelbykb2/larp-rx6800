//! The three builds the launcher knows, which one a package folder holds, and installing one
//! into a folder of its own beside the current package.

use crate::ini;
use crate::update::{self, Kind, Limits, MB};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildId {
    #[serde(rename = "rx6800")]
    Rx6800,
    #[serde(rename = "larp-amd")]
    LarpAmd,
    #[serde(rename = "larpcity")]
    LarpCity,
}

pub const ALL: [BuildId; 3] = [BuildId::Rx6800, BuildId::LarpAmd, BuildId::LarpCity];

impl BuildId {
    pub fn id(self) -> &'static str {
        match self {
            BuildId::Rx6800 => "rx6800",
            BuildId::LarpAmd => "larp-amd",
            BuildId::LarpCity => "larpcity",
        }
    }

    pub fn parse(text: &str) -> Option<BuildId> {
        ALL.into_iter().find(|b| b.id() == text)
    }

    pub fn label(self) -> &'static str {
        match self {
            BuildId::Rx6800 => "larp-rx6800",
            BuildId::LarpAmd => "larp-amd",
            BuildId::LarpCity => "LarpCity",
        }
    }

    /// The name of the folder an install makes beside the current package.
    pub fn folder(self) -> &'static str {
        match self {
            BuildId::Rx6800 => "larp-rx6800",
            BuildId::LarpAmd => "larp-amd",
            BuildId::LarpCity => "LarpCity-NVIDIA",
        }
    }

    pub fn project(self) -> &'static str {
        match self {
            BuildId::Rx6800 => "https://github.com/shelbykb2/larp-rx6800",
            BuildId::LarpAmd => "https://github.com/iceboerg00/larp-amd",
            BuildId::LarpCity => "https://github.com/larpcity/larp",
        }
    }

    /// The prefix of the build's release tags.
    pub fn tag_prefix(self) -> &'static str {
        match self {
            BuildId::Rx6800 => "rx6800-",
            BuildId::LarpAmd => "amd-",
            BuildId::LarpCity => "v",
        }
    }
}

/// `bin\launcher-build.txt`: which build the launcher installed into the folder, and its tag.
pub const MARKER: &str = "launcher-build.txt";

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub id: BuildId,
    pub tag: Option<String>,
}

pub fn read_marker(root: &Path) -> Option<Marker> {
    let lines = ini::load(&root.join("bin").join(MARKER)).lines;
    let value = |key: &str| lines.iter().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| v.trim().to_string());
    let id = BuildId::parse(&value("id")?)?;
    let tag = value("tag").filter(|t| update::valid_tag(t, id.tag_prefix()));
    Some(Marker { id, tag })
}

pub fn write_marker(root: &Path, id: BuildId, tag: Option<&str>) -> Result<(), String> {
    let file = root.join("bin").join(MARKER);
    let mut text = format!("id={}\r\n", id.id());
    if let Some(tag) = tag {
        text.push_str(&format!("tag={tag}\r\n"));
    }
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Rewrites the marker's tag, keeping its build; without a marker nothing is written.
pub fn set_marker_tag(root: &Path, tag: Option<&str>) -> Result<(), String> {
    match read_marker(root) {
        Some(m) => write_marker(root, m.id, tag),
        None => Ok(()),
    }
}

/// The build in the folder: the marker's, else what its files say; `None` when not recognised.
pub fn detect(root: &Path) -> Option<BuildId> {
    if let Some(m) = read_marker(root) {
        return Some(m.id);
    }
    if root.join("bin").join(update::RELEASE_FILE).is_file() {
        return Some(BuildId::Rx6800);
    }
    let build_txt = ini::load(&root.join("BUILD.txt")).lines;
    if build_txt.first().is_some_and(|l| l.trim_start().starts_with("LarpCity")) {
        return Some(BuildId::LarpCity);
    }
    if root.join("bin").join("launcher.ps1").is_file() || build_txt.iter().any(|l| l.contains("larp-amd")) {
        return Some(BuildId::LarpAmd);
    }
    None
}

pub fn is_package(dir: &Path) -> bool {
    dir.join("bin").join("launch.ps1").is_file()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// One folder per build: the current folder and the package folders beside it (one level), the
/// current one first, then the one with the build's own folder name, then by name.
pub fn installed(root: &Path) -> Vec<(BuildId, PathBuf)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(parent) = root.parent() {
        if let Ok(entries) = std::fs::read_dir(parent) {
            let mut dirs: Vec<PathBuf> = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
            dirs.sort();
            candidates.extend(dirs.into_iter().filter(|d| !same_dir(d, root) && is_package(d)));
        }
    }
    let mut found = Vec::new();
    for build in ALL {
        if detect(root) == Some(build) {
            found.push((build, root.to_path_buf()));
            continue;
        }
        let mine: Vec<&PathBuf> = candidates.iter().filter(|d| detect(d) == Some(build)).collect();
        let named = mine.iter().find(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case(build.folder())));
        if let Some(dir) = named.or(mine.first()) {
            found.push((build, (*dir).clone()));
        }
    }
    found
}

fn partial_of(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".partial");
    target.with_file_name(name)
}

/// The folder an install of `build` goes to: `<parent>\<folder>`, or `-2`, `-3` ... when that name
/// is taken by something else.
pub fn target_for(parent: &Path, build: BuildId) -> Result<PathBuf, String> {
    for n in 1..100 {
        let name = if n == 1 { build.folder().to_string() } else { format!("{}-{n}", build.folder()) };
        let target = parent.join(name);
        if is_package(&target) && detect(&target) == Some(build) {
            return Err(format!("{} is already installed in {}.", build.label(), target.display()));
        }
        if !target.exists() && !partial_of(&target).exists() {
            return Ok(target);
        }
    }
    Err(format!("No free folder name for {} next to the package.", build.label()))
}

/// The SHA-256 from GitHub is what a full package is trusted by: it necessarily holds scripts and
/// DLLs, so there is no list of allowed names, only of allowed places.
pub const FULL_LIMITS: Limits = Limits { download: 400 * MB, unpacked: 2048 * MB, entries: 10_000 };

/// LarpCity's `bin/shader-replace/nvidia-od/heap-2097152/<hash>.dxil` has four folders above it.
const MAX_FOLDERS: usize = 4;
const ROOT_EXTENSIONS: [&str; 5] = ["txt", "ini", "cmd", "bat", "md"];
const LARPCITY_PREFIX: &str = "Larp/";
const LARPCITY_IGNORED: &str = "INSTALL-UPDATE.txt";

/// Where a zip entry goes in the package folder (`/`-separated, a folder ending in `/`); `None`
/// for an entry that is skipped, an error for one that refuses the whole zip.
pub fn package_path(raw: &str, build: BuildId) -> Result<Option<String>, String> {
    let name = raw.replace('\\', "/");
    let refuse = || Err(format!("The zip holds {raw:?}, which a package may not contain. Nothing was changed."));
    if name.chars().any(char::is_control) {
        return refuse();
    }
    let name = if build == BuildId::LarpCity {
        if name == LARPCITY_IGNORED {
            return Ok(None);
        }
        match name.strip_prefix(LARPCITY_PREFIX) {
            Some(rest) => rest.to_string(),
            None => return refuse(),
        }
    } else {
        name
    };
    if name.is_empty() {
        return Ok(None);
    }
    if name.starts_with('/') || name.contains(':') {
        return refuse();
    }
    let folder = name.ends_with('/');
    let trimmed = name.trim_end_matches('/');
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.ends_with('.') || p.ends_with(' ')) || parts.len() > MAX_FOLDERS + 1 {
        return refuse();
    }
    let root_file = parts.len() == 1
        && !folder
        && trimmed.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && ROOT_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(ext)));
    if parts[0] != "bin" && !root_file {
        return refuse();
    }
    Ok(Some(if folder { format!("{trimmed}/") } else { trimmed.to_string() }))
}

/// What an extracted package holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PackageContents {
    pub pdb: bool,
    pub shaders: bool,
    pub files: usize,
}

/// Checks every entry of a full package zip, then unpacks it into `dest`, which must not exist
/// yet. Any entry a package may not hold fails the whole zip before `dest` is made.
pub fn extract_package(zip_path: &Path, build: BuildId, dest: &Path, limits: &Limits) -> Result<PackageContents, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("The download is not a zip: {e}"))?;
    if zip.len() > limits.entries {
        return Err(format!("The zip has {} entries, more than a package may have.", zip.len()));
    }
    let mut seen = HashSet::new();
    let mut declared = 0u64;
    let mut contents = PackageContents::default();
    let mut exe = None;
    let mut script = false;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| format!("The zip cannot be read: {e}"))?;
        let raw = std::str::from_utf8(entry.name_raw()).map_err(|_| "The zip has an entry whose name is not UTF-8.".to_string())?;
        let Some(path) = package_path(raw, build)? else { continue };
        if !seen.insert(path.trim_end_matches('/').to_lowercase()) {
            return Err(format!("The zip holds {raw:?} twice. Nothing was changed."));
        }
        if entry.is_symlink() || entry.encrypted() || path.ends_with('/') != entry.is_dir() {
            return Err(format!("The zip's {raw:?} is not a plain file or folder. Nothing was changed."));
        }
        if entry.is_dir() {
            continue;
        }
        declared = declared.saturating_add(entry.size());
        if declared > limits.unpacked {
            return Err(format!("The zip unpacks to more than {} MB. Nothing was changed.", limits.unpacked / MB));
        }
        match path.as_str() {
            "bin/larp.exe" => exe = Some(i),
            "bin/launch.ps1" => script = true,
            "bin/larp.pdb" => contents.pdb = true,
            p if p.starts_with("bin/shader-replace/") => contents.shaders = true,
            _ => {}
        }
        files.push((i, path));
    }
    let Some(exe) = exe else { return Err("The zip has no bin/larp.exe. Nothing was changed.".into()) };
    if !script {
        return Err("The zip has no bin/launch.ps1. Nothing was changed.".into());
    }
    let mut head = [0u8; 2];
    zip.by_index(exe).map_err(|e| e.to_string())?.read_exact(&mut head).map_err(|_| "The zip's bin/larp.exe is not a Windows program. Nothing was changed.".to_string())?;
    if head != *b"MZ" {
        return Err("The zip's bin/larp.exe is not a Windows program. Nothing was changed.".into());
    }
    if dest.exists() {
        return Err(format!("{} is in the way.", dest.display()));
    }
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut left = limits.unpacked;
    for (i, path) in files {
        let mut entry = zip.by_index(i).map_err(|e| format!("{path}: {e}"))?;
        let to = ini::path(dest, &path);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut out = File::create_new(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        let n = std::io::copy(&mut entry.by_ref().take(left + 1), &mut out).map_err(|e| format!("{path}: {e}"))?;
        if n > left {
            return Err(format!("The zip unpacks to more than {} MB. Nothing was changed.", limits.unpacked / MB));
        }
        left -= n;
        contents.files += 1;
    }
    Ok(contents)
}

/// `rx6800-4.6.1-r2` is laid over larp-amd's `amd-4.6.1`.
pub fn base_tag(rx6800_tag: &str) -> Option<String> {
    let rest = rx6800_tag.strip_prefix(BuildId::Rx6800.tag_prefix())?;
    let version = match rest.rsplit_once("-r") {
        Some((head, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => rest,
    };
    let tag = format!("{}{version}", BuildId::LarpAmd.tag_prefix());
    update::valid_tag(&tag, BuildId::LarpAmd.tag_prefix()).then_some(tag)
}

/// The build to suggest for a graphics card.
pub fn suggestion(vendor: &str, name: &str) -> Option<BuildId> {
    match vendor {
        "NVIDIA" => Some(BuildId::LarpCity),
        "AMD" if name.to_ascii_uppercase().contains("RX 6800") => Some(BuildId::Rx6800),
        "AMD" => Some(BuildId::LarpAmd),
        _ => None,
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
        let kind = entry.file_type().map_err(|e| format!("{}: {e}", entry.path().display()))?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
    }
    Ok(())
}

/// Lays an extracted rx6800 release over a freshly unpacked larp-amd package: larp.exe and
/// larp.pdb replace the package's, its shaders join the package's set.
fn lay_over(root: &Path, staging: &Path, contents: &update::Contents) -> Result<(), String> {
    let bin = root.join("bin");
    let staged = staging.join("bin");
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if contents.shaders {
        let into = bin.join("shader-replace");
        std::fs::create_dir_all(&into).map_err(|e| io(&into, e))?;
        let from = staged.join("shader-replace");
        for entry in std::fs::read_dir(&from).map_err(|e| io(&from, e))? {
            let entry = entry.map_err(|e| io(&from, e))?;
            let to = into.join(entry.file_name());
            std::fs::rename(entry.path(), &to).map_err(|e| io(&to, e))?;
        }
    }
    if contents.pdb {
        std::fs::rename(staged.join("larp.pdb"), bin.join("larp.pdb")).map_err(|e| io(&bin.join("larp.pdb"), e))?;
    }
    std::fs::rename(staged.join("larp.exe"), bin.join("larp.exe")).map_err(|e| io(&bin.join("larp.exe"), e))
}

/// An install from zips already downloaded and verified.
pub struct Install<'a> {
    pub build: BuildId,
    pub target: &'a Path,
    /// The full package: larp-amd's for rx6800.
    pub package_zip: &'a Path,
    pub package_tag: &'a str,
    /// rx6800's release zip and tag, laid over the package.
    pub overlay: Option<(&'a Path, &'a str)>,
    /// The package folder the launcher runs from.
    pub from_root: &'a Path,
    pub launcher_exe: Option<&'a Path>,
    pub console: &'a str,
    pub copy_data: bool,
    pub made: u64,
}

fn finish(i: &Install, partial: &Path) -> Result<(), String> {
    let mut tag = i.package_tag;
    if let Some((zip, overlay_tag)) = i.overlay {
        let staging = partial.join("updates").join(format!("staging-{overlay_tag}"));
        let contents = update::extract(zip, Kind::Runtime, &staging, &update::LIMITS)?;
        lay_over(partial, &staging, &contents)?;
        std::fs::remove_dir_all(partial.join("updates")).map_err(|e| e.to_string())?;
        let release = partial.join("bin").join(update::RELEASE_FILE);
        std::fs::write(&release, format!("{overlay_tag}\r\n")).map_err(|e| format!("{}: {e}", release.display()))?;
        let line = format!("larp-rx6800 {overlay_tag} laid over {} by the launcher, {}", i.package_tag, update::utc_date(i.made));
        update::append_line(&partial.join("BUILD.txt"), &line)?;
        tag = overlay_tag;
    }
    let game_dir = ini::path(i.from_root, ini::GAME_DIR);
    if game_dir.is_file() {
        std::fs::copy(&game_dir, ini::path(partial, ini::GAME_DIR)).map_err(|e| format!("{}: {e}", ini::GAME_DIR))?;
    }
    if let Some(exe) = i.launcher_exe {
        let to = partial.join("bin").join(update::LAUNCHER_EXE);
        std::fs::copy(exe, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        update::write_cmd_if_missing(partial)?;
    }
    ini::write_launcher(partial, i.console, false, true)?;
    write_marker(partial, i.build, Some(tag))?;
    let data = i.from_root.join("data");
    if i.copy_data && data.is_dir() {
        copy_dir(&data, &partial.join("data"))?;
    }
    Ok(())
}

/// Unpacks into `<target>.partial`, makes it ready to start, then renames it to `target`; on a
/// failure the partial folder is removed and `target` is never made.
pub fn install_local(i: &Install) -> Result<(), String> {
    if i.target.exists() {
        return Err(format!("{} is in the way.", i.target.display()));
    }
    if i.build == BuildId::Rx6800 && i.overlay.is_none() {
        return Err("larp-rx6800 needs its release laid over the larp-amd package.".into());
    }
    let partial = partial_of(i.target);
    let package_build = if i.build == BuildId::Rx6800 { BuildId::LarpAmd } else { i.build };
    extract_package(i.package_zip, package_build, &partial, &FULL_LIMITS)?;
    let done = finish(i, &partial).and_then(|()| std::fs::rename(&partial, i.target).map_err(|e| format!("{}: {e}", i.target.display())));
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&partial);
    }
    done
}

/// Puts this launcher's exe into the other folder when that has none or an older one, so the
/// switch starts a launcher that knows the builds. Returns the exe to start.
pub fn prepare_switch(target: &Path, running: &Path, running_version: (u64, u64, u64), version_of: impl Fn(&Path) -> Option<(u64, u64, u64)>) -> Result<PathBuf, String> {
    let exe = target.join("bin").join(update::LAUNCHER_EXE);
    if version_of(&exe).is_none_or(|v| v < running_version) {
        let tmp = exe.with_file_name(format!("{}.new", update::LAUNCHER_EXE));
        std::fs::copy(running, &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if let Err(e) = std::fs::rename(&tmp, &exe) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("The launcher in {} could not be replaced (is it running?): {e}", target.display()));
        }
    }
    update::write_cmd_if_missing(target)?;
    Ok(exe)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::ini::tests::temp_root;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    pub fn zip_with(to: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(to).unwrap());
        for (name, bytes) in entries {
            if name.ends_with('/') {
                zip.add_directory(*name, SimpleFileOptions::default()).unwrap();
            } else {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    const EXE: &[u8] = b"MZ larp";

    fn amd_entries(exe: &'static [u8]) -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("BUILD.txt", b"larp.exe built from github.com/iceboerg00/larp-amd, tag amd-4.6.1\r\n"),
            ("options.ini", b"frame_rate = default\r\n"),
            ("bindings.ini", b"MoveUp = W\r\n"),
            ("launcher.cmd", b"@echo off\r\n"),
            ("bin/larp.exe", exe),
            ("bin/launch.ps1", b"param()\r\n"),
            ("bin/launcher.ps1", b"# old launcher\r\n"),
            ("bin/SDL3.dll", b"dll"),
            ("bin/fsr/amd.dll", b"dll"),
            ("bin/shader-replace/1111111111111111.compute.dxil", b"amd shader"),
            ("bin/shader-replace/2222222222222222.compute.dxil", b"amd shader 2"),
        ]
    }

    fn city_entries(update: bool) -> Vec<(&'static str, &'static [u8])> {
        let mut e: Vec<(&str, &[u8])> = vec![
            ("Larp/BUILD.txt", b"LarpCity v1.3.0 - Windows NVIDIA (FULL)\r\n"),
            ("Larp/series-x.cmd", b"@echo off\r\n"),
            ("Larp/controls.example.ini", b"profile = classic\r\n"),
            ("Larp/bin/larp.exe", EXE),
            ("Larp/bin/launch.ps1", b"param()\r\n"),
            ("Larp/bin/shader-replace/nvidia-od/heap-2097152/191ecaed66eea3b1.compute.dxil", b"deep"),
        ];
        if update {
            e.push(("INSTALL-UPDATE.txt", b"read me"));
        } else {
            e.push(("Larp/options.ini", b"frame_rate = 60\r\nstream_budget = default\r\n"));
        }
        e
    }

    #[test]
    fn detection_from_marker_build_txt_and_files() {
        let root = temp_root("detect");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        assert_eq!(detect(&root), None);
        std::fs::write(root.join("BUILD.txt"), "something else\r\n").unwrap();
        assert_eq!(detect(&root), None);
        std::fs::write(root.join("BUILD.txt"), "larp.exe built from github.com/iceboerg00/larp-amd, tag amd-4.6.1\r\n").unwrap();
        assert_eq!(detect(&root), Some(BuildId::LarpAmd));
        std::fs::write(root.join("BUILD.txt"), "x\r\n").unwrap();
        std::fs::write(root.join("bin").join("launcher.ps1"), "").unwrap();
        assert_eq!(detect(&root), Some(BuildId::LarpAmd));
        std::fs::write(root.join("BUILD.txt"), "\u{feff}LarpCity v1.3.0 - Windows NVIDIA (FULL)\r\nlarp-amd is another project\r\n").unwrap();
        assert_eq!(detect(&root), Some(BuildId::LarpCity));
        std::fs::write(root.join("bin").join(update::RELEASE_FILE), "rx6800-4.6.1-r2\r\n").unwrap();
        assert_eq!(detect(&root), Some(BuildId::Rx6800));
        write_marker(&root, BuildId::LarpCity, Some("v1.3.0")).unwrap();
        assert_eq!(detect(&root), Some(BuildId::LarpCity));
        assert_eq!(read_marker(&root), Some(Marker { id: BuildId::LarpCity, tag: Some("v1.3.0".into()) }));
        std::fs::write(root.join("bin").join(MARKER), "id = larp-amd\r\ntag = v1.3.0\r\n").unwrap();
        assert_eq!(read_marker(&root), Some(Marker { id: BuildId::LarpAmd, tag: None }));
        std::fs::write(root.join("bin").join(MARKER), "id=other\r\n").unwrap();
        assert_eq!(read_marker(&root), None);
        assert_eq!(detect(&root), Some(BuildId::Rx6800));
        set_marker_tag(&root, Some("amd-1")).unwrap();
        assert_eq!(read_marker(&root), None, "no marker, nothing written");
    }

    #[test]
    fn base_tags_and_suggestions() {
        assert_eq!(base_tag("rx6800-4.6.1-r2").as_deref(), Some("amd-4.6.1"));
        assert_eq!(base_tag("rx6800-4.6.1-r12").as_deref(), Some("amd-4.6.1"));
        assert_eq!(base_tag("rx6800-4.7").as_deref(), Some("amd-4.7"));
        assert_eq!(base_tag("rx6800-4.6.1-rc"), Some("amd-4.6.1-rc".into()));
        assert_eq!(base_tag("amd-4.6.1"), None);
        assert_eq!(base_tag("rx6800--r1"), None);
        assert_eq!(suggestion("NVIDIA", "NVIDIA GeForce RTX 4070"), Some(BuildId::LarpCity));
        assert_eq!(suggestion("AMD", "AMD Radeon RX 6800 XT"), Some(BuildId::Rx6800));
        assert_eq!(suggestion("AMD", "AMD Radeon RX 7900 XTX"), Some(BuildId::LarpAmd));
        assert_eq!(suggestion("Intel", "Intel(R) Arc(TM) A770"), None);
        assert_eq!(suggestion("Other", ""), None);
    }

    #[test]
    fn package_paths() {
        let ok = |n: &str, b| package_path(n, b).unwrap();
        assert_eq!(ok("bin/larp.exe", BuildId::LarpAmd).as_deref(), Some("bin/larp.exe"));
        assert_eq!(ok("bin\\fsr\\a.dll", BuildId::LarpAmd).as_deref(), Some("bin/fsr/a.dll"));
        assert_eq!(ok("README.md", BuildId::LarpAmd).as_deref(), Some("README.md"));
        assert_eq!(ok("bin/", BuildId::LarpAmd).as_deref(), Some("bin/"));
        assert_eq!(ok("Larp/bin/larp.exe", BuildId::LarpCity).as_deref(), Some("bin/larp.exe"));
        assert_eq!(ok("Larp/", BuildId::LarpCity), None);
        assert_eq!(ok("INSTALL-UPDATE.txt", BuildId::LarpCity), None);
        assert_eq!(ok("Larp/bin/shader-replace/nvidia-od/heap-2097152/1.compute.dxil", BuildId::LarpCity).as_deref(), Some("bin/shader-replace/nvidia-od/heap-2097152/1.compute.dxil"));
        for (bad, b) in [
            ("bin/../evil.exe", BuildId::LarpAmd),
            ("../evil.txt", BuildId::LarpAmd),
            ("/bin/larp.exe", BuildId::LarpAmd),
            ("C:/bin/larp.exe", BuildId::LarpAmd),
            ("bin/a:b", BuildId::LarpAmd),
            ("evil.exe", BuildId::LarpAmd),
            ("evil.ps1", BuildId::LarpAmd),
            ("cache/x.bin", BuildId::LarpAmd),
            ("data/7952987A/settings.ini", BuildId::LarpAmd),
            ("docs/", BuildId::LarpAmd),
            (".ini", BuildId::LarpAmd),
            ("bin/a/b/c/d/e.dxil", BuildId::LarpAmd),
            ("bin/x\u{1}.dll", BuildId::LarpAmd),
            ("bin/./larp.exe", BuildId::LarpAmd),
            ("bin/larp.exe.", BuildId::LarpAmd),
            ("bin/larp.exe", BuildId::LarpCity),
            ("Other/bin/larp.exe", BuildId::LarpCity),
            ("Larp/../evil.txt", BuildId::LarpCity),
            ("Larp/Larp/bin/larp.exe", BuildId::LarpCity),
            ("larp/bin/larp.exe", BuildId::LarpCity),
        ] {
            assert!(package_path(bad, b).is_err(), "{bad}");
        }
    }

    fn try_package(name: &str, build: BuildId, entries: &[(&str, &[u8])]) -> (Result<PackageContents, String>, PathBuf) {
        let root = temp_root(name);
        let z = root.join("p.zip");
        zip_with(&z, entries);
        let dest = root.join("out");
        (extract_package(&z, build, &dest, &FULL_LIMITS), dest)
    }

    #[test]
    fn good_packages_unpack() {
        let (got, dest) = try_package("pkg-amd", BuildId::LarpAmd, &amd_entries(EXE));
        assert_eq!(got.unwrap(), PackageContents { pdb: false, shaders: true, files: 11 });
        assert_eq!(std::fs::read(dest.join("bin").join("larp.exe")).unwrap(), EXE);
        assert!(dest.join("bin").join("fsr").join("amd.dll").is_file());
        assert!(dest.join("options.ini").is_file());

        let (got, dest) = try_package("pkg-city", BuildId::LarpCity, &city_entries(false));
        assert_eq!(got.unwrap().files, 7);
        assert!(dest.join("bin").join("shader-replace").join("nvidia-od").join("heap-2097152").join("191ecaed66eea3b1.compute.dxil").is_file());
        assert!(dest.join("options.ini").is_file());
        assert!(!dest.join("Larp").exists());

        let (got, dest) = try_package("pkg-city-update", BuildId::LarpCity, &city_entries(true));
        got.unwrap();
        assert!(!dest.join("INSTALL-UPDATE.txt").exists() && !dest.join("options.ini").exists());

        let mut with_dirs = vec![("bin/", b"" as &[u8]), ("bin/shader-replace/", b"")];
        with_dirs.extend(amd_entries(EXE));
        try_package("pkg-dirs", BuildId::LarpAmd, &with_dirs).0.unwrap();
    }

    #[test]
    fn bad_packages_are_refused_before_the_folder_exists() {
        let base = amd_entries(EXE);
        let with = |extra: (&'static str, &'static [u8])| {
            let mut e = base.clone();
            e.push(extra);
            e
        };
        let cases: Vec<Vec<(&str, &[u8])>> = vec![
            with(("bin/../../evil.exe", b"x")),
            with(("../evil.txt", b"x")),
            with(("/evil.txt", b"x")),
            with(("C:\\evil.txt", b"x")),
            with(("bin/a/b/c/d/e/f.dxil", b"x")),
            with(("evil.exe", b"x")),
            with(("data/7952987A/settings.ini", b"x")),
            with(("BIN/LARP.EXE", EXE)),
            base.iter().copied().filter(|(n, _)| *n != "bin/larp.exe").collect(),
            base.iter().copied().filter(|(n, _)| *n != "bin/launch.ps1").collect(),
            base.iter().copied().map(|(n, b)| if n == "bin/larp.exe" { (n, b"not a program" as &[u8]) } else { (n, b) }).collect(),
            vec![("README.txt", b"x")],
        ];
        for (i, entries) in cases.iter().enumerate() {
            let (got, dest) = try_package("pkg-bad", BuildId::LarpAmd, entries);
            assert!(got.is_err(), "case {i}");
            assert!(!dest.exists(), "case {i}");
        }
        let (got, dest) = try_package("pkg-city-unstripped", BuildId::LarpCity, &amd_entries(EXE));
        assert!(got.is_err() && !dest.exists());
        let mut city = city_entries(false);
        city.push(("Larp/../escape.txt", b"x"));
        let (got, dest) = try_package("pkg-city-bad", BuildId::LarpCity, &city);
        assert!(got.is_err() && !dest.exists());
        let small = Limits { download: 100, unpacked: 10, entries: 100 };
        let root = temp_root("pkg-big");
        zip_with(&root.join("p.zip"), &amd_entries(EXE));
        assert!(extract_package(&root.join("p.zip"), BuildId::LarpAmd, &root.join("out"), &small).unwrap_err().contains("more than"));
        assert!(!root.join("out").exists());
    }

    /// A current package folder with a game folder, a console, a save and a cache, inside a
    /// parent folder of its own.
    fn current(name: &str) -> PathBuf {
        let parent = temp_root(name);
        let root = parent.join("Larp-amd-4.6");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("data").join("7952987A")).unwrap();
        std::fs::create_dir_all(root.join("cache").join("shaders")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "").unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), EXE).unwrap();
        std::fs::write(root.join("bin").join(update::RELEASE_FILE), "rx6800-4.6.1-r2\r\n").unwrap();
        std::fs::write(ini::path(&root, ini::GAME_DIR), "\u{feff}D:\\Games\\Title\r\n").unwrap();
        std::fs::write(root.join("data").join("7952987A").join("save.bin"), "save").unwrap();
        std::fs::write(root.join("cache").join("shaders").join("x"), "cache").unwrap();
        root
    }

    fn install_into(root: &Path, build: BuildId, package: &Path, package_tag: &str, overlay: Option<(&Path, &str)>, copy_data: bool) -> Result<PathBuf, String> {
        let launcher = root.join("this-launcher.exe");
        std::fs::write(&launcher, b"MZ launcher").unwrap();
        let target = target_for(root.parent().unwrap(), build)?;
        install_local(&Install {
            build,
            target: &target,
            package_zip: package,
            package_tag,
            overlay,
            from_root: root,
            launcher_exe: Some(&launcher),
            console: "s",
            copy_data,
            made: 1_796_774_400,
        })?;
        Ok(target)
    }

    #[test]
    fn installs_each_build_beside_the_current_one() {
        let root = current("install");
        let parent = root.parent().unwrap().to_path_buf();
        let amd = parent.join("amd.zip");
        zip_with(&amd, &amd_entries(EXE));
        let city = parent.join("city.zip");
        zip_with(&city, &city_entries(false));
        let overlay = parent.join("rx.zip");
        zip_with(&overlay, &[("bin/larp.exe", b"MZ rx6800"), ("bin/larp.pdb", b"pdb"), ("bin/shader-replace/2222222222222222.compute.dxil", b"rx shader"), ("bin/shader-replace/3333333333333333.compute.dxil", b"rx new")]);

        let t = install_into(&root, BuildId::LarpAmd, &amd, "amd-4.6.1", None, false).unwrap();
        assert_eq!(t, parent.join("larp-amd"));
        assert_eq!(detect(&t), Some(BuildId::LarpAmd));
        assert_eq!(read_marker(&t).unwrap().tag.as_deref(), Some("amd-4.6.1"));
        assert_eq!(std::fs::read(ini::path(&t, ini::GAME_DIR)).unwrap(), "\u{feff}D:\\Games\\Title\r\n".as_bytes());
        assert_eq!(ini::read_launcher(&t), Some(("s".into(), false)));
        assert_eq!(std::fs::read(t.join("bin").join(update::LAUNCHER_EXE)).unwrap(), b"MZ launcher");
        assert!(t.join(update::LAUNCHER_CMD).is_file());
        assert!(!t.join("cache").exists() && !t.join("data").exists());
        assert!(!parent.join("larp-amd.partial").exists());

        let t = install_into(&root, BuildId::LarpCity, &city, "v1.3.0", None, true).unwrap();
        assert_eq!(t, parent.join("LarpCity-NVIDIA"));
        assert_eq!(detect(&t), Some(BuildId::LarpCity));
        assert_eq!(std::fs::read_to_string(t.join("data").join("7952987A").join("save.bin")).unwrap(), "save");
        assert!(!t.join("cache").exists());
        assert!(t.join("options.ini").is_file() && t.join("bin").join("launch.ps1").is_file());

        let t = install_into(&root, BuildId::Rx6800, &amd, "amd-4.6.1", Some((&overlay, "rx6800-4.6.1-r2")), false).unwrap();
        assert_eq!(t, parent.join("larp-rx6800"));
        let bin = t.join("bin");
        assert_eq!(std::fs::read(bin.join("larp.exe")).unwrap(), b"MZ rx6800");
        assert_eq!(std::fs::read(bin.join("larp.pdb")).unwrap(), b"pdb");
        let shaders = bin.join("shader-replace");
        assert_eq!(std::fs::read(shaders.join("1111111111111111.compute.dxil")).unwrap(), b"amd shader");
        assert_eq!(std::fs::read(shaders.join("2222222222222222.compute.dxil")).unwrap(), b"rx shader");
        assert_eq!(std::fs::read(shaders.join("3333333333333333.compute.dxil")).unwrap(), b"rx new");
        assert_eq!(update::installed(&t).as_deref(), Some("rx6800-4.6.1-r2"));
        assert_eq!(read_marker(&t), Some(Marker { id: BuildId::Rx6800, tag: Some("rx6800-4.6.1-r2".into()) }));
        assert!(update::rollback_info(&t, BuildId::Rx6800).is_none(), "a fresh install has nothing to roll back");
        assert!(!t.join("updates").exists());
        assert!(std::fs::read_to_string(t.join("BUILD.txt")).unwrap().contains("rx6800-4.6.1-r2 laid over amd-4.6.1"));

        let found = installed(&root);
        assert_eq!(found, vec![(BuildId::Rx6800, root.clone()), (BuildId::LarpAmd, parent.join("larp-amd")), (BuildId::LarpCity, parent.join("LarpCity-NVIDIA"))]);
        assert!(target_for(&parent, BuildId::LarpAmd).unwrap_err().contains("already installed"));
    }

    #[test]
    fn a_taken_folder_name_gets_a_number_and_a_failure_leaves_nothing() {
        let root = current("install-taken");
        let parent = root.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(parent.join("larp-amd").join("my files")).unwrap();
        std::fs::create_dir_all(parent.join("larp-amd-2.partial")).unwrap();
        assert_eq!(target_for(&parent, BuildId::LarpAmd).unwrap(), parent.join("larp-amd-3"));

        let amd = parent.join("amd.zip");
        zip_with(&amd, &amd_entries(EXE));
        let bad_overlay = parent.join("rx-bad.zip");
        zip_with(&bad_overlay, &[("bin/larp.exe", b"MZ"), ("bin/evil.cmd", b"x")]);
        let err = install_into(&root, BuildId::Rx6800, &amd, "amd-4.6.1", Some((&bad_overlay, "rx6800-4.6.1-r2")), false).unwrap_err();
        assert!(err.contains("evil.cmd"), "{err}");
        assert!(!parent.join("larp-rx6800").exists() && !parent.join("larp-rx6800.partial").exists());

        let bad = parent.join("bad.zip");
        zip_with(&bad, &[("bin/larp.exe", EXE)]);
        assert!(install_into(&root, BuildId::LarpAmd, &bad, "amd-4.6.1", None, false).is_err());
        assert!(!parent.join("larp-amd-3").exists() && !parent.join("larp-amd-3.partial").exists());
        assert!(parent.join("larp-amd").join("my files").is_dir());
    }

    #[test]
    fn switching_copies_the_launcher_only_when_needed() {
        let root = temp_root("switch");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let running = root.join("running.exe");
        std::fs::write(&running, b"new").unwrap();
        let exe = root.join("bin").join(update::LAUNCHER_EXE);
        assert_eq!(prepare_switch(&root, &running, (0, 4, 0), |_| None).unwrap(), exe);
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert!(root.join(update::LAUNCHER_CMD).is_file());
        std::fs::write(&exe, b"theirs").unwrap();
        prepare_switch(&root, &running, (0, 4, 0), |_| Some((0, 4, 0))).unwrap();
        prepare_switch(&root, &running, (0, 4, 0), |_| Some((0, 5, 0))).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"theirs");
        prepare_switch(&root, &running, (0, 4, 0), |_| Some((0, 3, 0))).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    }

    fn scratch_zip(name: &str) -> PathBuf {
        PathBuf::from(r"C:\Users\bellf\AppData\Local\Temp\claude\s\318829298787\scratchpad").join(name)
    }

    fn real_install(name: &str, build: BuildId, package: &str, tag: &str, overlay: Option<(&str, &str)>) {
        let root = current(name);
        let parent = root.parent().unwrap().to_path_buf();
        let overlay_path = overlay.map(|(z, _)| scratch_zip(z));
        let t = install_into(&root, build, &scratch_zip(package), tag, overlay_path.as_deref().zip(overlay.map(|(_, t)| t)), false);
        let result = t.map(|t| {
            for f in ["bin/larp.exe", "bin/launch.ps1", "options.ini"] {
                assert!(ini::path(&t, f).is_file(), "{f}");
            }
            assert_eq!(detect(&t), Some(build));
            let count = walk_count(&t);
            println!("{} installed into {} ({count} files)", build.label(), t.display());
        });
        let _ = std::fs::remove_dir_all(&parent);
        result.unwrap();
    }

    fn walk_count(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().flatten().map(|e| if e.path().is_dir() { walk_count(&e.path()) } else { 1 }).sum()
    }

    #[test]
    #[ignore = "reads the real release zips from the scratch folder"]
    fn real_larp_amd_zip_installs() {
        real_install("real-amd", BuildId::LarpAmd, r"dl-larpamd\larp-amd-4.6.1.zip", "amd-4.6.1", None);
    }

    #[test]
    #[ignore = "reads the real release zips from the scratch folder"]
    fn real_larpcity_zip_installs() {
        real_install("real-city", BuildId::LarpCity, r"dl-larpcity\larp-v1.3.0-windows-FULL.zip", "v1.3.0", None);
    }

    #[test]
    #[ignore = "reads the real release zips from the scratch folder"]
    fn real_rx6800_overlay_installs_over_larp_amd() {
        real_install("real-rx", BuildId::Rx6800, r"dl-larpamd\larp-amd-4.6.1.zip", "amd-4.6.1", Some((r"rel2\larp-rx6800-4.6.1-r2.zip", "rx6800-4.6.1-r2")));
    }

    #[test]
    #[ignore = "reads the real release zips from the scratch folder"]
    fn real_larpcity_update_zip_validates() {
        let root = temp_root("real-city-update");
        let got = extract_package(&scratch_zip(r"dl-larpcity\larp-v1.3.0-windows-UPDATE.zip"), BuildId::LarpCity, &root.join("out"), &FULL_LIMITS);
        let _ = std::fs::remove_dir_all(&root);
        println!("{:?}", got.unwrap());
    }
}
