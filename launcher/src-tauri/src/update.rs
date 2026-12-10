//! Updates from GitHub releases: in an rx6800 folder the runtime (`bin\larp.exe`, `bin\larp.pdb`
//! and `bin\shader-replace\`) from the fork's `rx6800-*` releases; in a larp-amd or LarpCity folder
//! the whole package from that project's releases; and the launcher itself from the fork's
//! `launcher-*` releases. Nothing is installed without the player asking for it.

use crate::builds::{self, BuildId, PackageContents};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// A GitHub repository the launcher takes releases from. `api` is the one request made for it.
pub struct Repo {
    pub api: &'static str,
    page: &'static str,
    download: &'static str,
}

pub const FORK: Repo = Repo {
    api: "https://api.github.com/repos/shelbykb2/larp-rx6800/releases?per_page=30",
    page: "https://github.com/shelbykb2/larp-rx6800/releases/tag/",
    download: "https://github.com/shelbykb2/larp-rx6800/releases/download/",
};

pub const LARP_AMD: Repo = Repo {
    api: "https://api.github.com/repos/iceboerg00/larp-amd/releases?per_page=30",
    page: "https://github.com/iceboerg00/larp-amd/releases/tag/",
    download: "https://github.com/iceboerg00/larp-amd/releases/download/",
};

/// One release of larp-amd by tag, for an rx6800 base older than the newest 30 releases.
pub const LARP_AMD_TAG_API: &str = "https://api.github.com/repos/iceboerg00/larp-amd/releases/tags/";

/// larpcity/larp's release list answers `[]`; only `releases/latest` names its releases.
pub const LARPCITY: Repo = Repo {
    api: "https://api.github.com/repos/larpcity/larp/releases/latest",
    page: "https://github.com/larpcity/larp/releases/tag/",
    download: "https://github.com/larpcity/larp/releases/download/",
};

const USER_AGENT: &str = "larp-rx6800-launcher";
const MAX_REDIRECTS: usize = 5;
const MAX_API_BODY: u64 = 8 * 1024 * 1024;
pub const MB: u64 = 1024 * 1024;

pub const RELEASE_FILE: &str = "rx6800-release.txt";
pub const LAUNCHER_EXE: &str = "larp-launcher.exe";
pub const LAUNCHER_CMD: &str = "launcher-rx6800.cmd";
const LAUNCHER_CMD_TEXT: &str = "@echo off\r\nstart \"\" \"%~dp0bin\\larp-launcher.exe\"\r\n";

pub const NO_DIGEST: &str = "GitHub gives no SHA-256 for this release's zip, so the launcher will not install it. Download it by hand from the releases page if you trust it.";
pub const RATE_LIMITED: &str = "GitHub's limit of requests for this address is used up for now. Try again in an hour.";
pub const SELF_UPDATE_UNAVAILABLE: &str = "The launcher cannot update itself in this run: it is not the bin\\larp-launcher.exe of this package folder.";

/// Caps on what an update may download and unpack.
pub struct Limits {
    pub download: u64,
    pub unpacked: u64,
    pub entries: usize,
}

pub const LIMITS: Limits = Limits { download: 300 * MB, unpacked: 500 * MB, entries: 10_000 };

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Runtime,
    Launcher,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Kind::Runtime => "rx6800-",
            Kind::Launcher => "launcher-",
        }
    }

    fn asset(self, version: &str) -> String {
        match self {
            Kind::Runtime => format!("larp-rx6800-{version}.zip"),
            Kind::Launcher => format!("larp-rx6800-launcher-{version}.zip"),
        }
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

/// A release the launcher could install (`Release` in api.ts).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub tag: String,
    /// The tag without its `rx6800-` or `launcher-` prefix.
    pub version: String,
    /// Built from the tag, never taken from the API.
    pub page_url: String,
    pub asset: String,
    pub size: u64,
    pub has_digest: bool,
    #[serde(skip)]
    pub url: String,
    #[serde(skip)]
    pub sha256: Option<String>,
    #[serde(skip)]
    published: String,
}

/// What one look at the releases found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    pub runtime: Option<Release>,
    /// Only a launcher newer than the running one.
    pub launcher: Option<Release>,
}

/// Tags end up in file names (`staging-<tag>`, `larp.exe.before-<tag>.bak`), so only plain ones
/// are taken. Windows drops a trailing dot from a name, hence the last character's rule.
pub fn valid_tag(tag: &str, prefix: &str) -> bool {
    let Some(rest) = tag.strip_prefix(prefix) else { return false };
    tag.len() <= 80
        && rest.starts_with(|c: char| c.is_ascii_alphanumeric())
        && rest.ends_with(|c: char| c.is_ascii_alphanumeric())
        && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !rest.contains("..")
}

/// `major.minor.patch`, nothing more.
pub fn semver(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.split('.');
    let mut next = || parts.next().filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).and_then(|p| p.parse().ok());
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// The lowercase hex of a `sha256:<hex>` digest; `None` for anything else.
pub fn parse_digest(digest: &str) -> Option<String> {
    let hex = digest.trim().strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

/// The release's asset named exactly `name`, when its download address is the one the repository's
/// releases use.
fn asset_release(r: &ApiRelease, repo: &Repo, version: &str, name: &str) -> Option<Release> {
    let asset = r.assets.iter().find(|a| a.name == name)?;
    if asset.browser_download_url != format!("{}{}/{name}", repo.download, r.tag_name) {
        return None;
    }
    let sha256 = asset.digest.as_deref().and_then(parse_digest);
    Some(Release {
        tag: r.tag_name.clone(),
        version: version.to_string(),
        page_url: format!("{}{}", repo.page, r.tag_name),
        asset: name.to_string(),
        size: asset.size,
        has_digest: sha256.is_some(),
        url: asset.browser_download_url.clone(),
        sha256,
        published: r.published_at.clone()?,
    })
}

fn candidate(r: &ApiRelease, kind: Kind) -> Option<Release> {
    if r.draft || r.prerelease || !valid_tag(&r.tag_name, kind.prefix()) {
        return None;
    }
    let version = &r.tag_name[kind.prefix().len()..];
    if kind == Kind::Launcher && semver(version).is_none() {
        return None;
    }
    asset_release(r, &FORK, version, &kind.asset(version))
}

/// A release list, or the single release `releases/latest` and `releases/tags/<tag>` answer with.
fn releases_of(json: &str) -> Result<Vec<ApiRelease>, String> {
    let read = |e: serde_json::Error| format!("GitHub's answer could not be read: {e}");
    match serde_json::from_str::<serde_json::Value>(json).map_err(read)? {
        serde_json::Value::Array(list) => list.into_iter().map(serde_json::from_value).collect::<Result<_, _>>().map_err(read),
        one @ serde_json::Value::Object(_) => Ok(vec![serde_json::from_value(one).map_err(read)?]),
        _ => Err("GitHub's answer is not a release list.".into()),
    }
}

fn larp_amd_release(r: &ApiRelease) -> Option<Release> {
    let prefix = BuildId::LarpAmd.tag_prefix();
    if r.draft || r.prerelease || !valid_tag(&r.tag_name, prefix) {
        return None;
    }
    let version = &r.tag_name[prefix.len()..];
    asset_release(r, &LARP_AMD, version, &format!("larp-amd-{version}.zip"))
}

/// The newest larp-amd release (`amd-*`, zip `larp-amd-<version>.zip`).
pub fn latest_larp_amd(json: &str) -> Result<Option<Release>, String> {
    Ok(releases_of(json)?.iter().filter_map(larp_amd_release).max_by(|a, b| (&a.published, &a.tag).cmp(&(&b.published, &b.tag))))
}

/// The larp-amd release with this tag, if it is a stable one with its zip.
pub fn larp_amd_tagged(json: &str, tag: &str) -> Result<Option<Release>, String> {
    Ok(releases_of(json)?.iter().filter(|r| r.tag_name == tag).find_map(larp_amd_release))
}

/// A LarpCity release: the FULL zip for a new folder, the UPDATE zip for one that has it.
#[derive(Clone, Debug, PartialEq)]
pub struct CityRelease {
    pub full: Release,
    pub update: Option<Release>,
}

/// The newest stable LarpCity Windows release: tags `v<major>.<minor>.<patch>` only (so no `-amd`,
/// `-linux`, `-arc` or `-rc` tag), with a `larp-<tag>-windows-FULL.zip`. The release also carries
/// other systems' zips, so names are matched exactly.
pub fn latest_larpcity(json: &str) -> Result<Option<CityRelease>, String> {
    let best = releases_of(json)?
        .iter()
        .filter(|r| !r.draft && !r.prerelease && valid_tag(&r.tag_name, "v"))
        .filter_map(|r| {
            let version = semver(&r.tag_name[1..])?;
            let full = asset_release(r, &LARPCITY, &r.tag_name[1..], &format!("larp-{}-windows-FULL.zip", r.tag_name))?;
            let update = asset_release(r, &LARPCITY, &r.tag_name[1..], &format!("larp-{}-windows-UPDATE.zip", r.tag_name));
            Some((version, CityRelease { full, update }))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b));
    Ok(best.map(|(_, r)| r))
}

/// Picks the newest runtime release, and the newest launcher release above `running` (the
/// running launcher's version), from the API's JSON.
pub fn check(json: &str, running: &str) -> Result<Check, String> {
    let releases: Vec<ApiRelease> = serde_json::from_str(json).map_err(|e| format!("GitHub's answer could not be read: {e}"))?;
    let runtime = releases.iter().filter_map(|r| candidate(r, Kind::Runtime)).max_by(|a, b| (&a.published, &a.tag).cmp(&(&b.published, &b.tag)));
    let launcher = semver(running).and_then(|running| {
        releases
            .iter()
            .filter_map(|r| candidate(r, Kind::Launcher))
            .filter_map(|r| semver(&r.version).filter(|v| *v > running).map(|v| (v, r)))
            .max_by(|(va, a), (vb, b)| (va, &a.published).cmp(&(vb, &b.published)))
            .map(|(_, r)| r)
    });
    Ok(Check { runtime, launcher })
}

/// HTTPS to github.com or a `*.githubusercontent.com` host on the default port, with no user
/// part: the only places a release download may go.
pub fn allowed_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else { return false };
    let Some(authority) = uri.authority() else { return false };
    if uri.scheme_str() != Some("https") || authority.as_str().contains('@') || authority.port().is_some() {
        return false;
    }
    let host = authority.host().to_ascii_lowercase();
    host == "github.com" || host.strip_suffix(".githubusercontent.com").is_some_and(|sub| !sub.is_empty() && !sub.ends_with('.'))
}

