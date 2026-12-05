mod backend;
mod commands;
mod effects;
mod engine;
mod installer;
mod model;
mod openrgb;
mod state;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use installer::LaunchMode;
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
    let mode = installer::detect_launch_mode();
    let mut builder = tauri::Builder::default();

    // Only lock single-instance in normal App mode so Setup can spawn the installed app cleanly.
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    if mode == LaunchMode::App {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }));
    }

    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            app.manage(mode);

            match mode {
                LaunchMode::Setup => {
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .title("Установка UniRGB")
                        .inner_size(620.0, 560.0)
                        .resizable(false)
                        .maximizable(false)
                        .decorations(false)
                        .theme(Some(Theme::Dark))
                        .background_color(Color(0, 0, 0, 255))
                        .center()
                        .visible(true)
                        .build()?;
                }
                LaunchMode::Uninstall => {
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .title("Удаление UniRGB")
                        .inner_size(520.0, 380.0)
                        .resizable(false)
                        .maximizable(false)
                        .decorations(false)
                        .theme(Some(Theme::Dark))
                        .background_color(Color(0, 0, 0, 255))
                        .center()
                        .visible(true)
                        .build()?;
                }
                LaunchMode::App => {
                    let dir = app
                        .path()
                        .app_config_dir()
                        .unwrap_or_else(|_| std::env::temp_dir().join("unirgb"));
                    let core = Arc::new(Core::load(dir));
                    app.manage(core.clone());

                    let (minimized, is_light) = {
                        let g = core.lock();
                        let m = std::env::args().any(|a| a == "--minimized") || g.settings.start_minimized;
                        (m, g.settings.theme == "light")
                    };

                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .title("UniRGB")
                        .inner_size(1180.0, 760.0)
                        .min_inner_size(900.0, 600.0)
                        .theme(Some(if is_light { Theme::Light } else { Theme::Dark }))
                        .background_color(if is_light {
                            Color(233, 233, 231, 255)
                        } else {
                            Color(0, 0, 0, 255)
                        })
                        .center()
                        .visible(!minimized)
                        .build()?;

                    build_tray(app.handle(), core.clone())?;
                    engine::spawn(app.handle().clone(), core);
                }
            }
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
            commands::get_launch_mode,
            commands::get_snapshot,
            commands::set_lighting,
            commands::update_settings,
            commands::reconnect,
            commands::save_profile,
            commands::apply_profile,
            commands::delete_profile,
            commands::set_autostart,
            installer::get_install_defaults,
            installer::perform_install,
            installer::finish_install,
            installer::perform_uninstall,
            installer::close_window,
            installer::drag_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running UniRGB");
}
