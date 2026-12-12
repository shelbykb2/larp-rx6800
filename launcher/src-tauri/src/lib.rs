mod builds;
mod ini;
mod run;
mod shaders;
mod system;
mod update;
mod zips;

use builds::BuildId;
use ini::{Map, GAME_EXE};
use run::Runner;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;
use tauri::{AppHandle, Emitter, Manager, State};
use zips::scrub;

/// The package folder and the game started from it.
struct Launcher {
    root: PathBuf,
    runner: Arc<Runner>,
    specs: OnceLock<system::Specs>,
    /// larp.exe's path and modified time, and whether that exe knows `--preload`.
    preload: Mutex<Option<(PathBuf, SystemTime, bool)>>,
    /// The last look at the releases.
    releases: Mutex<Option<update::Check>>,
    /// api.github.com's answers by address, so a repository is asked once unless the player asks
    /// again (an unauthenticated address may ask 60 times an hour).
    answers: Mutex<HashMap<String, String>>,
    /// The running exe, when it is the package's bin\larp-launcher.exe: found at start, since a
    /// self-update renames it.
    self_exe: Option<PathBuf>,
    /// The launcher version installed by a self-update, waiting for a restart.
    launcher_updated: Mutex<Option<String>>,
}

impl Launcher {
    fn specs(&self) -> &system::Specs {
        self.specs.get_or_init(system::specs)
    }
}

/// The package folder as the files in it stand (`View` in api.ts).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    root: String,
    package_ok: bool,
    build: String,
    /// The build the folder holds; `None` when not recognised.
    build_id: Option<BuildId>,
    /// bin\launcher-build.txt exists.
    build_marker: bool,
    app_version: &'static str,
    game_dir: Option<String>,
    game_found: bool,
    first_run: bool,
    console: String,
    intro: bool,
    options: Map,
    settings: Map,
    bindings: Map,
    bindings_exist: bool,
    /// bin\launch.ps1's LARP_PRESENT_SIZE; `None` when the launcher cannot change it there.
    present_size: Option<String>,
    card: Option<system::Card>,
    cpu: String,
    ram_gb: u32,
    commit_gb: u32,
    os: String,
    running: bool,
    building: bool,
    updating: bool,
    update_check: bool,
    /// The installed release of the folder's build.
    installed_release: Option<String>,
    rollback: Option<update::Rollback>,
    /// The releases have been looked at in this run.
    checked: bool,
    latest_runtime: Option<update::Release>,
    latest_launcher: Option<update::Release>,
    launcher_updated: Option<String>,
    self_update: bool,
}

/// What to write (`Save` in api.ts); every map holds only the keys to set.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    console: String,
    intro: bool,
    update_check: bool,
    options: Map,
    settings: Map,
    bindings: Map,
    /// bin\launch.ps1's LARP_PRESENT_SIZE; `None` leaves the script alone.
    #[serde(default)]
    present_size: Option<String>,
}

