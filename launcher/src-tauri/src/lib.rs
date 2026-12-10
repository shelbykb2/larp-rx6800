mod ini;
mod run;
mod shaders;
mod system;
mod zips;

use ini::{Map, GAME_EXE};
use run::Runner;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;
use tauri::{AppHandle, Emitter, Manager, State};

/// The package folder and the game started from it.
struct Launcher {
    root: PathBuf,
    runner: Arc<Runner>,
    specs: OnceLock<system::Specs>,
    /// larp.exe's path and modified time, and whether that exe knows `--preload`.
    preload: Mutex<Option<(PathBuf, SystemTime, bool)>>,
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
    card: Option<system::Card>,
    cpu: String,
    ram_gb: u32,
    commit_gb: u32,
    os: String,
    running: bool,
    building: bool,
}

/// What to write (`Save` in api.ts); every map holds only the keys to set.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    console: String,
    intro: bool,
    options: Map,
    settings: Map,
    bindings: Map,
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
    View {
        root: root.to_string_lossy().into_owned(),
        package_ok: package_ok(root),
        build: ini::read_build(root),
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
        card: specs.card.clone(),
        cpu: specs.cpu.clone(),
        ram_gb: specs.ram_gb,
        commit_gb: specs.commit_gb,
        os: specs.os.clone(),
        running: l.runner.running(),
        building: l.runner.building(),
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

fn write_save(root: &Path, save: &Save) -> Result<(), String> {
    if !matches!(save.console.as_str(), "x" | "s") {
        return Err(format!("The console is x or s, not {:?}.", save.console));
    }
    ini::check_values(ini::OPTIONS, &save.options, &[';', '#'])?;
    ini::check_values("settings.ini", &save.settings, &[';'])?;
    ini::check_bindings(&save.bindings)?;
    ini::write_options(root, &save.options)?;
    ini::write_settings(root, &save.settings)?;
    ini::write_bindings(root, &save.bindings)?;
    ini::write_launcher(root, &save.console, save.intro)
}

#[tauri::command]
fn save(save: Save, l: State<Launcher>) -> Result<View, String> {
    write_save(&l.root, &save)?;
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
    zips::export_settings(&l.root, Path::new(&path))
}

#[tauri::command]
fn import_settings(path: String, l: State<Launcher>) -> Result<View, String> {
    zips::import_settings(&l.root, Path::new(&path), &system::stamp())?;
    Ok(view(&l))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage({
            let root = find_root();
            let _ = shaders::recover(&root.join("logs"));
            Launcher { root, runner: Arc::default(), specs: OnceLock::new(), preload: Mutex::new(None) }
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
        Save { console: "s".into(), intro: false, options: map(options), settings: Map::new(), bindings: map(bindings) }
    }

    #[test]
    fn a_bad_save_writes_nothing() {
        let root = temp_root("save-bad");
        assert!(write_save(&root, &save_of(&[("frame_rate", "60")], &[("MoveUp", "F13")])).is_err());
        assert!(write_save(&root, &save_of(&[("frame_rate", "6\n0")], &[])).is_err());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        write_save(&root, &save_of(&[("frame_rate", "60")], &[("MoveUp", "W")])).unwrap();
        assert_eq!(ini::read_launcher(&root), Some(("s".into(), false)));
        assert_eq!(ini::read_options(&root).get("frame_rate").map(String::as_str), Some("60"));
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
