use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::{proc, strategy, tgws, zapret};

const TRAY_ID: &str = "fn-tray";

/// Reflects Hydra's active strategy in the tray tooltip — called after any
/// activation (`benchmark::activate_in_production`) and on startup once a
/// strategy is already active. `None` clears it back to the plain app name.
pub fn update_tooltip(app: &AppHandle, strategy_name: Option<&str>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tooltip = match strategy_name {
            Some(name) => format!("FN — {name}"),
            None => "FN".to_string(),
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

/// Bring the main window back to the foreground.
fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Открыть").build(app)?;
    let zapret = MenuItemBuilder::with_id("toggle_zapret", "Запрет: вкл/выкл").build(app)?;
    let tgws = MenuItemBuilder::with_id("toggle_tgws", "TGWS: вкл/выкл").build(app)?;
    let hydra_rescan =
        MenuItemBuilder::with_id("hydra_rescan", "Пересканировать стратегии").build(app)?;
    let hydra_history =
        MenuItemBuilder::with_id("hydra_history", "История переключений").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Выход").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&open)
        .separator()
        .item(&zapret)
        .item(&tgws)
        .separator()
        .item(&hydra_rescan)
        .item(&hydra_history)
        .separator()
        .item(&quit)
        .build()?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("FN")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "toggle_zapret" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let (running, strategy) = {
                        let state = app.state::<AppState>();
                        let running = state.zapret_running();
                        // Bind to a local so the MutexGuard drops before `state`.
                        let strategy = state.config.lock().unwrap().zapret.strategy_id.clone();
                        (running, strategy)
                    };
                    if running {
                        zapret::stop(&app);
                    } else {
                        let _ = zapret::start(&app, &strategy).await;
                    }
                });
            }
            "toggle_tgws" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if app.state::<AppState>().tgws_running() {
                        tgws::stop(&app);
                    } else {
                        let _ = tgws::start(&app).await;
                    }
                });
            }
            "hydra_rescan" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    match strategy::benchmark::run_default_rescan(&app).await {
                        Ok(s) => proc::log(
                            &app,
                            "zapret",
                            format!("Hydra: активирована «{}» (ручное пересканирование)", s.name),
                        ),
                        Err(error) => proc::log(
                            &app,
                            "zapret",
                            format!("Hydra: пересканирование не удалось: {error}"),
                        ),
                    }
                });
            }
            "hydra_history" => {
                show_main(app);
                let _ = app.emit("open-history-request", ());
            }
            "quit" => {
                // The only real exit path: stop modules, then terminate.
                zapret::stop(app);
                tgws::stop(app);
                app.state::<AppState>().hydra.lock().unwrap().stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