/// `LARP_LAUNCHER_ROOT`, else the nearest folder at or above the exe's with `bin\launch.ps1`,
/// else the exe's own folder.
fn find_root() -> PathBuf {
    if let Some(root) = std::env::var_os("LARP_LAUNCHER_ROOT").filter(|r| !r.is_empty()) {
        return PathBuf::from(root);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    exe_dir.ancestors().find(|d| d.join("bin").join("launch.ps1").is_file()).map(Path::to_path_buf).unwrap_or(exe_dir)
}

fn package_ok(root: &Path) -> bool {
    let bin = root.join("bin");
    bin.join("launch.ps1").is_file() && bin.join("larp.exe").is_file()
}

fn game_found(dir: Option<&PathBuf>) -> bool {
    dir.is_some_and(|d| d.join(GAME_EXE).is_file())
}

fn view(l: &Launcher) -> View {
    let root = &l.root;
    let game_dir = ini::read_game_dir(root);
    let launcher = ini::read_launcher(root);
    let (console, intro) = launcher.clone().unwrap_or_else(|| ("x".into(), false));
    let specs = l.specs();
    let releases = l.releases.lock().unwrap().clone();
    let build = builds::detect(root);
    View {
        root: root.to_string_lossy().into_owned(),
        package_ok: package_ok(root),
        build: ini::read_build(root),
        build_id: build,
        build_marker: builds::read_marker(root).is_some(),
        app_version: env!("CARGO_PKG_VERSION"),
        game_found: game_found(game_dir.as_ref()),
        game_dir: game_dir.map(|d| d.to_string_lossy().into_owned()),
        first_run: launcher.is_none(),
        console,
        intro,
        options: ini::read_options(root),
        settings: ini::read_settings(root),
        bindings: ini::read_bindings(root),
        bindings_exist: ini::path(root, ini::BINDINGS).is_file(),
        present_size: ini::read_present_size(root),
        card: specs.card.clone(),
        cpu: specs.cpu.clone(),
        ram_gb: specs.ram_gb,
        commit_gb: specs.commit_gb,
        os: specs.os.clone(),
        running: l.runner.running(),
        building: l.runner.building(),
        updating: l.runner.updating(),
        update_check: ini::read_update_check(root),
        installed_release: build.and_then(|b| update::installed_tag(root, b)),
        rollback: build.and_then(|b| update::rollback_info(root, b)),
        checked: releases.is_some(),
        latest_runtime: releases.as_ref().and_then(|c| c.runtime.clone()),
        latest_launcher: releases.and_then(|c| c.launcher),
        launcher_updated: l.launcher_updated.lock().unwrap().clone(),
        self_update: l.self_exe.is_some(),
    }
}

#[tauri::command]
fn state(l: State<Launcher>) -> View {
    view(&l)
}

#[tauri::command]
fn set_game_dir(path: String, l: State<Launcher>) -> Result<View, String> {
    let dir = PathBuf::from(path);
    if !dir.join(GAME_EXE).is_file() {
        return Err(format!("There is no {GAME_EXE} in that folder."));
    }
    ini::write_game_dir(&l.root, &dir)?;
    Ok(view(&l))
}

fn write_save(root: &Path, save: &Save, build: Option<BuildId>) -> Result<(), String> {
    if !matches!(save.console.as_str(), "x" | "s") {
        return Err(format!("The console is x or s, not {:?}.", save.console));
    }
    if build == Some(BuildId::LarpCity) {
        if !save.settings.is_empty() || !save.bindings.is_empty() || save.present_size.is_some() {
            return Err("LarpCity's graphics and keys are set in the game (F10); the launcher does not write them.".into());
        }
        ini::check_larpcity_options(&save.options)?;
    }
    ini::check_values(ini::OPTIONS, &save.options, &[';', '#'])?;
    ini::check_values("settings.ini", &save.settings, &[';'])?;
    ini::check_bindings(&save.bindings)?;
    let launch = save.present_size.as_deref().map(|v| ini::plan_present_size(root, v)).transpose()?.flatten();
    ini::write_options(root, &save.options)?;
    ini::write_settings(root, &save.settings)?;
    ini::write_bindings(root, &save.bindings)?;
    if let Some(f) = &launch {
        ini::write_launch(root, f)?;
    }
    ini::write_launcher(root, &save.console, save.intro, save.update_check)
}

#[tauri::command]
fn save(save: Save, l: State<Launcher>) -> Result<View, String> {
    write_save(&l.root, &save, builds::detect(&l.root))?;
    Ok(view(&l))
}

/// The checks Start and Build shaders share; returns the console and the intro switch.
fn ready_to_launch(root: &Path) -> Result<(String, bool), String> {
    if !package_ok(root) {
        return Err("bin\\launch.ps1 or bin\\larp.exe is missing: the launcher has to sit in the larp package folder.".into());
    }
    if !game_found(ini::read_game_dir(root).as_ref()) {
        return Err(format!("Pick the game's folder first: the one with {GAME_EXE}."));
    }
    Ok(ini::read_launcher(root).unwrap_or_else(|| ("x".into(), false)))
}

#[tauri::command]
fn start(app: AppHandle, l: State<Launcher>) -> Result<(), String> {
    let (console, intro) = ready_to_launch(&l.root)?;
    run::start(move |s| { let _ = app.emit("status", s); }, &l.root, l.runner.clone(), &console, intro)
}

/// Whether bin\larp.exe can build shaders without the game; `None` if that could not be found
/// out (no larp.exe, or it did not answer in time).
fn preload_support(l: &Launcher) -> Option<bool> {
    let exe = l.root.join("bin").join("larp.exe");
    let modified = std::fs::metadata(&exe).and_then(|m| m.modified()).ok()?;
    if let Some((path, time, known)) = l.preload.lock().unwrap().as_ref() {
        if *path == exe && *time == modified {
            return Some(*known);
        }
    }
    let known = shaders::supports_preload(&exe)?;
    *l.preload.lock().unwrap() = Some((exe, modified, known));
    Some(known)
}

#[tauri::command]
async fn preload_supported(app: AppHandle) -> Result<Option<bool>, String> {
    tauri::async_runtime::spawn_blocking(move || preload_support(&app.state::<Launcher>())).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn build_shaders(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = app.state::<Launcher>();
        let (console, intro) = ready_to_launch(&l.root)?;
        if preload_support(&l) != Some(true) {
            return Err("This larp.exe cannot build shaders on its own: it needs a newer larp.exe.".to_string());
        }
        let emitter = app.clone();
        run::build(move |s| { let _ = emitter.emit("status", s); }, &l.root, l.runner.clone(), &console, intro)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cache_size(l: State<'_, Launcher>) -> Result<shaders::CacheSize, String> {
    let root = l.root.clone();
    tauri::async_runtime::spawn_blocking(move || shaders::cache_size(&root)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_cache(l: State<'_, Launcher>) -> Result<shaders::Cleared, String> {
    let guard = l.runner.claim_clearing()?;
    let root = l.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cleared = shaders::clear_cache(&root);
        drop(guard);
        cleared
    })
    .await
    .map_err(|e| e.to_string())
}

/// api.github.com's answer for `url`: the one this run already has, unless `again`.
fn ask(l: &Launcher, url: &str, again: bool) -> Result<String, String> {
    if !again {
        if let Some(json) = l.answers.lock().unwrap().get(url) {
            return Ok(json.clone());
        }
    }
    let json = update::fetch_json(url)?;
    l.answers.lock().unwrap().insert(url.to_string(), json.clone());
    Ok(json)
}

/// Looks at the fork's releases (for the launcher, and the runtime in an rx6800 folder) and at
/// the releases of the folder's own build, and keeps what it found for `View`.
fn look_for_releases(l: &Launcher) -> Result<update::Check, String> {
    let fork = ask(l, update::FORK.api, true)?;
    let mut check = update::check(&fork, env!("CARGO_PKG_VERSION"))?;
    check.runtime = match builds::detect(&l.root) {
        Some(BuildId::Rx6800) => check.runtime,
        Some(BuildId::LarpAmd) => update::latest_larp_amd(&ask(l, update::LARP_AMD.api, true)?)?,
        Some(BuildId::LarpCity) => update::latest_larpcity(&ask(l, update::LARPCITY.api, true)?)?.map(|c| c.update.unwrap_or(c.full)),
        None => None,
    };
    *l.releases.lock().unwrap() = Some(check.clone());
    Ok(check)
}

#[tauri::command]
async fn check_updates(app: AppHandle) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = app.state::<Launcher>();
        look_for_releases(&l).map_err(|e| scrub(&e))?;
        Ok(view(&l))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The `update` event: how far an install is.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    kind: &'static str,
    phase: &'static str,
    done: u64,
    total: u64,
    /// The zip being downloaded.
    file: String,
}

const PROGRESS_STEP: u64 = 512 * 1024;

fn progress_to<'a>(app: &'a AppHandle, kind: &'static str, file: String) -> impl FnMut(&'static str, u64, u64) + 'a {
    let mut shown = 0u64;
    move |phase, done, total| {
        if phase == "downloading" && done != total && done < shown + PROGRESS_STEP {
            return;
        }
        shown = done;
        let _ = app.emit("update", UpdateProgress { kind, phase, done, total, file: file.clone() });
    }
}