// ring is deprecated in rustls 0.23.48 only for lacking post-quantum key exchange. It is used
// to keep aws-lc-rs (a C build) out of the static release build; downloads are checked by SHA-256.
#[allow(deprecated)]
fn agent(body_timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(body_timeout))
        .tls_config(tls)
        .build()
        .new_agent()
}

/// The JSON of one api.github.com request. Sends nothing but the request and a generic user agent.
pub fn fetch_json(url: &str) -> Result<String, String> {
    let mut response = agent(Duration::from_secs(30))
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err(RATE_LIMITED.into()),
        404 => return Err("GitHub has no such release.".into()),
        s => return Err(format!("GitHub answered with status {s}.")),
    }
    response.body_mut().with_config().limit(MAX_API_BODY).read_to_string().map_err(|e| format!("Could not read GitHub's answer: {e}"))
}

fn host_of(url: &str) -> String {
    url.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_string)).unwrap_or_else(|| "an unreadable address".into())
}

/// Downloads the release's zip to `to`, following redirects only to [`allowed_url`] hosts and
/// stopping at the release's size or the cap, whichever is smaller.
pub fn download(release: &Release, to: &Path, limits: &Limits, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    if release.size > limits.download {
        return Err(format!("The release's zip is {} MB, more than the {} MB the launcher accepts.", release.size / MB, limits.download / MB));
    }
    let agent = agent(Duration::from_secs(30 * 60));
    let mut url = release.url.clone();
    let mut hops = 0;
    let mut response = loop {
        if !allowed_url(&url) {
            return Err(format!("The download was sent to {}, which the launcher does not download from.", host_of(&url)));
        }
        let response = agent.get(&url).call().map_err(|e| format!("The download failed: {e}"))?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            hops += 1;
            if hops > MAX_REDIRECTS {
                return Err("The download was redirected too many times.".into());
            }
            url = response.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("The download was redirected to nowhere.")?.to_string();
            continue;
        }
        if status != 200 {
            return Err(format!("GitHub answered with status {status} for the download."));
        }
        break response;
    };
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut reader = response.body_mut().as_reader().take(release.size + 1);
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("The download failed: {e}"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > release.size {
            return Err("The download is larger than the release says.".into());
        }
        file.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", to.display()))?;
        progress(done, release.size);
    }
    file.flush().map_err(|e| format!("{}: {e}", to.display()))
}

/// The file has the release's size and SHA-256 (lowercase hex).
pub fn verify(file: &Path, size: u64, sha256: &str) -> Result<(), String> {
    let len = std::fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?.len();
    if len != size {
        return Err(format!("The download has {len} bytes, not the {size} the release says. Nothing was changed."));
    }
    let mut hasher = Sha256::new();
    let mut f = File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    std::io::copy(&mut f, &mut hasher).map_err(|e| format!("{}: {e}", file.display()))?;
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        return Err("The download's SHA-256 is not the one GitHub gives for the release. Nothing was changed.".into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Dir,
    Exe,
    Pdb,
    Shader,
    Ignored,
}

/// `^[0-9a-f]{16}\.[a-z]+\.dxil$`
fn is_dxil_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".dxil") else { return false };
    let Some((hash, stage)) = stem.split_once('.') else { return false };
    hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && !stage.is_empty() && stage.bytes().all(|b| b.is_ascii_lowercase())
}

fn role(kind: Kind, name: &str) -> Option<Role> {
    if name.is_empty() || name.contains(['\\', ':']) || name.starts_with('/') || name.chars().any(char::is_control) {
        return None;
    }
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    if trimmed.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return None;
    }
    match (kind, name) {
        (_, "bin/") => Some(Role::Dir),
        (Kind::Runtime, "bin/shader-replace/") => Some(Role::Dir),
        (Kind::Runtime, "bin/larp.exe") | (Kind::Launcher, "bin/larp-launcher.exe") => Some(Role::Exe),
        (Kind::Runtime, "bin/larp.pdb") => Some(Role::Pdb),
        (Kind::Launcher, "launcher-rx6800.cmd") => Some(Role::Ignored),
        (Kind::Runtime, _) => name.strip_prefix("bin/shader-replace/").filter(|f| is_dxil_name(f)).map(|_| Role::Shader),
        _ => None,
    }
}

/// What an extracted runtime zip carries besides `bin/larp.exe`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contents {
    pub pdb: bool,
    /// A `bin/shader-replace/` folder, possibly empty.
    pub shaders: bool,
    pub shader_files: usize,
}

/// Checks every entry of the zip, then unpacks it into a fresh `staging` folder. Any entry the
/// update may not hold fails the whole update before anything is written.
pub fn extract(zip_path: &Path, kind: Kind, staging: &Path, limits: &Limits) -> Result<Contents, String> {
    let file = File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("The download is not a zip: {e}"))?;
    if zip.len() > limits.entries {
        return Err(format!("The zip has {} entries, more than an update may have.", zip.len()));
    }
    let mut seen = HashSet::new();
    let mut declared = 0u64;
    let mut contents = Contents::default();
    let mut exe = false;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| format!("The zip cannot be read: {e}"))?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| "The zip has an entry whose name is not UTF-8.".to_string())?;
        // Windows PowerShell 5.1's Compress-Archive writes entry names with backslashes; rx6800-4.6.1-r1 was made with it.
        let name = name.replace('\\', "/");
        let Some(role) = role(kind, &name) else {
            return Err(format!("The zip holds {name:?}, which an update may not contain. Nothing was changed."));
        };
        if !seen.insert(name.clone()) {
            return Err(format!("The zip holds {name:?} twice. Nothing was changed."));
        }
        if entry.is_symlink() || entry.encrypted() || (role == Role::Dir) != entry.is_dir() {
            return Err(format!("The zip's {name:?} is not a plain file or folder. Nothing was changed."));
        }
        declared = declared.saturating_add(entry.size());
        if declared > limits.unpacked {
            return Err(format!("The zip unpacks to more than {} MB. Nothing was changed.", limits.unpacked / MB));
        }
        match role {
            Role::Exe => exe = true,
            Role::Pdb => contents.pdb = true,
            Role::Shader => contents.shader_files += 1,
            _ => {}
        }
        if name.starts_with("bin/shader-replace/") {
            contents.shaders = true;
        }
        if matches!(role, Role::Exe | Role::Pdb | Role::Shader) {
            files.push((i, name));
        }
    }
    if !exe {
        let exe = if kind == Kind::Runtime { "bin/larp.exe" } else { "bin/larp-launcher.exe" };
        return Err(format!("The zip has no {exe}. Nothing was changed."));
    }
    match std::fs::remove_dir_all(staging) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", staging.display())),
        _ => {}
    }
    let bin = staging.join("bin");
    let mkdir = |d: &Path| std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()));
    mkdir(&bin)?;
    if contents.shaders {
        mkdir(&bin.join("shader-replace"))?;
    }
    let mut left = limits.unpacked;
    for (i, name) in files {
        let mut entry = zip.by_index(i).map_err(|e| format!("{name}: {e}"))?;
        let to = name.split('/').fold(staging.to_path_buf(), |p, part| p.join(part));
        let mut out = File::create_new(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        let n = std::io::copy(&mut entry.by_ref().take(left + 1), &mut out).map_err(|e| format!("{name}: {e}"))?;
        if n > left {
            return Err(format!("The zip unpacks to more than {} MB. Nothing was changed.", limits.unpacked / MB));
        }
        left -= n;
    }
    let exe = bin.join(if kind == Kind::Runtime { "larp.exe" } else { LAUNCHER_EXE });
    let mut head = [0u8; 2];
    if File::open(&exe).and_then(|mut f| f.read_exact(&mut head)).is_err() || head != *b"MZ" {
        return Err("The zip's exe is not a Windows program. Nothing was changed.".into());
    }
    Ok(contents)
}

/// The tag in `bin\rx6800-release.txt`, written after an update; `None` when unknown.
pub fn installed(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("bin").join(RELEASE_FILE)).ok()?;
    let tag = text.trim_start_matches('\u{feff}').lines().next()?.trim().to_string();
    valid_tag(&tag, Kind::Runtime.prefix()).then_some(tag)
}

/// The installed release of the folder's build: rx6800's from `bin\rx6800-release.txt`, the
/// others' from the launcher's marker; `None` when unknown.
pub fn installed_tag(root: &Path, build: BuildId) -> Option<String> {
    match build {
        BuildId::Rx6800 => installed(root),
        _ => builds::read_marker(root).filter(|m| m.id == build).and_then(|m| m.tag),
    }
}

fn exe_backup(bin: &Path, tag: &str) -> PathBuf {
    bin.join(format!("larp.exe.before-{tag}.bak"))
}

fn pdb_backup(bin: &Path, tag: &str) -> PathBuf {
    bin.join(format!("larp.pdb.before-{tag}.bak"))
}

fn script_backup(bin: &Path, tag: &str) -> PathBuf {
    bin.join(format!("launch.ps1.before-{tag}.bak"))
}

fn shaders_aside(bin: &Path, tag: &str) -> PathBuf {
    bin.join(format!("shader-replace.before-{tag}"))
}

fn record_stem(build: BuildId) -> &'static str {
    if build == BuildId::Rx6800 { "rx6800-release" } else { "launcher-build" }
}

fn record_file(bin: &Path, build: BuildId, tag: &str) -> PathBuf {
    bin.join(format!("{}.before-{tag}.txt", record_stem(build)))
}

/// What an update replaced, kept beside its backups: the backups' names carry the new tag only.
#[derive(Debug, Default, PartialEq)]
struct Record {
    previous: Option<String>,
    added_pdb: bool,
    added_shaders: bool,
    made: u64,
}

impl Record {
    fn text(&self) -> String {
        let added: Vec<&str> = [(self.added_pdb, "larp.pdb"), (self.added_shaders, "shader-replace")].iter().filter(|(a, _)| *a).map(|(_, n)| *n).collect();
        format!("previous = {}\r\nadded = {}\r\nmade = {}\r\n", self.previous.as_deref().unwrap_or("unknown"), added.join(", "), self.made)
    }

