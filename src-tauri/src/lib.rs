mod ambilight;
mod backend;
mod commands;
mod components;
mod conflicts;
mod effects;
mod engine;
mod fans;
mod installer;
mod model;
mod openrgb;
mod state;
mod updater;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, LogicalSize, Manager, RunEvent, Theme, WindowEvent};

use installer::LaunchMode;
use state::Core;
use updater::UpdaterState;

fn set_ui_visible(app: &AppHandle, visible: bool) {
    if let Some(core) = app.try_state::<Arc<Core>>() {
        core.set_ui_visible(visible);
    }
}

fn show_main(app: &AppHandle) {
    set_ui_visible(app, true);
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
    // Elevated helper mode (UAC child that installs PawnIO / the OpenRGB service).
    if let Some(code) = components::cli_entry() {
        std::process::exit(code);
    }
    updater::cleanup_old_binary();
    let mode = installer::detect_launch_mode();
    let mut builder = tauri::Builder::default();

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
            let updater_state = Arc::new(UpdaterState::default());
            app.manage(updater_state.clone());
            app.manage(Arc::new(components::Components::default()));
            app.manage(Arc::new(conflicts::Conflicts::default()));

            match mode {
                LaunchMode::Setup => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.set_title("Установка UniRGB");
                        let _ = w.set_decorations(false);
                        let _ = w.set_resizable(false);
                        let _ = w.set_maximizable(false);
                        let _ = w.set_size(LogicalSize::new(620.0, 560.0));
                        let _ = w.center();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                LaunchMode::Uninstall => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.set_title("Удаление UniRGB");
                        let _ = w.set_decorations(false);
                        let _ = w.set_resizable(false);
                        let _ = w.set_maximizable(false);
                        let _ = w.set_size(LogicalSize::new(520.0, 380.0));
                        let _ = w.center();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                LaunchMode::App => {
                    let dir = app
                        .path()
                        .app_config_dir()
                        .unwrap_or_else(|_| std::env::temp_dir().join("unirgb"));
                    let core = Arc::new(Core::load(dir));
                    app.manage(core.clone());

                    let (minimized, is_light, check_updates) = {
                        let g = core.lock();
                        let m = std::env::args().any(|a| a == "--minimized") || g.settings.start_minimized;
                        (m, g.settings.theme == "light", g.settings.check_updates_on_start)
                    };

                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.set_min_size(Some(LogicalSize::new(900.0, 600.0)));
                        let _ = w.set_theme(Some(if is_light { Theme::Light } else { Theme::Dark }));
                        let _ = w.set_background_color(Some(if is_light {
                            Color(233, 233, 231, 255)
                        } else {
                            Color(0, 0, 0, 255)
                        }));
                        core.set_ui_visible(!minimized);
                        if !minimized {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }

                    build_tray(app.handle(), core.clone())?;
                    engine::spawn(app.handle().clone(), core);
                    components::spawn_startup(app.handle().clone(), check_updates);
                    {
                        let h = app.handle().clone();
                        std::thread::spawn(move || {
                            conflicts::rescan(&h);
                        });
                    }
                    if check_updates {
                        updater::spawn_startup_check(app.handle().clone(), updater_state);
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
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
                    set_ui_visible(window.app_handle(), false);
                }
            }
            // Windows reports a 0x0 size while the window is minimized.
            WindowEvent::Resized(size) => {
                let on_screen = size.width > 0 && size.height > 0 && window.is_visible().unwrap_or(true);
                set_ui_visible(window.app_handle(), on_screen);
            }
            WindowEvent::Focused(true) => set_ui_visible(window.app_handle(), true),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_launch_mode,
            commands::get_snapshot,
            commands::set_lighting,
            commands::update_settings,
            commands::reconnect,
            commands::set_ui_visible,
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
            updater::get_update_status,
            updater::check_for_updates,
            updater::install_update,
            components::get_components,
            components::install_components,
            components::check_openrgb_update,
            components::install_openrgb_update,
            conflicts::get_conflicts,
            conflicts::scan_conflicts,
            conflicts::resolve_conflict,
            commands::apply_boot_lighting,
            commands::disable_boot_lighting,
            commands::resize_zones,
            commands::list_monitors,
            fans::service_call,
            components::install_usbpcap,
            fans::fans_state,
            fans::fans_set_config,
            fans::fans_reset_all,
            fans::fans_rescan,
        ])
        .build(tauri::generate_context!())
        .expect("error while building UniRGB")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Don't leave the user-mode OpenRGB running without us.
                if let Some(c) = app.try_state::<Arc<components::Components>>() {
                    c.shutdown();
                }
            }
        });
}
