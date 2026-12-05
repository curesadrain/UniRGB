mod backend;
mod commands;
mod effects;
mod engine;
mod model;
mod openrgb;
mod state;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};

use state::Core;

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle, core: Arc<Core>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Открыть UniRGB", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Подсветка вкл / выкл", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &toggle, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("UniRGB")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "toggle" => commands::toggle_power(app, &core),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // Must be registered first: focuses the running instance instead of starting a new one.
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }));
    }

    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("unirgb"));
            let core = Arc::new(Core::load(dir));
            app.manage(core.clone());

            build_tray(app.handle(), core.clone())?;

            let minimized =
                std::env::args().any(|a| a == "--minimized") || core.lock().settings.start_minimized;
            if !minimized {
                show_main(app.handle());
            }

            engine::spawn(app.handle().clone(), core);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window
                    .try_state::<Arc<Core>>()
                    .map(|c| {
                        let v = c.lock().settings.minimize_to_tray;
                        v
                    })
                    .unwrap_or(false);
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::set_lighting,
            commands::update_settings,
            commands::reconnect,
            commands::save_profile,
            commands::apply_profile,
            commands::delete_profile,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running UniRGB");
}