    fn read(file: &Path, build: BuildId) -> Record {
        let mut r = Record::default();
        for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "previous" => r.previous = valid_tag(v, build.tag_prefix()).then(|| v.to_string()),
                "added" => {
                    r.added_pdb = v.split(',').any(|a| a.trim() == "larp.pdb");
                    r.added_shaders = v.split(',').any(|a| a.trim() == "shader-replace");
                }
                "made" => r.made = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        r
    }
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

/// Puts `from`'s bytes at `to` without a moment where `to` is missing.
fn copy_over(from: &Path, to: &Path) -> Result<(), String> {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".restoring");
    let tmp = to.with_file_name(name);
    std::fs::copy(from, &tmp).map_err(io(&tmp))?;
    std::fs::rename(&tmp, to).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", to.display())
    })
}

pub fn append_line(file: &Path, line: &str) -> Result<(), String> {
    let mut bytes = std::fs::read(file).unwrap_or_default();
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(line.as_bytes());
    bytes.extend_from_slice(b"\r\n");
    std::fs::write(file, bytes).map_err(io(file))
}

fn put_bytes(file: &Path, bytes: Option<&[u8]>) -> Result<(), String> {
    match bytes {
        Some(b) => std::fs::write(file, b).map_err(io(file)),
        None => match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", file.display())),
            _ => Ok(()),
        },
    }
}

enum Undo {
    RemoveFile(PathBuf),
    RemoveDir(PathBuf),
    Rename { from: PathBuf, to: PathBuf },
    CopyOver { from: PathBuf, to: PathBuf },
    Bytes { file: PathBuf, bytes: Option<Vec<u8>> },
}

impl Undo {
    fn apply(&self) -> Result<(), String> {
        match self {
            Undo::RemoveFile(p) => put_bytes(p, None),
            Undo::RemoveDir(p) => std::fs::remove_dir_all(p).map_err(io(p)),
            Undo::Rename { from, to } => std::fs::rename(from, to).map_err(io(from)),
            Undo::CopyOver { from, to } => copy_over(from, to),
            Undo::Bytes { file, bytes } => put_bytes(file, bytes.as_deref()),
        }
    }
}

/// The steps of [`swap_runtime`], named for the failure hook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Backup,
    Shaders,
    Pdb,
    Exe,
    ReleaseFile,
    BuildTxt,
}

/// A release carries only the replacement shaders it changes and is laid over the package's own set,
/// so the files it does not name stay.
fn keep_other_shaders(current: &Path, staged: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(current).map_err(io(current))? {
        let entry = entry.map_err(io(current))?;
        let to = staged.join(entry.file_name());
        if entry.path().is_file() && !to.exists() {
            std::fs::copy(entry.path(), &to).map_err(io(&to))?;
        }
    }
    Ok(())
}

fn swap_steps(root: &Path, staging: &Path, tag: &str, contents: &Contents, made: u64, hook: &mut dyn FnMut(Step) -> Result<(), String>, undo: &mut Vec<Undo>) -> Result<(), String> {
    let bin = root.join("bin");
    let staged = staging.join("bin");
    let exe = bin.join("larp.exe");
    let pdb = bin.join("larp.pdb");
    let shaders = bin.join("shader-replace");

    hook(Step::Backup)?;
    let had_pdb = pdb.is_file();
    let had_shaders = shaders.is_dir();
    let exe_bak = exe_backup(&bin, tag);
    std::fs::copy(&exe, &exe_bak).map_err(io(&exe_bak))?;
    undo.push(Undo::RemoveFile(exe_bak.clone()));
    let pdb_bak = pdb_backup(&bin, tag);
    if had_pdb {
        std::fs::copy(&pdb, &pdb_bak).map_err(io(&pdb_bak))?;
        undo.push(Undo::RemoveFile(pdb_bak.clone()));
    } else {
        put_bytes(&pdb_bak, None)?;
    }
    let record = Record { previous: installed(root), added_pdb: contents.pdb && !had_pdb, added_shaders: contents.shaders && !had_shaders, made };
    let record_path = record_file(&bin, BuildId::Rx6800, tag);
    std::fs::write(&record_path, record.text()).map_err(io(&record_path))?;
    undo.push(Undo::RemoveFile(record_path));

    if contents.shaders {
        hook(Step::Shaders)?;
        let aside = shaders_aside(&bin, tag);
        if aside.exists() {
            std::fs::remove_dir_all(&aside).map_err(io(&aside))?;
        }
        if had_shaders {
            keep_other_shaders(&shaders, &staged.join("shader-replace"))?;
            std::fs::rename(&shaders, &aside).map_err(io(&shaders))?;
            undo.push(Undo::Rename { from: aside, to: shaders.clone() });
        }
        std::fs::rename(staged.join("shader-replace"), &shaders).map_err(io(&shaders))?;
        undo.push(Undo::RemoveDir(shaders));
    }

    if contents.pdb {
        hook(Step::Pdb)?;
        std::fs::rename(staged.join("larp.pdb"), &pdb).map_err(io(&pdb))?;
        undo.push(if had_pdb { Undo::CopyOver { from: pdb_bak, to: pdb } } else { Undo::RemoveFile(pdb) });
    }

    hook(Step::Exe)?;
    std::fs::rename(staged.join("larp.exe"), &exe).map_err(io(&exe))?;
    undo.push(Undo::CopyOver { from: exe_bak, to: exe });

    hook(Step::ReleaseFile)?;
    let release = bin.join(RELEASE_FILE);
    let before = std::fs::read(&release).ok();
    undo.push(Undo::Bytes { file: release.clone(), bytes: before });
    std::fs::write(&release, format!("{tag}\r\n")).map_err(io(&release))?;

    hook(Step::BuildTxt)?;
    let build = root.join("BUILD.txt");
    let before = std::fs::read(&build).ok();
    undo.push(Undo::Bytes { file: build.clone(), bytes: before });
    append_line(&build, &format!("updated to {tag} by the launcher, {}", utc_date(made)))
}

/// Swaps the staged runtime files in, keeping the current ones as the `before-<tag>` backup
/// generation. On a failure every step done is undone; `bin\larp.exe` is replaced by a rename
/// over it, so it is never missing.
pub fn swap_runtime(root: &Path, staging: &Path, tag: &str, contents: &Contents, made: u64, hook: &mut dyn FnMut(Step) -> Result<(), String>) -> Result<(), String> {
    if !root.join("bin").join("larp.exe").is_file() {
        return Err("bin\\larp.exe is missing: the launcher has to sit in the larp package folder.".into());
    }
    if installed(root).as_deref() == Some(tag) {
        return Err(format!("{tag} is already installed."));
    }
    let mut undo = Vec::new();
    let Err(e) = swap_steps(root, staging, tag, contents, made, hook, &mut undo) else { return Ok(()) };
    let failed: Vec<String> = undo.iter().rev().filter_map(|u| u.apply().err()).collect();
    if failed.is_empty() {
        Err(format!("The update failed and the previous files are back: {e}"))
    } else {
        Err(format!("The update failed ({e}), and putting the previous files back failed too: {}", failed.join("; ")))
    }
}

/// The backups updates made, by tag. Other names (hand-made backups) never match.
fn generations(bin: &Path, build: BuildId) -> BTreeMap<String, Vec<PathBuf>> {
    let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(bin) else { return found };
    let record_head = format!("{}.before-", record_stem(build));
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let tag = [("larp.exe.before-", ".bak"), ("larp.pdb.before-", ".bak"), ("launch.ps1.before-", ".bak"), (record_head.as_str(), ".txt"), ("shader-replace.before-", "")]
            .iter()
            .find_map(|(head, tail)| name.strip_prefix(head).and_then(|r| r.strip_suffix(tail)))
            .filter(|t| valid_tag(t, build.tag_prefix()));
        if let Some(tag) = tag {
            found.entry(tag.to_string()).or_default().push(entry.path());
        }
    }
    found
}

fn remove_any(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// Keeps the generation just made (`keep`) and the most recent one before it; removes the rest.
pub fn prune(bin: &Path, build: BuildId, keep: &str) {
    let all = generations(bin, build);
    let previous = all.keys().filter(|t| *t != keep).max_by_key(|t| (Record::read(&record_file(bin, build, t), build).made, (*t).clone())).cloned();
    for (tag, paths) in all {
        if tag != keep && Some(&tag) != previous.as_ref() {
            paths.iter().for_each(|p| remove_any(p));
        }
    }
}

/// What Roll back would do (`Rollback` in api.ts).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rollback {
    pub from: String,
    /// `None`: the version before was unknown.
    pub to: Option<String>,
}

pub fn rollback_info(root: &Path, build: BuildId) -> Option<Rollback> {
    let from = installed_tag(root, build)?;
    let bin = root.join("bin");
    exe_backup(&bin, &from).is_file().then(|| Rollback { to: Record::read(&record_file(&bin, build, &from), build).previous, from })
}

/// Writes `tag` (or nothing known) as the installed release: rx6800-release.txt for rx6800, and
/// the marker's tag for every build that has a marker.
pub fn set_installed(root: &Path, build: BuildId, tag: Option<&str>) -> Result<(), String> {
    if build == BuildId::Rx6800 {
        let release = root.join("bin").join(RELEASE_FILE);
        match tag {
            Some(t) => std::fs::write(&release, format!("{t}\r\n")).map_err(io(&release))?,
            None => put_bytes(&release, None)?,
        }
    }
    if builds::read_marker(root).is_some_and(|m| m.id == build) {
        builds::set_marker_tag(root, tag)?;
    }
    Ok(())
}

