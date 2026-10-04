//! Entry point: boot GPUI Kit, register actions/keymap, open the main window.
//! Keep this file thin; domain state lives in `model`, UI in `views`.

// Release builds on Windows are GUI apps: no console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pia_dashboard::{actions, app_icon, assets, settings::Settings, views, views::Workspace};

use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, WindowBounds, WindowOptions, px, size};

fn main() {
    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                        tracing_subscriber::EnvFilter::new("pia_dashboard=info")
                    }),
                )
                .init();

            // Must run before any component is used.
            gpui_kit::init(cx);
            app_icon::set_dock_icon();
            actions::init(cx);
            // After `gpui_kit::init`: claims the inspector slot its style
            // inspector registered. Notes land in `<crate>/.annotations/`.
            gpui_annotations::init(
                gpui_annotations::AnnotationConfig::new("PIA", env!("CARGO_MANIFEST_DIR")),
                cx,
            );

            // Load persisted settings (env > settings.toml > default) and
            // register the global before anything that reads it.
            let settings = Settings::get(cx);

            // The user's saved theme choice, else the system light/dark
            // appearance; applied once the window exists
            // (`Theme::sync_system_appearance` needs one), and again on every
            // OS appearance change so a pinned choice survives one.
            let theme_mode = settings.read(cx).theme_mode.clone();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(size(px(1200.), px(800.)), cx)),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("PIA Dashboard");
                views::apply_theme(theme_mode.as_deref(), Some(window), cx);
                window
                    .observe_window_appearance(move |window, cx| {
                        let theme_mode = Settings::get(cx).read(cx).theme_mode.clone();
                        views::apply_theme(theme_mode.as_deref(), Some(window), cx);
                        gpui_kit::component::Theme::sync_scrollbar_appearance(cx);
                    })
                    .detach();
                cx.new(|cx| Workspace::new(window, cx))
            })
            .expect("failed to open main window");

            cx.activate(true);
        });
}