fn install_release(app: &AppHandle, l: &Launcher, kind: update::Kind) -> Result<String, String> {
    if kind == update::Kind::Launcher {
        if l.launcher_updated.lock().unwrap().is_some() {
            return Err("The new launcher is in place: restart to use it.".into());
        }
        if l.self_exe.is_none() {
            return Err(update::SELF_UPDATE_UNAVAILABLE.into());
        }
    }
    let _busy = l.runner.claim_updating()?;
    let pick = |c: &update::Check| if kind == update::Kind::Runtime { c.runtime.clone() } else { c.launcher.clone() };
    let known = l.releases.lock().unwrap().as_ref().map(pick);
    let release = match known {
        Some(r) => r,
        None => pick(&look_for_releases(l)?),
    }
    .ok_or("There is no release to install.")?;
    let kind_name = if kind == update::Kind::Runtime { "runtime" } else { "launcher" };
    let mut progress = progress_to(app, kind_name, release.asset.clone());
    let message = match (kind, builds::detect(&l.root)) {
        (update::Kind::Launcher, _) | (update::Kind::Runtime, Some(BuildId::Rx6800)) => update::install(&l.root, &release, kind, l.self_exe.as_deref(), &mut progress)?,
        (update::Kind::Runtime, Some(build)) => update::install_package(&l.root, build, &release, &mut progress)?,
        (update::Kind::Runtime, None) => return Err("This folder's build is not recognised, so the launcher does not update it.".into()),
    };
    if kind == update::Kind::Launcher {
        *l.launcher_updated.lock().unwrap() = Some(release.version);
    }
    Ok(message)
}