/// Restores the backup generation of the installed tag and says again what is installed.
pub fn roll_back(root: &Path, build: BuildId, now: u64) -> Result<Rollback, String> {
    let info = rollback_info(root, build).ok_or("There is no update of the launcher's to roll back.")?;
    let bin = root.join("bin");
    let tag = &info.from;
    let record = Record::read(&record_file(&bin, build, tag), build);
    let shaders = bin.join("shader-replace");
    let aside = shaders_aside(&bin, tag);
    let leaving = bin.join(format!("shader-replace.rolled-back-{tag}"));
    if aside.is_dir() || record.added_shaders {
        if leaving.exists() {
            std::fs::remove_dir_all(&leaving).map_err(io(&leaving))?;
        }
        if shaders.exists() {
            std::fs::rename(&shaders, &leaving).map_err(io(&shaders))?;
        }
        if aside.is_dir() {
            if let Err(e) = std::fs::rename(&aside, &shaders) {
                let _ = std::fs::rename(&leaving, &shaders);
                return Err(format!("{}: {e}", aside.display()));
            }
        }
        let _ = std::fs::remove_dir_all(&leaving);
    }
    let pdb = bin.join("larp.pdb");
    let pdb_bak = pdb_backup(&bin, tag);
    if pdb_bak.is_file() {
        copy_over(&pdb_bak, &pdb)?;
    } else if record.added_pdb {
        put_bytes(&pdb, None)?;
    }
    let script_bak = script_backup(&bin, tag);
    if script_bak.is_file() {
        copy_over(&script_bak, &bin.join("launch.ps1"))?;
    }
    let exe_bak = exe_backup(&bin, tag);
    copy_over(&exe_bak, &bin.join("larp.exe"))?;
    set_installed(root, build, info.to.as_deref())?;
    let to = info.to.as_deref().unwrap_or("the version before it");
    let _ = append_line(&root.join("BUILD.txt"), &format!("rolled back from {tag} to {to} by the launcher, {}", utc_date(now)));
    for p in [exe_bak, pdb_bak, script_bak, record_file(&bin, build, tag)] {
        let _ = std::fs::remove_file(p);
    }
    Ok(info)
}

/// Package files an update never replaces: the player's own settings and the launcher's files.
/// Those in `KEEP` are written only when the folder has none.
const NEVER: [&str; 4] = ["bin/larp-launcher.exe", "bin/larp-launcher.exe.old", "bin/launcher-build.txt", "bin/rx6800-release.txt"];
const KEEP: [&str; 5] = ["options.ini", "bindings.ini", "game-dir.txt", "launcher.ini", "launcher-rx6800.cmd"];
const KEPT_FOLDERS: [&str; 4] = ["cache", "data", "logs", "mods"];

/// `None`: never written; `Some(true)`: written only when missing; `Some(false)`: replaced.
fn update_rule(rel: &str, build: BuildId) -> Option<bool> {
    let rel = rel.to_ascii_lowercase();
    if NEVER.contains(&rel.as_str()) || KEPT_FOLDERS.iter().any(|f| rel.split('/').next() == Some(*f)) {
        return None;
    }
    Some(KEEP.contains(&rel.as_str()) || (build == BuildId::LarpCity && rel == "controls.ini"))
}

fn staged_files(dir: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(io(dir))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        if path == "bin/shader-replace" {
            continue;
        }
        if entry.path().is_dir() {
            staged_files(&entry.path(), &path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// One package update: the folder, the unpacked package and the release it is.
pub struct PackageUpdate<'a> {
    pub root: &'a Path,
    pub staging: &'a Path,
    pub build: BuildId,
    pub tag: &'a str,
    pub contents: &'a PackageContents,
    pub made: u64,
}

fn full_steps(u: &PackageUpdate, hook: &mut dyn FnMut(Step) -> Result<(), String>, undo: &mut Vec<Undo>, replaced: &mut Vec<PathBuf>) -> Result<(), String> {
    let PackageUpdate { root, staging, build, tag, contents, made } = *u;
    let bin = root.join("bin");
    let staged = staging.join("bin");
    let pdb = bin.join("larp.pdb");
    let script = bin.join("launch.ps1");
    let shaders = bin.join("shader-replace");

    hook(Step::Backup)?;
    let had_pdb = pdb.is_file();
    let had_shaders = shaders.is_dir();
    let exe_bak = exe_backup(&bin, tag);
    std::fs::copy(bin.join("larp.exe"), &exe_bak).map_err(io(&exe_bak))?;
    undo.push(Undo::RemoveFile(exe_bak));
    let pdb_bak = pdb_backup(&bin, tag);
    put_bytes(&pdb_bak, None)?;
    if had_pdb && contents.pdb {
        std::fs::copy(&pdb, &pdb_bak).map_err(io(&pdb_bak))?;
        undo.push(Undo::RemoveFile(pdb_bak));
    }
    let script_bak = script_backup(&bin, tag);
    put_bytes(&script_bak, None)?;
    if script.is_file() {
        std::fs::copy(&script, &script_bak).map_err(io(&script_bak))?;
        undo.push(Undo::RemoveFile(script_bak));
    }
    let record = Record { previous: installed_tag(root, build), added_pdb: contents.pdb && !had_pdb, added_shaders: contents.shaders && !had_shaders, made };
    let record_path = record_file(&bin, build, tag);
    std::fs::write(&record_path, record.text()).map_err(io(&record_path))?;
    undo.push(Undo::RemoveFile(record_path));

    if contents.shaders {
        hook(Step::Shaders)?;
        let aside = shaders_aside(&bin, tag);
        if aside.exists() {
            std::fs::remove_dir_all(&aside).map_err(io(&aside))?;
        }
        if had_shaders {
            std::fs::rename(&shaders, &aside).map_err(io(&shaders))?;
            undo.push(Undo::Rename { from: aside, to: shaders.clone() });
        }
        std::fs::rename(staged.join("shader-replace"), &shaders).map_err(io(&shaders))?;
        undo.push(Undo::RemoveDir(shaders));
    }

    hook(Step::Exe)?;
    let mut files = Vec::new();
    staged_files(staging, "", &mut files)?;
    for rel in files {
        let Some(only_if_missing) = update_rule(&rel, build) else { continue };
        let dest = crate::ini::path(root, &rel);
        if only_if_missing && dest.exists() {
            continue;
        }
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(io(dir))?;
        }
        if dest.exists() {
            let mut name = dest.file_name().unwrap_or_default().to_os_string();
            name.push(".update-old");
            let old = dest.with_file_name(name);
            put_bytes(&old, None)?;
            std::fs::rename(&dest, &old).map_err(io(&dest))?;
            undo.push(Undo::Rename { from: old.clone(), to: dest.clone() });
            replaced.push(old);
        }
        std::fs::rename(crate::ini::path(staging, &rel), &dest).map_err(io(&dest))?;
        undo.push(Undo::RemoveFile(dest));
    }

    hook(Step::ReleaseFile)?;
    let marker = bin.join(builds::MARKER);
    let before = std::fs::read(&marker).ok();
    undo.push(Undo::Bytes { file: marker, bytes: before });
    builds::write_marker(root, build, Some(tag))
}

/// Puts an extracted larp-amd or LarpCity package over the folder: `bin\shader-replace` is
/// swapped whole (a package carries its complete set), every other file replaced except the
/// player's settings and the launcher's files. larp.exe, larp.pdb, launch.ps1 and the shaders
/// are kept as the `before-<tag>` backup for Roll back; on a failure every step is undone.
pub fn apply_package(u: &PackageUpdate, hook: &mut dyn FnMut(Step) -> Result<(), String>) -> Result<(), String> {
    if !u.root.join("bin").join("larp.exe").is_file() {
        return Err("bin\\larp.exe is missing: the launcher has to sit in the larp package folder.".into());
    }
    if installed_tag(u.root, u.build).as_deref() == Some(u.tag) {
        return Err(format!("{} is already installed.", u.tag));
    }
    let mut undo = Vec::new();
    let mut replaced = Vec::new();
    let Err(e) = full_steps(u, hook, &mut undo, &mut replaced) else {
        for old in replaced {
            let _ = std::fs::remove_file(old);
        }
        return Ok(());
    };
    let failed: Vec<String> = undo.iter().rev().filter_map(|u| u.apply().err()).collect();
    if failed.is_empty() {
        Err(format!("The update failed and the previous files are back: {e}"))
    } else {
        Err(format!("The update failed ({e}), and putting the previous files back failed too: {}", failed.join("; ")))
    }
}

/// Unpacks a verified package zip next to the folder and puts it in with [`apply_package`].
pub fn update_from_zip(root: &Path, build: BuildId, zip: &Path, tag: &str, made: u64) -> Result<(), String> {
    if build == BuildId::Rx6800 || !valid_tag(tag, build.tag_prefix()) {
        return Err(format!("{tag} is not a {} release.", build.label()));
    }
    let staging = root.join("updates").join(format!("staging-{tag}"));
    match std::fs::remove_dir_all(&staging) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", staging.display())),
        _ => {}
    }
    let result = builds::extract_package(zip, build, &staging, &builds::FULL_LIMITS)
        .and_then(|contents| apply_package(&PackageUpdate { root, staging: &staging, build, tag, contents: &contents, made }, &mut |_| Ok(())));
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir(root.join("updates"));
    result?;
    prune(&root.join("bin"), build, tag);
    Ok(())
}

/// Downloads, verifies and installs a larp-amd or LarpCity release over the folder.
pub fn install_package(root: &Path, build: BuildId, release: &Release, progress: &mut dyn FnMut(&'static str, u64, u64)) -> Result<String, String> {
    let sha256 = release.sha256.as_deref().ok_or(NO_DIGEST)?;
    if installed_tag(root, build).as_deref() == Some(release.tag.as_str()) {
        return Err(format!("{} is already installed.", release.tag));
    }
    let updates = root.join("updates");
    let part = updates.join(format!("{}.part", release.asset));
    let result = (|| {
        download(release, &part, &builds::FULL_LIMITS, &mut |done, total| progress("downloading", done, total))?;
        progress("verifying", 0, 0);
        verify(&part, release.size, sha256)?;
        progress("installing", 0, 0);
        update_from_zip(root, build, &part, &release.tag, now())?;
        Ok(format!("Updated to {}. The first start will rebuild shaders.", release.tag))
    })();
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_dir(&updates);
    result
}

/// The launcher exe this run may replace: only the package's own `bin\larp-launcher.exe`, and
/// only when that is the running exe.
pub fn self_exe(root: &Path) -> Option<PathBuf> {
    let target = root.join("bin").join(LAUNCHER_EXE);
    let running = std::env::current_exe().ok()?.canonicalize().ok()?;
    (target.canonicalize().ok()? == running).then_some(target)
}

pub fn old_exe(exe: &Path) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    exe.with_file_name(name)
}

/// Replaces `exe` with `new`. Windows does not let a running exe be overwritten but does let it
/// be renamed, so `exe` becomes `<exe>.old` first; on a failure it is renamed back.
pub fn replace_exe(exe: &Path, new: &Path) -> Result<(), String> {
    let old = old_exe(exe);
    put_bytes(&old, None)?;
    std::fs::rename(exe, &old).map_err(io(exe))?;
    if let Err(e) = std::fs::rename(new, exe) {
        return match std::fs::rename(&old, exe) {
            Ok(()) => Err(format!("The new launcher could not be put in place, the old one stays: {}: {e}", exe.display())),
            Err(back) => Err(format!("The new launcher could not be put in place ({e}), and the old one could not be renamed back ({back}): it is {}", old.display())),
        };
    }
    Ok(())
}

