//! Commands invoked from the UI, plus the launch / close workers they start.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;

use crate::config::{self, AppEntry, AppKind, AppList, Config};
use crate::{win, AppState};

type Res<T> = Result<T, String>;

const LAUNCH_GAP: Duration = Duration::from_secs(1);

// ------------------------------------------------------------------ helpers

/// Applies `f` to a copy of the config, saves it, and only then makes it current.
fn mutate(app: &AppHandle, f: impl FnOnce(&mut Config) -> Res<()>) -> Res<Config> {
    let state = app.state::<AppState>();
    let next = {
        let mut cfg = state.config.lock().unwrap();
        let mut next = cfg.clone();
        f(&mut next)?;
        config::save(&next)?;
        *cfg = next.clone();
        next
    };
    crate::refresh_tray(app);
    Ok(next)
}

fn list_mut<'a>(cfg: &'a mut Config, list_id: &str) -> Res<&'a mut AppList> {
    cfg.lists.iter_mut().find(|l| l.id == list_id).ok_or_else(|| "That list no longer exists.".to_string())
}

fn clean_name(name: &str) -> Res<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name can't be empty.".into());
    }
    Ok(name.chars().take(60).collect())
}

/// Key used to remember launched PIDs, shared across lists so an app that is
/// in two lists is closed by either list's Close all.
fn track_key(entry: &AppEntry) -> String {
    win::normalize(&entry.target)
}

// -------------------------------------------------------------------- lists

