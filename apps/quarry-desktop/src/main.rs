#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use quarry_core::engine::SearchResponse;
use quarry_ingest::catalog::{CatalogStatus, IndexCatalog};
use quarry_ingest::watcher::FolderWatcher;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct AppState {
    catalog: Arc<Mutex<IndexCatalog>>,
    watcher: Mutex<Option<FolderWatcher>>,
}

#[tauri::command]
fn search_query(
    state: State<'_, AppState>,
    query: String,
    limit: usize,
) -> Result<SearchResponse, String> {
    let guard = state.catalog.lock().map_err(|e| e.to_string())?;
    guard.search(&query, limit).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_catalog_status(state: State<'_, AppState>) -> Result<CatalogStatus, String> {
    let guard = state.catalog.lock().map_err(|e| e.to_string())?;
    Ok(guard.status())
}

#[tauri::command]
fn get_document_text(state: State<'_, AppState>, external_id: String) -> Result<String, String> {
    let guard = state.catalog.lock().map_err(|e| e.to_string())?;
    guard
        .get_document_text(&external_id)
        .map_err(|e| e.to_string())
        .map(|opt| opt.unwrap_or_default())
}

#[tauri::command]
async fn add_workspace_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<CatalogStatus>, String> {
    let app_dialog = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_dialog.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(folder_path) = picked.and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };

    let catalog_arc = Arc::clone(&state.catalog);
    let catalog_ingest = Arc::clone(&catalog_arc);
    let status = tauri::async_runtime::spawn_blocking(move || -> Result<CatalogStatus, String> {
        let mut guard = catalog_ingest.lock().map_err(|e| e.to_string())?;
        guard
            .ingest_directory(&folder_path)
            .map_err(|e| e.to_string())?;
        Ok(guard.status())
    })
    .await
    .map_err(|e| e.to_string())??;

    let roots: Vec<PathBuf> = status.watched_roots.iter().map(PathBuf::from).collect();
    if let Ok(new_watcher) = FolderWatcher::start(&roots, catalog_arc) {
        if let Ok(mut w_guard) = state.watcher.lock() {
            *w_guard = Some(new_watcher);
        }
    }

    Ok(Some(status))
}

fn validate_target_exists(path: &str) -> Result<String, String> {
    let win_path = path.replace('/', "\\");
    if !Path::new(&win_path).exists() {
        return Err(format!("target path does not exist: {win_path}"));
    }
    Ok(win_path)
}

#[tauri::command]
fn open_target_path(path: String, reveal: bool) -> Result<(), String> {
    let win_path = validate_target_exists(&path)?;
    #[cfg(windows)]
    {
        if reveal {
            Command::new("explorer")
                .arg(format!("/select,{win_path}"))
                .spawn()
                .map_err(|e| e.to_string())?;
        } else {
            Command::new("explorer")
                .arg(&win_path)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (win_path, reveal);
    }
    Ok(())
}

#[tauri::command]
fn hide_launcher(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        let minimized = win.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = win.hide();
        } else {
            if minimized {
                let _ = win.unminimize();
            }
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

fn default_index_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Quarry")
        .join("index")
}

fn main() {
    let idx_dir = default_index_dir();
    let catalog = Arc::new(Mutex::new(
        IndexCatalog::open_or_create(&idx_dir)
            .expect("failed to initialize Quarry index directory"),
    ));
    let initial_roots: Vec<PathBuf> = catalog
        .lock()
        .map(|g| {
            g.status()
                .watched_roots
                .into_iter()
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    let initial_watcher = if initial_roots.is_empty() {
        None
    } else {
        FolderWatcher::start(&initial_roots, Arc::clone(&catalog)).ok()
    };

    let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);

    tauri::Builder::default()
        .manage(AppState {
            catalog,
            watcher: Mutex::new(initial_watcher),
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, event| {
                    if sc == &shortcut && event.state() == ShortcutState::Pressed {
                        toggle_main_window(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            if let Err(err) = app.global_shortcut().register(shortcut) {
                eprintln!("warning: failed to register Alt+Space global shortcut: {err}");
            }

            let show_i =
                MenuItem::with_id(app, "show", "Show Quarry (Alt+Space)", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Quarry", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Quarry Search (Alt+Space)")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => toggle_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray_icon, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        toggle_main_window(tray_icon.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            search_query,
            get_catalog_status,
            get_document_text,
            add_workspace_folder,
            open_target_path,
            hide_launcher
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quarry desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_default_index_dir_and_rejects_missing_open_target() {
        let dir = default_index_dir();
        assert!(dir.ends_with(Path::new("Quarry").join("index")));
        assert!(validate_target_exists("Z:/nonexistent/quarry/missing_file.txt").is_err());
    }

    #[test]
    fn embeds_frontend_dist_assets_instead_of_dev_server() {
        let ctx: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let index_html = ctx
            .assets()
            .get(&"index.html".into())
            .expect("embedded index.html must exist in custom-protocol build");
        let html_str = std::str::from_utf8(&index_html).expect("valid utf8 html");
        assert!(html_str.contains("Quarry"));
    }
}