/// Removes the `.old` exe a self-update left. The old process may still be ending, so this
/// tries for a while.
pub fn remove_old_exe(root: &Path) {
    let old = old_exe(&root.join("bin").join(LAUNCHER_EXE));
    for _ in 0..20 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub fn write_cmd_if_missing(root: &Path) -> Result<(), String> {
    let cmd = root.join(LAUNCHER_CMD);
    if cmd.exists() {
        return Ok(());
    }
    std::fs::write(&cmd, LAUNCHER_CMD_TEXT).map_err(io(&cmd))
}

/// `YYYY-MM-DD` in UTC.
pub fn utc_date(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Downloads, verifies and installs `release`. `launcher_exe` is [`self_exe`]'s answer, needed
/// for a launcher release. Returns the message to show.
pub fn install(root: &Path, release: &Release, kind: Kind, launcher_exe: Option<&Path>, progress: &mut dyn FnMut(&'static str, u64, u64)) -> Result<String, String> {
    if !valid_tag(&release.tag, kind.prefix()) {
        return Err(format!("{} is not a {} release.", release.tag, if kind == Kind::Runtime { "runtime" } else { "launcher" }));
    }
    let sha256 = release.sha256.as_deref().ok_or(NO_DIGEST)?;
    match kind {
        Kind::Runtime if installed(root).as_deref() == Some(release.tag.as_str()) => return Err(format!("{} is already installed.", release.tag)),
        Kind::Runtime if !root.join("bin").join("larp.exe").is_file() => return Err("bin\\larp.exe is missing: the launcher has to sit in the larp package folder.".into()),
        Kind::Launcher if launcher_exe.is_none() => return Err(SELF_UPDATE_UNAVAILABLE.into()),
        _ => {}
    }
    let updates = root.join("updates");
    let part = updates.join(format!("{}.part", release.asset));
    let staging = updates.join(format!("staging-{}", release.tag));
    let result = (|| {
        download(release, &part, &LIMITS, &mut |done, total| progress("downloading", done, total))?;
        progress("verifying", 0, 0);
        verify(&part, release.size, sha256)?;
        progress("installing", 0, 0);
        let contents = extract(&part, kind, &staging, &LIMITS)?;
        match (kind, launcher_exe) {
            (Kind::Launcher, Some(exe)) => {
                replace_exe(exe, &staging.join("bin").join(LAUNCHER_EXE))?;
                let _ = write_cmd_if_missing(root);
                Ok(format!("Launcher updated to {}. Restart to use it.", release.version))
            }
            _ => {
                let made = now();
                swap_runtime(root, &staging, &release.tag, &contents, made, &mut |_| Ok(()))?;
                prune(&root.join("bin"), BuildId::Rx6800, &release.tag);
                set_installed(root, BuildId::Rx6800, Some(&release.tag))?;
                Ok(format!("Updated to {}. The first start will rebuild shaders; press Build shaders to do that now.", release.tag))
            }
        }
    })();
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_dir(&updates);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::tests::temp_root;
    use zip::write::SimpleFileOptions;

    const SHA: &str = "aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";

    fn asset(tag: &str, name: &str, digest: bool) -> String {
        let digest = if digest { format!("\"sha256:{SHA}\"") } else { "null".into() };
        format!(r#"{{"name":"{name}","size":6000000,"browser_download_url":"https://github.com/shelbykb2/larp-rx6800/releases/download/{tag}/{name}","digest":{digest}}}"#)
    }

    fn release(tag: &str, published: &str, draft: bool, pre: bool, assets: &[String]) -> String {
        let published = if published.is_empty() { "null".to_string() } else { format!("\"{published}\"") };
        format!(r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":{pre},"published_at":{published},"html_url":"https://evil.example/","assets":[{}]}}"#, assets.join(","))
    }

    fn sample() -> String {
        let list = [
            release("launcher-0.9.0", "2026-12-12T00:00:00Z", false, false, &[asset("launcher-0.9.0", "larp-rx6800-launcher-0.9.0.zip", true)]),
            release("launcher-0.10.0", "2026-12-10T00:00:00Z", false, false, &[asset("launcher-0.10.0", "larp-rx6800-launcher-0.10.0.zip", true)]),
            release("launcher-0.11.0", "2026-12-13T00:00:00Z", false, true, &[asset("launcher-0.11.0", "larp-rx6800-launcher-0.11.0.zip", true)]),
            release("launcher-1.0", "2026-12-14T00:00:00Z", false, false, &[asset("launcher-1.0", "larp-rx6800-launcher-1.0.zip", true)]),
            release("launcher-2.0.0-rc1", "2026-12-14T00:00:00Z", false, false, &[asset("launcher-2.0.0-rc1", "larp-rx6800-launcher-2.0.0-rc1.zip", true)]),
            release("rx6800-4.7.0-r1", "2026-12-20T00:00:00Z", true, false, &[asset("rx6800-4.7.0-r1", "larp-rx6800-4.7.0-r1.zip", true)]),
            release("rx6800-4.6.2-r1", "2026-12-19T00:00:00Z", false, true, &[asset("rx6800-4.6.2-r1", "larp-rx6800-4.6.2-r1.zip", true)]),
            release("rx6800-4.6.1-r3", "2026-12-18T00:00:00Z", false, false, &[asset("rx6800-4.6.1-r3", "other.zip", true)]),
            release("rx6800-4.6.1-r2", "2026-12-11T00:00:00Z", false, false, &[asset("rx6800-4.6.1-r2", "larp-rx6800-4.6.1-r2.zip", false)]),
            release("rx6800-4.6.1-r1", "2026-12-09T00:00:00Z", false, false, &[asset("rx6800-4.6.1-r1", "larp-rx6800-4.6.1-r1.zip", true)]),
            release("rx6800-../x", "2026-12-21T00:00:00Z", false, false, &[asset("rx6800-../x", "larp-rx6800-../x.zip", true)]),
            release("v5.0.0", "2026-12-22T00:00:00Z", false, false, &[asset("v5.0.0", "larp-rx6800-5.0.0.zip", true)]),
        ];
        format!("[{}]", list.join(","))
    }

    #[test]
    fn selection_takes_the_newest_published_runtime_with_its_asset() {
        let c = check(&sample(), "0.3.0").unwrap();
        let r = c.runtime.unwrap();
        assert_eq!(r.tag, "rx6800-4.6.1-r2");
        assert_eq!(r.asset, "larp-rx6800-4.6.1-r2.zip");
        assert!(!r.has_digest && r.sha256.is_none());
        assert_eq!(r.page_url, "https://github.com/shelbykb2/larp-rx6800/releases/tag/rx6800-4.6.1-r2");
        let l = c.launcher.unwrap();
        assert_eq!((l.tag.as_str(), l.version.as_str()), ("launcher-0.10.0", "0.10.0"));
        assert_eq!(l.sha256.as_deref(), Some(SHA));
    }

    #[test]
    fn launcher_selection_compares_versions_as_numbers() {
        assert_eq!(check(&sample(), "0.9.5").unwrap().launcher.unwrap().version, "0.10.0");
        assert_eq!(check(&sample(), "0.10.0").unwrap().launcher, None);
        assert_eq!(check(&sample(), "1.0.0").unwrap().launcher, None);
        assert_eq!(check(&sample(), "garbage").unwrap().launcher, None);
        assert!(semver("0.10.0") > semver("0.9.0"));
        for bad in ["1.0", "1.0.0-rc1", "1.0.0.0", "a.b.c", "1..0", "", "01.x.3"] {
            assert_eq!(semver(bad), None, "{bad}");
        }
        let only_launcher = format!("[{}]", release("launcher-0.1.0", "2026-12-09T00:00:00Z", false, true, &[asset("launcher-0.1.0", "larp-rx6800-launcher-0.1.0.zip", true)]));
        assert_eq!(check(&only_launcher, "0.0.1").unwrap(), Check::default());
    }

    #[test]
    fn selection_refuses_a_foreign_download_url() {
        let json = r#"[{"tag_name":"rx6800-1","draft":false,"prerelease":false,"published_at":"2026-12-09T00:00:00Z","assets":[{"name":"larp-rx6800-1.zip","size":5,"browser_download_url":"https://evil.example/larp-rx6800-1.zip","digest":null}]}]"#;
        assert_eq!(check(json, "0.3.0").unwrap().runtime, None);
        assert!(check("{\"message\":\"rate limited\"}", "0.3.0").is_err());
    }

    #[test]
    fn tags_must_be_plain() {
        for good in ["rx6800-4.6.1-r1", "rx6800-1", "rx6800-a_b"] {
            assert!(valid_tag(good, "rx6800-"), "{good}");
        }
        for bad in ["rx6800-", "rx6800-../x", "rx6800-a/b", "rx6800-a\\b", "rx6800-1.", "rx6800-.1", "launcher-1.0.0", "rx6800-a b", "rx6800-1..2"] {
            assert!(!valid_tag(bad, "rx6800-"), "{bad}");
        }
    }

    #[test]
    fn digests() {
        assert_eq!(parse_digest(&format!("sha256:{}", SHA.to_uppercase())).as_deref(), Some(SHA));
        assert_eq!(parse_digest(&format!("sha512:{SHA}")), None);
        assert_eq!(parse_digest("sha256:abc"), None);
        assert_eq!(parse_digest(&format!("sha256:{}", SHA.replace('a', "g"))), None);
    }

    #[test]
    fn verify_checks_size_and_hash() {
        let root = temp_root("verify");
        let file = root.join("a.zip");
        std::fs::write(&file, b"hello").unwrap();
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        verify(&file, 5, good).unwrap();
        assert!(verify(&file, 6, good).unwrap_err().contains("not the 6"));
        assert!(verify(&file, 5, SHA).unwrap_err().contains("SHA-256"));
    }

    #[test]
    fn redirect_hosts() {
        for ok in [
            "https://github.com/shelbykb2/larp-rx6800/releases/download/rx6800-1/a.zip",
            "https://objects.githubusercontent.com/x?sig=1",
            "https://release-assets.githubusercontent.com/x",
            "https://GitHub.com/x",
        ] {
            assert!(allowed_url(ok), "{ok}");
        }
        for bad in [
            "http://github.com/x",
            "https://github.com.evil.com/x",
            "https://evilgithubusercontent.com/x",
            "https://githubusercontent.com/x",
            "https://github.com@evil.com/x",
            "https://user@github.com/x",
            "https://github.com:8443/x",
            "https://api.github.com/x",
            "https://evil.com/github.com",
            "/relative/path",
            "ftp://github.com/x",
            "",
        ] {
            assert!(!allowed_url(bad), "{bad}");
        }
    }

    fn zip_with(to: &Path, entries: &[(&str, &[u8])]) {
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

    const EXE: &[u8] = b"MZ new larp";

    fn try_zip(name: &str, entries: &[(&str, &[u8])], kind: Kind, limits: &Limits) -> (Result<Contents, String>, PathBuf) {
        let root = temp_root(name);
        let z = root.join("u.zip");
        zip_with(&z, entries);
        let staging = root.join("staging");
        (extract(&z, kind, &staging, limits), staging)
    }

    #[test]
    fn a_good_runtime_zip_unpacks() {
        let entries: &[(&str, &[u8])] = &[("bin/", b""), ("bin/larp.exe", EXE), ("bin/larp.pdb", b"pdb"), ("bin/shader-replace/", b""), ("bin/shader-replace/0123456789abcdef.ps.dxil", b"d")];
        let (got, staging) = try_zip("zip-good", entries, Kind::Runtime, &LIMITS);
        assert_eq!(got.unwrap(), Contents { pdb: true, shaders: true, shader_files: 1 });
        assert_eq!(std::fs::read(staging.join("bin").join("larp.exe")).unwrap(), EXE);
        assert!(staging.join("bin").join("shader-replace").join("0123456789abcdef.ps.dxil").is_file());
        let (got, _) = try_zip("zip-exe-only", &[("bin/larp.exe", EXE)], Kind::Runtime, &LIMITS);
        assert_eq!(got.unwrap(), Contents::default());
    }

    #[test]
    fn bad_runtime_zips_are_refused_before_anything_is_written() {
        let bad: &[&[(&str, &[u8])]] = &[
            &[("bin/larp.exe", EXE), ("bin/../evil.exe", b"x")],
            &[("bin/larp.exe", EXE), ("../evil.exe", b"x")],
            &[("bin/larp.exe", EXE), ("/bin/x", b"x")],
            &[("bin/larp.exe", EXE), ("bin\\..\\evil.exe", b"x")],
            &[("bin/larp.exe", EXE), ("bin\\launch.ps1", b"x")],
            &[("bin/larp.exe", EXE), ("bin/launch.ps1", b"x")],
            &[("bin/larp.exe", EXE), ("bin/shader-replace/0123456789ABCDEF.ps.dxil", b"x")],
            &[("bin/larp.exe", EXE), ("bin/shader-replace/0123456789abcdef.ps.dxil.cmd", b"x")],
            &[("bin/larp.exe", EXE), ("bin/shader-replace/sub/0123456789abcdef.ps.dxil", b"x")],
            &[("bin/larp.exe", EXE), ("bin/other/", b"")],
            &[("bin/larp.exe", EXE), ("C:/x", b"x")],
            &[("bin/larp.pdb", b"x")],
            &[("bin/larp.exe", b"not a program")],
            &[("bin/larp-launcher.exe", EXE)],
        ];
        for (i, entries) in bad.iter().enumerate() {
            let (got, staging) = try_zip("zip-bad", entries, Kind::Runtime, &LIMITS);
            assert!(got.is_err(), "case {i}");
            if i < bad.len() - 2 {
                assert!(!staging.exists(), "case {i}");
            }
        }
    }

    #[test]
    fn oversize_zips_are_refused() {
        let small = Limits { download: 100, unpacked: 20, entries: 3 };
        let (got, _) = try_zip("zip-big", &[("bin/larp.exe", EXE), ("bin/larp.pdb", &[0u8; 15])], Kind::Runtime, &small);
        assert!(got.unwrap_err().contains("more than"));
        let (got, _) = try_zip("zip-many", &[("bin/", b""), ("bin/larp.exe", EXE), ("bin/shader-replace/", b""), ("bin/shader-replace/0123456789abcdef.vs.dxil", b"")], Kind::Runtime, &small);
        assert!(got.unwrap_err().contains("entries"));
    }

    #[test]
    fn launcher_zips_take_the_exe_only() {
        let (got, staging) = try_zip("zip-launcher", &[("bin/larp-launcher.exe", EXE), ("launcher-rx6800.cmd", b"del /s C:\\")], Kind::Launcher, &LIMITS);
        got.unwrap();
        assert_eq!(std::fs::read(staging.join("bin").join(LAUNCHER_EXE)).unwrap(), EXE);
        assert!(!staging.join(LAUNCHER_CMD).exists());
        for entries in [
            &[("launcher-rx6800.cmd", b"x" as &[u8])][..],
            &[("bin/larp-launcher.exe", EXE), ("bin/larp.exe", EXE)][..],
            &[("bin/larp-launcher.exe", EXE), ("evil.cmd", b"x")][..],
        ] {
            assert!(try_zip("zip-launcher-bad", entries, Kind::Launcher, &LIMITS).0.is_err());
        }
    }

    /// A package with larp.exe, a pdb, two shaders, BUILD.txt and an earlier release.
    fn package(name: &str, previous: Option<&str>) -> PathBuf {
        let root = temp_root(name);
        let bin = root.join("bin");
        std::fs::create_dir_all(bin.join("shader-replace")).unwrap();
        std::fs::write(bin.join("launch.ps1"), "").unwrap();
        std::fs::write(bin.join("larp.exe"), b"MZ old").unwrap();
        std::fs::write(bin.join("larp.pdb"), b"old pdb").unwrap();
        std::fs::write(bin.join("shader-replace").join("1111111111111111.ps.dxil"), b"old").unwrap();
        std::fs::write(bin.join("larp.exe.before-preload-20261209.bak"), b"mine").unwrap();
        std::fs::write(root.join("BUILD.txt"), "larp-rx6800 4.6.1\r\n").unwrap();
        if let Some(p) = previous {
            std::fs::write(bin.join(RELEASE_FILE), format!("{p}\r\n")).unwrap();
        }
        root
    }

    fn stage(root: &Path, tag: &str, pdb: bool, shaders: bool) -> (PathBuf, Contents) {
        let mut entries: Vec<(&str, &[u8])> = vec![("bin/larp.exe", EXE)];
        if pdb {
            entries.push(("bin/larp.pdb", b"new pdb"));
        }
        if shaders {
            entries.push(("bin/shader-replace/2222222222222222.cs.dxil", b"new"));
        }
        let z = root.join(format!("{tag}.zip"));
        zip_with(&z, &entries);
        let staging = root.join("updates").join(format!("staging-{tag}"));
        let contents = extract(&z, Kind::Runtime, &staging, &LIMITS).unwrap();
        (staging, contents)
    }

    fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                let name = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                if name.starts_with("updates") || name.ends_with(".zip") {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, root, out);
                } else {
                    out.push((name, std::fs::read(&p).unwrap()));
                }
            }
        }
        walk(root, root, &mut out);
        out
    }

    fn ok(_: Step) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn swap_installs_and_keeps_a_backup() {
        let root = package("swap", Some("rx6800-4.6.0-r1"));
        let (staging, contents) = stage(&root, "rx6800-4.6.1-r1", true, true);
        swap_runtime(&root, &staging, "rx6800-4.6.1-r1", &contents, 1_796_774_400, &mut ok).unwrap();
        let bin = root.join("bin");
        assert_eq!(std::fs::read(bin.join("larp.exe")).unwrap(), EXE);
        assert_eq!(std::fs::read(bin.join("larp.pdb")).unwrap(), b"new pdb");
        assert!(bin.join("shader-replace").join("2222222222222222.cs.dxil").is_file());
        assert_eq!(std::fs::read(bin.join("shader-replace").join("1111111111111111.ps.dxil")).unwrap(), b"old");
        assert_eq!(std::fs::read(bin.join("larp.exe.before-rx6800-4.6.1-r1.bak")).unwrap(), b"MZ old");
        assert_eq!(std::fs::read(bin.join("larp.pdb.before-rx6800-4.6.1-r1.bak")).unwrap(), b"old pdb");
        assert!(bin.join("shader-replace.before-rx6800-4.6.1-r1").join("1111111111111111.ps.dxil").is_file());
        assert_eq!(installed(&root).as_deref(), Some("rx6800-4.6.1-r1"));
        assert_eq!(std::fs::read_to_string(root.join("BUILD.txt")).unwrap(), "larp-rx6800 4.6.1\r\nupdated to rx6800-4.6.1-r1 by the launcher, 2026-12-09\r\n");
        assert_eq!(rollback_info(&root, BuildId::Rx6800), Some(Rollback { from: "rx6800-4.6.1-r1".into(), to: Some("rx6800-4.6.0-r1".into()) }));
        assert!(swap_runtime(&root, &staging, "rx6800-4.6.1-r1", &contents, 100, &mut ok).unwrap_err().contains("already installed"));

        let back = roll_back(&root, BuildId::Rx6800, 1_796_860_800).unwrap();
        assert_eq!(back.to.as_deref(), Some("rx6800-4.6.0-r1"));
        assert_eq!(std::fs::read(bin.join("larp.exe")).unwrap(), b"MZ old");
        assert_eq!(std::fs::read(bin.join("larp.pdb")).unwrap(), b"old pdb");
        assert!(bin.join("shader-replace").join("1111111111111111.ps.dxil").is_file());
        assert!(!bin.join("shader-replace").join("2222222222222222.cs.dxil").exists());
        assert_eq!(installed(&root).as_deref(), Some("rx6800-4.6.0-r1"));
        assert!(generations(&bin, BuildId::Rx6800).is_empty());
        assert!(rollback_info(&root, BuildId::Rx6800).is_none());
        assert!(std::fs::read_to_string(root.join("BUILD.txt")).unwrap().ends_with("rolled back from rx6800-4.6.1-r1 to rx6800-4.6.0-r1 by the launcher, 2026-12-10\r\n"));
        assert_eq!(std::fs::read(bin.join("larp.exe.before-preload-20261209.bak")).unwrap(), b"mine");
    }

    #[test]
    fn rolling_back_from_an_unknown_version_removes_the_release_file_and_what_was_added() {
        let root = package("swap-unknown", None);
        let bin = root.join("bin");
        std::fs::remove_file(bin.join("larp.pdb")).unwrap();
        std::fs::remove_dir_all(bin.join("shader-replace")).unwrap();
        let (staging, contents) = stage(&root, "rx6800-1", true, true);
        swap_runtime(&root, &staging, "rx6800-1", &contents, 1, &mut ok).unwrap();
        assert_eq!(rollback_info(&root, BuildId::Rx6800).unwrap().to, None);
        roll_back(&root, BuildId::Rx6800, 0).unwrap();
        assert!(!bin.join(RELEASE_FILE).exists());
        assert!(!bin.join("larp.pdb").exists());
        assert!(!bin.join("shader-replace").exists());
        assert_eq!(std::fs::read(bin.join("larp.exe")).unwrap(), b"MZ old");
    }

    #[test]
    fn a_failure_at_any_step_puts_everything_back() {
        for fail_at in [Step::Backup, Step::Shaders, Step::Pdb, Step::Exe, Step::ReleaseFile, Step::BuildTxt] {
            let root = package("swap-fail", Some("rx6800-4.6.0-r1"));
            let before = snapshot(&root);
            let (staging, contents) = stage(&root, "rx6800-4.6.1-r1", true, true);
            let mut hook = |s: Step| if s == fail_at { Err("disk full".to_string()) } else { Ok(()) };
            let err = swap_runtime(&root, &staging, "rx6800-4.6.1-r1", &contents, 1, &mut hook).unwrap_err();
            assert!(err.contains("previous files are back"), "{fail_at:?}: {err}");
            assert_eq!(snapshot(&root), before, "{fail_at:?}");
        }
    }

    #[test]
    fn a_real_rename_failure_is_rolled_back_too() {
        let root = package("swap-fail-real", Some("rx6800-4.6.0-r1"));
        let before = snapshot(&root);
        let (staging, contents) = stage(&root, "rx6800-4.6.1-r1", false, true);
        std::fs::remove_file(staging.join("bin").join("larp.exe")).unwrap();
        assert!(swap_runtime(&root, &staging, "rx6800-4.6.1-r1", &contents, 1, &mut ok).is_err());
        assert_eq!(snapshot(&root), before);
    }

    #[test]
    fn pruning_keeps_two_generations_and_hand_made_backups() {
        let root = package("prune", Some("rx6800-1"));
        let bin = root.join("bin");
        for (i, tag) in ["rx6800-2", "rx6800-3", "rx6800-4"].iter().enumerate() {
            let (staging, contents) = stage(&root, tag, true, true);
            swap_runtime(&root, &staging, tag, &contents, 10 + i as u64, &mut ok).unwrap();
            prune(&bin, BuildId::Rx6800, tag);
        }
        std::fs::write(bin.join("larp.exe.bak"), b"mine").unwrap();
        std::fs::write(bin.join("larp.exe.before-rx6800-x.bak.old"), b"mine").unwrap();
        prune(&bin, BuildId::Rx6800, "rx6800-4");
        let left: Vec<String> = generations(&bin, BuildId::Rx6800).into_keys().collect();
        assert_eq!(left, ["rx6800-3", "rx6800-4"]);
        assert!(!bin.join("shader-replace.before-rx6800-2").exists());
        assert!(bin.join("shader-replace.before-rx6800-3").is_dir());
        for mine in ["larp.exe.before-preload-20261209.bak", "larp.exe.bak", "larp.exe.before-rx6800-x.bak.old"] {
            assert_eq!(std::fs::read(bin.join(mine)).unwrap(), b"mine", "{mine}");
        }
        let back = roll_back(&root, BuildId::Rx6800, 0).unwrap();
        assert_eq!(back.to.as_deref(), Some("rx6800-3"));
        assert_eq!(rollback_info(&root, BuildId::Rx6800).unwrap().to.as_deref(), Some("rx6800-2"));
    }

    #[test]
    fn replace_exe_renames_and_rolls_back() {
        let root = temp_root("self");
        let exe = root.join(LAUNCHER_EXE);
        std::fs::write(&exe, b"old").unwrap();
        std::fs::write(old_exe(&exe), b"stale").unwrap();
        let new = root.join("new.exe");
        std::fs::write(&new, b"new").unwrap();
        replace_exe(&exe, &new).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_exe(&exe)).unwrap(), b"old");

        let missing = root.join("missing.exe");
        let err = replace_exe(&exe, &missing).unwrap_err();
        assert!(err.contains("the old one stays"), "{err}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    }

    #[test]
    fn the_cmd_is_written_only_when_missing() {
        let root = temp_root("cmd");
        write_cmd_if_missing(&root).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(LAUNCHER_CMD)).unwrap(), "@echo off\r\nstart \"\" \"%~dp0bin\\larp-launcher.exe\"\r\n");
        std::fs::write(root.join(LAUNCHER_CMD), "mine").unwrap();
        write_cmd_if_missing(&root).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(LAUNCHER_CMD)).unwrap(), "mine");
    }

    #[test]
    fn dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_796_774_400), "2026-12-09");
    }

    fn repo_asset(repo: &str, tag: &str, name: &str) -> String {
        format!(r#"{{"name":"{name}","size":1000,"browser_download_url":"https://github.com/{repo}/releases/download/{tag}/{name}","digest":"sha256:{SHA}"}}"#)
    }

    #[test]
    fn larp_amd_selection_takes_the_newest_stable_amd_tag() {
        let amd = |tag: &str, published: &str, pre: bool, name: &str| release(tag, published, false, pre, &[repo_asset("iceboerg00/larp-amd", tag, name)]);
        let json = format!(
            "[{}]",
            [
                amd("amd-4.7-test", "2026-12-10T00:00:00Z", true, "larp-amd-4.7-test.zip"),
                amd("amd-4.6.1", "2026-12-08T09:23:17Z", false, "larp-amd-4.6.1.zip"),
                amd("amd-4.6", "2026-12-07T19:55:07Z", false, "larp-amd-4.6.zip"),
                amd("v2026.12.06-amd-4.5.1", "2026-12-09T00:00:00Z", false, "larp-amd-fix-4.5.1.zip"),
                amd("amd-4.8", "2026-12-11T00:00:00Z", false, "other.zip"),
                release("amd-4.9", "2026-12-12T00:00:00Z", true, false, &[repo_asset("iceboerg00/larp-amd", "amd-4.9", "larp-amd-4.9.zip")]),
                release("amd-5.0", "2026-12-13T00:00:00Z", false, false, &[repo_asset("evil/larp-amd", "amd-5.0", "larp-amd-5.0.zip")]),
            ]
            .join(",")
        );
        let r = latest_larp_amd(&json).unwrap().unwrap();
        assert_eq!((r.tag.as_str(), r.version.as_str(), r.asset.as_str()), ("amd-4.6.1", "4.6.1", "larp-amd-4.6.1.zip"));
        assert_eq!(r.page_url, "https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1");
        assert_eq!(r.sha256.as_deref(), Some(SHA));
        assert_eq!(larp_amd_tagged(&json, "amd-4.6").unwrap().unwrap().asset, "larp-amd-4.6.zip");
        assert_eq!(larp_amd_tagged(&json, "amd-4.7-test").unwrap(), None);
        let one = amd("amd-4.6.1", "2026-12-08T09:23:17Z", false, "larp-amd-4.6.1.zip");
        assert_eq!(larp_amd_tagged(&one, "amd-4.6.1").unwrap().unwrap().tag, "amd-4.6.1");
    }

    #[test]
    fn larpcity_selection_skips_other_systems_and_prereleases() {
        let assets = |tag: &str| {
            ["amd-windows-amd-FULL", "amd-windows-amd-UPDATE", "linux-linux-FULL", "windows-FULL", "windows-UPDATE"]
                .iter()
                .map(|k| repo_asset("larpcity/larp", tag, &format!("larp-{tag}-{k}.zip")))
                .collect::<Vec<_>>()
        };
        let latest = release("v1.3.0", "2026-12-09T01:12:27Z", false, false, &assets("v1.3.0"));
        let c = latest_larpcity(&latest).unwrap().unwrap();
        assert_eq!((c.full.tag.as_str(), c.full.version.as_str()), ("v1.3.0", "1.3.0"));
        assert_eq!(c.full.asset, "larp-v1.3.0-windows-FULL.zip");
        assert_eq!(c.update.unwrap().asset, "larp-v1.3.0-windows-UPDATE.zip");
        assert_eq!(c.full.page_url, "https://github.com/larpcity/larp/releases/tag/v1.3.0");

        let list = format!(
            "[{}]",
            [
                release("v1.4.0-rc.1", "2026-12-20T00:00:00Z", false, false, &assets("v1.4.0-rc.1")),
                release("v1.3.1-amd", "2026-12-19T00:00:00Z", false, false, &assets("v1.3.1-amd")),
                release("v1.3.1-linux", "2026-12-19T00:00:00Z", false, false, &assets("v1.3.1-linux")),
                release("v1.3.1-arc", "2026-12-19T00:00:00Z", false, false, &assets("v1.3.1-arc")),
                release("v1.5.0", "2026-12-21T00:00:00Z", false, true, &assets("v1.5.0")),
                release("v1.6.0", "2026-12-21T00:00:00Z", true, false, &assets("v1.6.0")),
                release("v1.2.9", "2026-12-22T00:00:00Z", false, false, &[repo_asset("larpcity/larp", "v1.2.9", "larp-v1.2.9-amd-windows-amd-FULL.zip")]),
                release("v1.2.10", "2026-12-23T00:00:00Z", false, false, &assets("v1.2.10")),
                latest.clone(),
            ]
            .join(",")
        );
        assert_eq!(latest_larpcity(&list).unwrap().unwrap().full.tag, "v1.3.0");
        let only_rc = release("v1.4.0-rc1", "2026-12-20T00:00:00Z", false, false, &assets("v1.4.0-rc1"));
        assert_eq!(latest_larpcity(&only_rc).unwrap(), None);
        assert_eq!(latest_larpcity("[]").unwrap(), None);
        assert!(latest_larpcity("\"x\"").is_err());
    }

    fn full_package(name: &str, build: BuildId, tag: Option<&str>) -> PathBuf {
        let root = temp_root(name);
        let bin = root.join("bin");
        std::fs::create_dir_all(bin.join("shader-replace")).unwrap();
        for d in ["cache/shaders", "data/7952987A", "logs", "mods"] {
            std::fs::create_dir_all(crate::ini::path(&root, d)).unwrap();
        }
        std::fs::write(bin.join("larp.exe"), b"MZ old").unwrap();
        std::fs::write(bin.join("launch.ps1"), b"old script").unwrap();
        std::fs::write(bin.join("old.dll"), b"old dll").unwrap();
        std::fs::write(bin.join("larp-launcher.exe"), b"MZ my launcher").unwrap();
        std::fs::write(bin.join("shader-replace").join("1111111111111111.compute.dxil"), b"old").unwrap();
        for (f, text) in [
            ("options.ini", "frame_rate = 40\r\n"),
            ("bindings.ini", "MoveUp = Z\r\n"),
            ("controls.ini", "move_up = Z\r\n"),
            ("game-dir.txt", "\u{feff}D:\\Game\r\n"),
            ("launcher.ini", "s\r\n"),
            ("launcher-rx6800.cmd", "mine\r\n"),
            ("BUILD.txt", "old build\r\n"),
            ("cache/shaders/x", "cache"),
            ("data/7952987A/save", "save"),
            ("logs/play.log", "log"),
            ("mods/m", "mod"),
        ] {
            std::fs::write(crate::ini::path(&root, f), text).unwrap();
        }
        if let Some(tag) = tag {
            builds::write_marker(&root, build, Some(tag)).unwrap();
        }
        root
    }

    fn package_zip(root: &Path, build: BuildId, tag: &str) -> PathBuf {
        let pre = if build == BuildId::LarpCity { "Larp/" } else { "" };
        let names = [
            "BUILD.txt",
            "options.ini",
            "bindings.ini",
            "controls.ini",
            "game-dir.txt",
            "launcher.ini",
            "launcher-rx6800.cmd",
            "new.txt",
            "bin/larp.exe",
            "bin/launch.ps1",
            "bin/new.dll",
            "bin/larp-launcher.exe",
            "bin/launcher-build.txt",
            "bin/shader-replace/2222222222222222.compute.dxil",
            "bin/shader-replace/nvidia-od/heap-2097152/3333333333333333.compute.dxil",
        ];
        let owned: Vec<(String, Vec<u8>)> = names
            .iter()
            .map(|n| (format!("{pre}{n}"), if n.ends_with(".exe") { format!("MZ {tag} {n}").into_bytes() } else { format!("{tag} {n}").into_bytes() }))
            .collect();
        let mut entries: Vec<(&str, &[u8])> = owned.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        if build == BuildId::LarpCity {
            entries.push(("INSTALL-UPDATE.txt", b"read me"));
        }
        let z = root.parent().unwrap().join(format!("{}-{tag}.zip", root.file_name().unwrap().to_string_lossy()));
        zip_with(&z, &entries);
        z
    }

    fn read(root: &Path, rel: &str) -> String {
        std::fs::read_to_string(crate::ini::path(root, rel)).unwrap()
    }

    #[test]
    fn package_updates_keep_the_players_files_and_roll_back() {
        for (build, old, new) in [(BuildId::LarpAmd, "amd-4.6", "amd-4.6.1"), (BuildId::LarpCity, "v1.2.0", "v1.3.0")] {
            let root = full_package("pkg-update", build, Some(old));
            let zip = package_zip(&root, build, new);
            update_from_zip(&root, build, &zip, new, 1_796_774_400).unwrap();
            assert_eq!(read(&root, "bin/larp.exe"), format!("MZ {new} bin/larp.exe"));
            assert_eq!(read(&root, "bin/launch.ps1"), format!("{new} bin/launch.ps1"));
            assert_eq!(read(&root, "bin/new.dll"), format!("{new} bin/new.dll"));
            assert_eq!(read(&root, "new.txt"), format!("{new} new.txt"));
            assert_eq!(read(&root, "BUILD.txt"), format!("{new} BUILD.txt"));
            assert_eq!(read(&root, "bin/old.dll"), "old dll");
            for (f, mine) in [
                ("options.ini", "frame_rate = 40\r\n"),
                ("bindings.ini", "MoveUp = Z\r\n"),
                ("game-dir.txt", "\u{feff}D:\\Game\r\n"),
                ("launcher.ini", "s\r\n"),
                ("launcher-rx6800.cmd", "mine\r\n"),
                ("bin/larp-launcher.exe", "MZ my launcher"),
                ("cache/shaders/x", "cache"),
                ("data/7952987A/save", "save"),
                ("logs/play.log", "log"),
                ("mods/m", "mod"),
            ] {
                assert_eq!(read(&root, f), mine, "{build:?} {f}");
            }
            let controls = if build == BuildId::LarpCity { "move_up = Z\r\n".to_string() } else { format!("{new} controls.ini") };
            assert_eq!(read(&root, "controls.ini"), controls, "{build:?}");
            let bin = root.join("bin");
            assert!(bin.join("shader-replace").join("2222222222222222.compute.dxil").is_file());
            assert!(bin.join("shader-replace").join("nvidia-od").join("heap-2097152").join("3333333333333333.compute.dxil").is_file());
            assert!(!bin.join("shader-replace").join("1111111111111111.compute.dxil").exists(), "a package's set replaces the old one");
            assert_eq!(builds::read_marker(&root), Some(builds::Marker { id: build, tag: Some(new.into()) }));
            assert!(!root.join("updates").exists());
            assert!(snapshot(&root).iter().all(|(n, _)| !n.ends_with(".update-old")));

            assert_eq!(rollback_info(&root, build), Some(Rollback { from: new.into(), to: Some(old.into()) }));
            roll_back(&root, build, 1_796_860_800).unwrap();
            assert_eq!(read(&root, "bin/larp.exe"), "MZ old");
            assert_eq!(read(&root, "bin/launch.ps1"), "old script");
            assert!(bin.join("shader-replace").join("1111111111111111.compute.dxil").is_file());
            assert!(!bin.join("shader-replace").join("2222222222222222.compute.dxil").exists());
            assert_eq!(installed_tag(&root, build).as_deref(), Some(old));
            assert!(generations(&bin, build).is_empty());
        }
    }

    #[test]
    fn a_package_update_without_a_marker_starts_one_and_cannot_roll_back_past_it() {
        let root = full_package("pkg-unknown", BuildId::LarpAmd, None);
        let zip = package_zip(&root, BuildId::LarpAmd, "amd-4.6.1");
        update_from_zip(&root, BuildId::LarpAmd, &zip, "amd-4.6.1", 1).unwrap();
        assert_eq!(installed_tag(&root, BuildId::LarpAmd).as_deref(), Some("amd-4.6.1"));
        assert!(update_from_zip(&root, BuildId::LarpAmd, &zip, "amd-4.6.1", 2).unwrap_err().contains("already installed"));
        assert_eq!(rollback_info(&root, BuildId::LarpAmd).unwrap().to, None);
        roll_back(&root, BuildId::LarpAmd, 3).unwrap();
        assert_eq!(builds::read_marker(&root), Some(builds::Marker { id: BuildId::LarpAmd, tag: None }));
        assert_eq!(read(&root, "bin/larp.exe"), "MZ old");
    }

    #[test]
    fn a_failed_package_update_puts_everything_back() {
        for fail_at in [Step::Backup, Step::Shaders, Step::Exe, Step::ReleaseFile] {
            let root = full_package("pkg-fail", BuildId::LarpCity, Some("v1.2.0"));
            let before = snapshot(&root);
            let zip = package_zip(&root, BuildId::LarpCity, "v1.3.0");
            let staging = root.join("updates").join("staging");
            let contents = builds::extract_package(&zip, BuildId::LarpCity, &staging, &builds::FULL_LIMITS).unwrap();
            let mut hook = |s: Step| if s == fail_at { Err("disk full".to_string()) } else { Ok(()) };
            let u = PackageUpdate { root: &root, staging: &staging, build: BuildId::LarpCity, tag: "v1.3.0", contents: &contents, made: 1 };
            let err = apply_package(&u, &mut hook).unwrap_err();
            assert!(err.contains("previous files are back"), "{fail_at:?}: {err}");
            assert_eq!(snapshot(&root), before, "{fail_at:?}");
        }
        let root = full_package("pkg-bad-zip", BuildId::LarpAmd, Some("amd-4.6"));
        let before = snapshot(&root);
        let z = root.parent().unwrap().join("pkg-bad-zip.zip");
        zip_with(&z, &[("bin/larp.exe", b"MZ"), ("bin/launch.ps1", b"x"), ("evil.exe", b"x")]);
        assert!(update_from_zip(&root, BuildId::LarpAmd, &z, "amd-4.6.1", 1).is_err());
        assert_eq!(snapshot(&root), before);
        assert!(!root.join("updates").exists());
    }

    /// The one live check: reads the real release list, then downloads, verifies and installs
    /// the runtime release into a scratch package folder.
    #[test]
    #[ignore = "contacts api.github.com and downloads the release"]
    fn live_release_installs_into_a_scratch_package() {
        let json = fetch_json(FORK.api).unwrap();
        let c = check(&json, env!("CARGO_PKG_VERSION")).unwrap();
        println!("runtime: {:?}\nlauncher: {:?}", c.runtime, c.launcher);
        let r = c.runtime.expect("a runtime release");
        assert_eq!(r.tag, "rx6800-4.6.1-r1");
        assert!(r.has_digest, "the asset has no digest");
        let root = package("live", None);
        let mut last = (0, 0);
        let message = install(&root, &r, Kind::Runtime, None, &mut |phase, done, total| {
            if phase == "downloading" {
                last = (done, total);
            }
        })
        .unwrap();
        println!("{message}\nbytes {last:?}");
        let bin = root.join("bin");
        assert_eq!(installed(&root).as_deref(), Some("rx6800-4.6.1-r1"));
        assert!(std::fs::metadata(bin.join("larp.exe")).unwrap().len() > 1_000_000);
        assert_eq!(std::fs::read(bin.join("larp.exe.before-rx6800-4.6.1-r1.bak")).unwrap(), b"MZ old");
        println!("shaders: {}", std::fs::read_dir(bin.join("shader-replace")).unwrap().count());
        assert!(!root.join("updates").exists());
        println!("{}", std::fs::read_to_string(root.join("BUILD.txt")).unwrap());
    }
}