#[tauri::command]
async fn install_update(kind: update::Kind, app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || install_release(&app, &app.state::<Launcher>(), kind).map_err(|e| scrub(&e)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn roll_back(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = app.state::<Launcher>();
        let _busy = l.runner.claim_updating()?;
        let build = builds::detect(&l.root).ok_or("This folder's build is not recognised.")?;
        let back = update::roll_back(&l.root, build, update::now()).map_err(|e| scrub(&e))?;
        Ok(match back.to {
            Some(to) => format!("Rolled back from {} to {to}.", back.from),
            None => format!("Rolled back from {} to the version before it.", back.from),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Starts the launcher a self-update put in place, then ends this one.
#[tauri::command]
fn restart_launcher(app: AppHandle, l: State<Launcher>) -> Result<(), String> {
    if l.launcher_updated.lock().unwrap().is_none() {
        return Err("There is no new launcher to restart into.".into());
    }
    let _busy = l.runner.claim_updating()?;
    let exe = l.self_exe.clone().ok_or(update::SELF_UPDATE_UNAVAILABLE)?;
    std::process::Command::new(&exe).current_dir(&l.root).spawn().map_err(|e| scrub(&format!("Could not start the new launcher: {e}")))?;
    app.exit(0);
    Ok(())
}

/// One build on the Builds screen (`BuildEntry` in api.ts).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildEntry {
    id: BuildId,
    label: &'static str,
    project_url: &'static str,
    /// The release an install puts in: rx6800's own, larp-amd's full zip, LarpCity's FULL zip.
    latest: Option<update::Release>,
    /// rx6800 only: the larp-amd release it is laid over.
    base: Option<update::Release>,
    download_size: Option<u64>,
    installed_at: Option<String>,
    /// This launcher runs from that folder.
    current: bool,
    /// Where an install would go.
    target: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildsView {
    entries: Vec<BuildEntry>,
    suggested: Option<BuildId>,
}

/// What installing `build` downloads: its release, and for rx6800 the larp-amd release under it.
fn offer(l: &Launcher, build: BuildId) -> Result<Option<(update::Release, Option<update::Release>)>, String> {
    match build {
        BuildId::Rx6800 => {
            let Some(rx) = update::check(&ask(l, update::FORK.api, false)?, env!("CARGO_PKG_VERSION"))?.runtime else { return Ok(None) };
            let base_tag = builds::base_tag(&rx.tag).ok_or_else(|| format!("{} names no larp-amd release to lay it over.", rx.tag))?;
            let base = match update::larp_amd_tagged(&ask(l, update::LARP_AMD.api, false)?, &base_tag)? {
                Some(base) => base,
                None => update::larp_amd_tagged(&ask(l, &format!("{}{base_tag}", update::LARP_AMD_TAG_API), false)?, &base_tag)?
                    .ok_or_else(|| format!("larp-amd has no release {base_tag}, which {} is laid over.", rx.tag))?,
            };
            Ok(Some((rx, Some(base))))
        }
        BuildId::LarpAmd => Ok(update::latest_larp_amd(&ask(l, update::LARP_AMD.api, false)?)?.map(|r| (r, None))),
        BuildId::LarpCity => Ok(update::latest_larpcity(&ask(l, update::LARPCITY.api, false)?)?.map(|c| (c.full, None))),
    }
}

fn builds_view(l: &Launcher, again: bool) -> BuildsView {
    if again {
        l.answers.lock().unwrap().clear();
    }
    let installed = builds::installed(&l.root);
    let current = builds::detect(&l.root);
    let entries = builds::ALL
        .into_iter()
        .map(|id| {
            let at = installed.iter().find(|(b, _)| *b == id).map(|(_, dir)| dir.clone());
            let (latest, base, error) = match offer(l, id) {
                Ok(Some((latest, base))) => (Some(latest), base, None),
                Ok(None) => (None, None, None),
                Err(e) => (None, None, Some(scrub(&e))),
            };
            let target = if at.is_none() { l.root.parent().and_then(|p| builds::target_for(p, id).ok()) } else { None };
            BuildEntry {
                id,
                label: id.label(),
                project_url: id.project(),
                download_size: latest.as_ref().map(|r| r.size + base.as_ref().map_or(0, |b| b.size)),
                latest,
                base,
                current: current == Some(id) && at.as_deref() == Some(l.root.as_path()),
                installed_at: at.map(|d| scrub(&d.to_string_lossy())),
                target: target.map(|t| scrub(&t.to_string_lossy())),
                error,
            }
        })
        .collect();
    let suggested = l.specs().card.as_ref().and_then(|c| builds::suggestion(&c.vendor, &c.name));
    BuildsView { entries, suggested }
}

/// The installed builds, and what each would download. Asks api.github.com only for what this run
/// has not asked yet, or again for everything with `again`.
#[tauri::command]
async fn builds(again: bool, app: AppHandle) -> Result<BuildsView, String> {
    tauri::async_runtime::spawn_blocking(move || builds_view(&app.state::<Launcher>(), again)).await.map_err(|e| e.to_string())
}

fn install_build_in(app: &AppHandle, l: &Launcher, id: BuildId, copy_data: bool) -> Result<String, String> {
    let _busy = l.runner.claim_installing()?;
    if let Some((_, dir)) = builds::installed(&l.root).into_iter().find(|(b, _)| *b == id) {
        return Err(format!("{} is already installed in {}.", id.label(), dir.display()));
    }
    let parent = l.root.parent().ok_or("The package folder has no folder above it to install into.")?;
    let target = builds::target_for(parent, id)?;
    let (release, base) = offer(l, id)?.ok_or_else(|| format!("No release of {} was found.", id.label()))?;
    let updates = l.root.join("updates");
    let mut parts = Vec::new();
    let mut fetch = |r: &update::Release, limits: &update::Limits| -> Result<PathBuf, String> {
        let sha256 = r.sha256.as_deref().ok_or(update::NO_DIGEST)?;
        let part = updates.join(format!("{}.part", r.asset));
        parts.push(part.clone());
        let mut progress = progress_to(app, "build", r.asset.clone());
        update::download(r, &part, limits, &mut |done, total| progress("downloading", done, total))?;
        progress("verifying", 0, 0);
        update::verify(&part, r.size, sha256)?;
        Ok(part)
    };
    let result = (|| {
        let (package, package_tag, overlay) = match &base {
            Some(base) => (fetch(base, &builds::FULL_LIMITS)?, base.tag.as_str(), Some((fetch(&release, &update::LIMITS)?, release.tag.as_str()))),
            None => (fetch(&release, &builds::FULL_LIMITS)?, release.tag.as_str(), None),
        };
        let _ = app.emit("update", UpdateProgress { kind: "build", phase: "installing", done: 0, total: 0, file: release.asset.clone() });
        let console = ini::read_launcher(&l.root).map_or_else(|| "x".to_string(), |(c, _)| c);
        let running = std::env::current_exe().ok();
        builds::install_local(&builds::Install {
            build: id,
            target: &target,
            package_zip: &package,
            package_tag,
            overlay: overlay.as_ref().map(|(zip, tag)| (zip.as_path(), *tag)),
            from_root: &l.root,
            launcher_exe: running.as_deref(),
            console: &console,
            copy_data,
            made: update::now(),
        })
    })();
    for part in parts {
        let _ = std::fs::remove_file(part);
    }
    let _ = std::fs::remove_dir(&updates);
    result?;
    Ok(zips::scrub(&format!("{} {} is installed in {}. Press Switch to start it.", id.label(), release.tag, target.display())))
}

/// Downloads and installs a build into its own folder beside this one; progress comes as `update`
/// events of kind `build`.
#[tauri::command]
async fn install_build(id: BuildId, copy_data: bool, app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || install_build_in(&app, &app.state::<Launcher>(), id, copy_data).map_err(|e| scrub(&e)))
        .await
        .map_err(|e| e.to_string())?
}

/// Starts the launcher of another installed build, then ends this one.
#[tauri::command]
fn switch_build(id: BuildId, app: AppHandle, l: State<Launcher>) -> Result<(), String> {
    let busy = l.runner.claim_installing()?;
    let (_, dir) = builds::installed(&l.root).into_iter().find(|(b, _)| *b == id).ok_or_else(|| format!("{} is not installed.", id.label()))?;
    if dir == l.root {
        return Err(format!("The launcher already runs from the {} folder.", id.label()));
    }
    let running = std::env::current_exe().map_err(|e| e.to_string())?;
    let version = update::semver(env!("CARGO_PKG_VERSION")).unwrap_or_default();
    let exe = builds::prepare_switch(&dir, &running, version, system::exe_version).map_err(|e| scrub(&e))?;
    std::process::Command::new(&exe)
        .current_dir(&dir)
        .env_remove("LARP_LAUNCHER_ROOT")
        .spawn()
        .map_err(|e| scrub(&format!("Could not start the launcher in {}: {e}", dir.display())))?;
    std::mem::forget(busy);
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn stop(l: State<Launcher>) {
    run::stop(&l.runner);
}

#[tauri::command]
fn open_folder(which: String, l: State<Launcher>) -> Result<(), String> {
    let path = match which.as_str() {
        "logs" => {
            let logs = l.root.join("logs");
            std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
            logs
        }
        "package" => l.root.clone(),
        "game" => ini::read_game_dir(&l.root).filter(|d| d.is_dir()).ok_or("The game's folder is not chosen yet.")?,
        _ => return Err(format!("No such folder: {which}")),
    };
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
async fn zip_logs(l: State<'_, Launcher>) -> Result<String, String> {
    let root = l.root.clone();
    let zip = tauri::async_runtime::spawn_blocking(move || {
        let user = std::env::var("USERNAME").unwrap_or_default();
        zips::zip_logs(&root, &user, &system::stamp())
    })
    .await
    .map_err(|e| e.to_string())??;
    // Explorer does not understand a fully quoted "/select,<path>", which Rust's argument quoting
    // makes of a path with spaces: only the path may be quoted.
    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", zip.display())).spawn();
    Ok(zip.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_settings(path: String, l: State<Launcher>) -> Result<(), String> {
    zips::export_settings(&l.root, Path::new(&path), builds::detect(&l.root))
}

#[tauri::command]
fn import_settings(path: String, l: State<Launcher>) -> Result<View, String> {
    zips::import_settings(&l.root, Path::new(&path), &system::stamp(), builds::detect(&l.root))?;
    Ok(view(&l))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage({
            let root = find_root();
            let _ = shaders::recover(&root.join("logs"));
            let self_exe = update::self_exe(&root);
            if self_exe.is_some() {
                let root = root.clone();
                std::thread::spawn(move || update::remove_old_exe(&root));
            }
            Launcher {
                root,
                runner: Arc::default(),
                specs: OnceLock::new(),
                preload: Mutex::new(None),
                releases: Mutex::new(None),
                answers: Mutex::new(HashMap::new()),
                self_exe,
                launcher_updated: Mutex::new(None),
            }
        })
        .invoke_handler(tauri::generate_handler![
            state,
            set_game_dir,
            save,
            start,
            stop,
            preload_supported,
            build_shaders,
            cache_size,
            clear_cache,
            check_updates,
            install_update,
            roll_back,
            restart_launcher,
            builds,
            install_build,
            switch_build,
            open_folder,
            zip_logs,
            export_settings,
            import_settings
        ])
        .build(tauri::generate_context!())
        .expect("error while running the larp-rx6800 launcher")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                run::stop_build_and_wait(&app.state::<Launcher>().runner, std::time::Duration::from_secs(10));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ini::tests::temp_root;

    fn save_of(options: &[(&str, &str)], bindings: &[(&str, &str)]) -> Save {
        let map = |p: &[(&str, &str)]| p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Save { console: "s".into(), intro: false, update_check: true, options: map(options), settings: Map::new(), bindings: map(bindings), present_size: None }
    }

    #[test]
    fn a_bad_save_writes_nothing() {
        let root = temp_root("save-bad");
        assert!(write_save(&root, &save_of(&[("frame_rate", "60")], &[("MoveUp", "F13")]), None).is_err());
        assert!(write_save(&root, &save_of(&[("frame_rate", "6\n0")], &[]), None).is_err());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        write_save(&root, &save_of(&[("frame_rate", "60")], &[("MoveUp", "W")]), None).unwrap();
        assert_eq!(ini::read_launcher(&root), Some(("s".into(), false)));
        assert_eq!(ini::read_options(&root).get("frame_rate").map(String::as_str), Some("60"));
    }

    #[test]
    fn a_present_size_the_script_cannot_take_writes_nothing() {
        let root = temp_root("save-present");
        let script = ini::path(&root, ini::LAUNCH);
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "if ($x) { $env:LARP_PRESENT_SIZE = 'game' }\r\n").unwrap();
        let mut save = save_of(&[("frame_rate", "60")], &[]);
        save.present_size = Some("largest".into());
        assert!(write_save(&root, &save, Some(BuildId::Rx6800)).is_err());
        assert!(!root.join(ini::OPTIONS).exists() && !root.join(ini::LAUNCHER).exists());

        std::fs::write(&script, "Get-ChildItem env:LARP_* | Remove-Item\r\n").unwrap();
        save.present_size = Some("game".into());
        write_save(&root, &save, Some(BuildId::Rx6800)).unwrap();
        assert_eq!(ini::read_present_size(&root).as_deref(), Some("game"));
        assert_eq!(ini::read_options(&root).get("frame_rate").map(String::as_str), Some("60"));
    }

    #[test]
    fn a_larpcity_save_writes_only_what_its_launch_script_takes() {
        let root = temp_root("save-city");
        std::fs::write(root.join(ini::OPTIONS), "; mine\r\nframe_rate = 60\r\nstream_budget = default\r\n").unwrap();
        let city = Some(BuildId::LarpCity);
        for bad in [save_of(&[("frame_rate", "default")], &[]), save_of(&[("xess_fg", "off")], &[]), save_of(&[("frame_rate", "60")], &[("MoveUp", "W")])] {
            assert!(write_save(&root, &bad, city).is_err());
        }
        let mut with_settings = save_of(&[("frame_rate", "60")], &[]);
        with_settings.settings.insert("upscaler".into(), "dlss".into());
        assert!(write_save(&root, &with_settings, city).is_err());
        assert!(!root.join(ini::LAUNCHER).exists() && !root.join(ini::BINDINGS).exists());
        write_save(&root, &save_of(&[("frame_rate", "30"), ("stream_budget", "2000")], &[]), city).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(ini::OPTIONS)).unwrap(), "; mine\r\nframe_rate = 30\r\nstream_budget = 2000\r\n");
        assert!(!ini::path(&root, ini::SETTINGS).exists() && !root.join(ini::BINDINGS).exists());
    }

    #[test]
    fn package_needs_both_files() {
        let root = temp_root("package");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "").unwrap();
        assert!(!package_ok(&root));
        std::fs::write(root.join("bin").join("larp.exe"), "").unwrap();
        assert!(package_ok(&root));
    }
}