#[tauri::command]
pub fn get_config(state: State<AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn create_list(app: AppHandle, name: String) -> Res<Config> {
    let name = clean_name(&name)?;
    mutate(&app, |cfg| {
        let id = config::new_id();
        cfg.lists.push(AppList { id: id.clone(), name, apps: Vec::new() });
        cfg.selected_list_id = Some(id);
        Ok(())
    })
}

#[tauri::command]
pub fn rename_list(app: AppHandle, list_id: String, name: String) -> Res<Config> {
    let name = clean_name(&name)?;
    mutate(&app, |cfg| {
        list_mut(cfg, &list_id)?.name = name;
        Ok(())
    })
}

#[tauri::command]
pub fn delete_list(app: AppHandle, list_id: String) -> Res<Config> {
    mutate(&app, |cfg| {
        if cfg.lists.len() <= 1 {
            return Err("You need at least one list.".into());
        }
        let idx = cfg.lists.iter().position(|l| l.id == list_id).ok_or("That list no longer exists.")?;
        cfg.lists.remove(idx);
        if cfg.selected_list_id.as_deref() == Some(list_id.as_str()) {
            cfg.selected_list_id = Some(cfg.lists[idx.min(cfg.lists.len() - 1)].id.clone());
        }
        Ok(())
    })
}

#[tauri::command]
pub fn select_list(app: AppHandle, list_id: String) -> Res<Config> {
    mutate(&app, |cfg| {
        list_mut(cfg, &list_id)?;
        cfg.selected_list_id = Some(list_id);
        Ok(())
    })
}

// --------------------------------------------------------------------- apps

#[tauri::command]
pub async fn pick_exe(app: AppHandle, window: WebviewWindow) -> Option<String> {
    app.dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a program")
        .add_filter("Programs", &["exe"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn add_exe(app: AppHandle, list_id: String, path: String) -> Res<Config> {
    let path = path.trim().trim_matches('"').trim().to_string();
    let p = Path::new(&path);
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("Only .exe files can be added.".into());
    }
    if !p.is_absolute() || !p.is_file() {
        return Err(format!("File not found: {path}"));
    }

    let (description, icon) = {
        let path = path.clone();
        win::sta(move || (win::exe_description(&path), win::icon_data_url(&path, 64))).await
    };
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
    let name = description.filter(|d| d.chars().count() <= 40).unwrap_or(stem);

    mutate(&app, |cfg| {
        let list = list_mut(cfg, &list_id)?;
        let key = win::normalize(&path);
        if list.apps.iter().any(|a| a.kind == AppKind::Exe && win::normalize(&a.target) == key) {
            return Err(format!("{name} is already in this list."));
        }
        list.apps.push(AppEntry { id: config::new_id(), name, kind: AppKind::Exe, target: path, enabled: true, icon });
        Ok(())
    })
}

#[derive(Clone, Serialize)]
pub struct StoreApp {
    name: String,
    aumid: String,
    icon: Option<String>,
}

#[tauri::command]
pub async fn list_store_apps() -> Res<Vec<StoreApp>> {
    win::sta(|| {
        let apps = win::store_apps()?;
        Ok(apps
            .into_iter()
            .map(|(name, aumid)| {
                let icon = win::icon_data_url(&format!("shell:AppsFolder\\{aumid}"), 64);
                StoreApp { name, aumid, icon }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub fn add_store_app(app: AppHandle, list_id: String, aumid: String, name: String, icon: Option<String>) -> Res<Config> {
    let name = clean_name(&name)?;
    mutate(&app, |cfg| {
        let list = list_mut(cfg, &list_id)?;
        if list.apps.iter().any(|a| a.kind == AppKind::Store && a.target.eq_ignore_ascii_case(&aumid)) {
            return Err(format!("{name} is already in this list."));
        }
        list.apps.push(AppEntry { id: config::new_id(), name, kind: AppKind::Store, target: aumid, enabled: true, icon });
        Ok(())
    })
}

#[tauri::command]
pub fn remove_app(app: AppHandle, list_id: String, app_id: String) -> Res<Config> {
    mutate(&app, |cfg| {
        list_mut(cfg, &list_id)?.apps.retain(|a| a.id != app_id);
        Ok(())
    })
}

#[tauri::command]
pub fn set_app_enabled(app: AppHandle, list_id: String, app_id: String, enabled: bool) -> Res<Config> {
    mutate(&app, |cfg| {
        let list = list_mut(cfg, &list_id)?;
        let entry = list.apps.iter_mut().find(|a| a.id == app_id).ok_or("That app is no longer in the list.")?;
        entry.enabled = enabled;
        Ok(())
    })
}

// ----------------------------------------------------------- launch / close

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProgress {
    list_id: String,
    app_id: String,
    index: usize,
    total: usize,
    status: &'static str,
    message: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchFinished {
    list_id: String,
    launched: usize,
    total: usize,
    cancelled: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CloseFinished {
    list_id: String,
    windows: usize,
}

fn enabled_apps(app: &AppHandle, list_id: &str) -> Res<Vec<AppEntry>> {
    let state = app.state::<AppState>();
    let cfg = state.config.lock().unwrap();
    let list = cfg.lists.iter().find(|l| l.id == list_id).ok_or("That list no longer exists.")?;
    let apps: Vec<AppEntry> = list.apps.iter().filter(|a| a.enabled).cloned().collect();
    if apps.is_empty() {
        return Err("There are no enabled apps in this list.".into());
    }
    Ok(apps)
}

#[tauri::command]
pub fn launch_all(app: AppHandle, list_id: String) -> Res<()> {
    start_launch(&app, &list_id)
}

#[tauri::command]
pub fn close_all(app: AppHandle, list_id: String) -> Res<()> {
    start_close(&app, &list_id)
}

/// Launches the list's enabled apps in order, one second apart, on a background thread.
pub fn start_launch(app: &AppHandle, list_id: &str) -> Res<()> {
    let apps = enabled_apps(app, list_id)?;
    let state = app.state::<AppState>();
    {
        let mut launching = state.launching.lock().unwrap();
        if launching.is_some() {
            return Err("Already launching — wait for it to finish.".into());
        }
        *launching = Some(list_id.to_string());
    }
    state.cancel.store(false, Ordering::SeqCst);

    let app = app.clone();
    let list_id = list_id.to_string();
    std::thread::spawn(move || {
        win::run_sta(move || {
            let state = app.state::<AppState>();
            let total = apps.len();
            let mut launched = 0;
            let mut cancelled = false;

            for (index, entry) in apps.iter().enumerate() {
                if index > 0 && !wait_or_cancel(&state, LAUNCH_GAP) {
                    cancelled = true;
                    break;
                }
                let progress = |status, message| LaunchProgress {
                    list_id: list_id.clone(),
                    app_id: entry.id.clone(),
                    index,
                    total,
                    status,
                    message,
                };
                let _ = app.emit("launch-progress", progress("launching", None));

                let result = match entry.kind {
                    AppKind::Exe if !Path::new(&entry.target).is_file() => Err("File not found".to_string()),
                    AppKind::Exe => win::launch_exe(&entry.target),
                    AppKind::Store => win::launch_store(&entry.target).map(Some),
                };
                match result {
                    Ok(pid) => {
                        launched += 1;
                        if let Some(pid) = pid {
                            state.tracked.lock().unwrap().entry(track_key(entry)).or_default().push(pid);
                        }
                        let _ = app.emit("launch-progress", progress("ok", None));
                    }
                    Err(e) => {
                        let _ = app.emit("launch-progress", progress("error", Some(e)));
                    }
                }
            }

            *state.launching.lock().unwrap() = None;
            let _ = app.emit("launch-finished", LaunchFinished { list_id, launched, total, cancelled });
        })
    });
    Ok(())
}

/// Sleeps for `total`, returning false early if the launch was cancelled.
fn wait_or_cancel(state: &AppState, total: Duration) -> bool {
    let step = Duration::from_millis(100);
    let mut waited = Duration::ZERO;
    while waited < total {
        if state.cancel.load(Ordering::SeqCst) {
            return false;
        }
        std::thread::sleep(step);
        waited += step;
    }
    !state.cancel.load(Ordering::SeqCst)
}

/// Gently closes the list's enabled apps (WM_CLOSE, like clicking X).
pub fn start_close(app: &AppHandle, list_id: &str) -> Res<()> {
    let apps = enabled_apps(app, list_id)?;
    let state = app.state::<AppState>();
    // Closing while that list is still launching stops the remaining launches.
    if state.launching.lock().unwrap().as_deref() == Some(list_id) {
        state.cancel.store(true, Ordering::SeqCst);
    }

    let app = app.clone();
    let list_id = list_id.to_string();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let windows = close_apps(&state, &apps);
        let _ = app.emit("close-finished", CloseFinished { list_id, windows });
    });
    Ok(())
}

fn close_apps(state: &AppState, apps: &[AppEntry]) -> usize {
    let procs = win::processes();
    let alive: HashSet<u32> = procs.iter().map(|p| p.pid).collect();
    let mut targets = HashSet::new();
    let mut tracked = state.tracked.lock().unwrap();

    for entry in apps {
        let launched = tracked.remove(&track_key(entry)).unwrap_or_default();

        // 1. The processes we started, if still running.
        targets.extend(launched.iter().copied().filter(|pid| alive.contains(pid)));
        // 2. Launcher fallback: whatever those processes started before exiting…
        targets.extend(procs.iter().filter(|p| launched.contains(&p.parent)).map(|p| p.pid));
        // …and anything running from the listed app itself.
        let matcher = (entry.kind == AppKind::Exe).then(|| win::ExeMatcher::new(&entry.target));
        for p in &procs {
            let Some(path) = &p.path else { continue };
            let hit = match &matcher {
                Some(m) => m.matches(path),
                None => win::store_app_matches(&entry.target, path),
            };
            if hit {
                targets.insert(p.pid);
            }
        }
    }
    drop(tracked);

    targets.remove(&std::process::id());
    win::close_windows(&targets)
}

// ----------------------------------------------------------------- settings

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Res<bool> {
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    result.map_err(|e| format!("Could not change the startup setting: {e}"))?;
    Ok(enabled)
}
