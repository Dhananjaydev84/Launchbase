// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod config;
mod win;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent, Wry};

use config::Config;

pub struct AppState {
    pub config: Mutex<Config>,
    /// PIDs Launchbase started, keyed by normalised app target (path or AUMID).
    pub tracked: Mutex<HashMap<String, Vec<u32>>>,
    /// The list currently being launched, if any.
    pub launching: Mutex<Option<String>>,
    pub cancel: AtomicBool,
    tray_items: Mutex<Option<(MenuItem<Wry>, MenuItem<Wry>)>>,
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Puts the selected list's name on the tray's Launch / Close items.
pub fn refresh_tray(app: &AppHandle) {
    let state = app.state::<AppState>();
    let name = state.config.lock().unwrap().selected_list().map(|l| l.name.clone()).unwrap_or_default();
    let items = state.tray_items.lock().unwrap();
    if let Some((launch, close)) = items.as_ref() {
        let _ = launch.set_text(format!("Launch all — {name}"));
        let _ = close.set_text(format!("Close all — {name}"));
    }
}

/// Runs a tray action on the selected list; errors are sent to the UI as a toast.
fn tray_action(app: &AppHandle, action: fn(&AppHandle, &str) -> Result<(), String>) {
    let list_id = app.state::<AppState>().config.lock().unwrap().selected_list_id.clone();
    if let Some(list_id) = list_id {
        if let Err(message) = action(app, &list_id) {
            let _ = app.emit("tray-error", message);
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Launchbase", true, None::<&str>)?;
    let launch = MenuItem::with_id(app, "launch", "Launch all", true, None::<&str>)?;
    let close = MenuItem::with_id(app, "close", "Close all", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &launch,
            &close,
            &PredefinedMenuItem::separator(app)?,
            &exit,
        ],
    )?;

    TrayIconBuilder::with_id("main")
        .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?)
        .tooltip("Launchbase")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "launch" => tray_action(app, commands::start_launch),
            "close" => tray_action(app, commands::start_close),
            "exit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    *app.state::<AppState>().tray_items.lock().unwrap() = Some((launch, close));
    refresh_tray(app);
    Ok(())
}

fn main() {
    tauri::Builder::default()
        // Must be first: a second launch just brings the existing window back.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .manage(AppState {
            config: Mutex::new(config::load()),
            tracked: Mutex::new(HashMap::new()),
            launching: Mutex::new(None),
            cancel: AtomicBool::new(false),
            tray_items: Mutex::new(None),
        })
        .setup(|app| {
            build_tray(app.handle())?;
            // Started with Windows → stay in the tray.
            if !std::env::args().any(|a| a == "--hidden") {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // The X button hides to the tray; "Exit" in the tray menu really quits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::create_list,
            commands::rename_list,
            commands::delete_list,
            commands::select_list,
            commands::pick_exe,
            commands::add_exe,
            commands::list_store_apps,
            commands::add_store_app,
            commands::remove_app,
            commands::set_app_enabled,
            commands::set_app_force_stop,
            commands::launch_all,
            commands::close_all,
            commands::get_autostart,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Launchbase");
}
