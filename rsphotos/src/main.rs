// Hide the console window in release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod filesystem;
mod i18n;
mod imaging;
mod logging;
mod platform;
mod settings;
mod shortcuts;
mod theme;
mod ui;

use gpui_kit::{component::TitleBar, *};
use settings::{Config, OpenMode};

fn main() {
    let startup = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    logging::init();
    let config = Config::load();
    i18n::set_language(config.language);

    gpui_kit::application().with_assets(assets::AppAssets).run(move |cx| {
        gpui_kit::init(cx);
        shortcuts::bind(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = match config.window {
            Some([x, y, w, h]) => Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
            None => Bounds::centered(None, size(px(1180.), px(780.)), cx),
        };
        let window_bounds = match config.open_mode {
            OpenMode::Fullscreen => WindowBounds::Fullscreen(bounds),
            OpenMode::Maximized => WindowBounds::Maximized(bounds),
            OpenMode::Windowed if config.maximized => WindowBounds::Maximized(bounds),
            OpenMode::Windowed => WindowBounds::Windowed(bounds),
        };
        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            window_min_size: Some(size(px(720.), px(480.))),
            app_id: Some("rsphotos".into()),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| app::RsPhotos::new(config, startup, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
