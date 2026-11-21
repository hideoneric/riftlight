//! Riftlight: a League of Legends desktop companion.
//!
//! Startup: logging, settings, the background engine, then the gpui
//! application with the main window. Closing the main window quits the app
//! (the overlay window, if open, closes with it), and quitting asks the
//! engine to stop.

mod app_view;
mod assets;
// The toolkit modules offer more than the shell uses; the pages use the
// rest as they are filled in. Unused items are expected here.
#[allow(dead_code)]
mod components;
mod overlay;
#[allow(dead_code)]
mod state;
#[allow(dead_code)]
mod theme;
mod views;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AppContext, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    actions, px, size,
};
use rl_engine::{Engine, EngineHandle, Notification, NotificationLevel, Paths, Settings};
use tracing_subscriber::EnvFilter;

use crate::app_view::AppView;
use crate::state::{AppState, Commands, EngineBridge};

actions!(riftlight, [Quit]);

/// Log filter when `RUST_LOG` is not set. The GPU crates log every shader
/// at info level, so they only report warnings.
const DEFAULT_LOG_FILTER: &str = "info,naga=warn,blade_graphics=warn";

/// App id for the main window (Wayland app id / X11 class).
const APP_ID: &str = "riftlight";

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER)),
        )
        .init();

    let mut notes = Vec::new();
    let paths = Paths::from_project_dirs().unwrap_or_else(|| {
        // No home directory: keep files next to the working directory.
        let root = std::env::current_dir()
            .unwrap_or_default()
            .join("riftlight-data");
        notes.push(Notification {
            level: NotificationLevel::Warning,
            message: format!(
                "No home directory found; storing data in {}",
                root.display()
            ),
        });
        Paths::under(&root)
    });
    let settings = match Settings::load(&paths.settings_file()) {
        Ok(settings) => settings,
        Err(e) => {
            tracing::warn!(error = %e, "using default settings");
            notes.push(Notification {
                level: NotificationLevel::Warning,
                message: format!("{e}. Using default settings."),
            });
            Settings::default()
        }
    };

    let engine = match Engine::start(settings.clone(), paths) {
        Ok(engine) => engine,
        Err(e) => {
            tracing::error!(error = %e, "could not start the engine");
            eprintln!("Riftlight could not start: {e}");
            std::process::exit(1);
        }
    };

    Application::new()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| run(cx, engine, settings, notes));
}

/// Builds the app inside gpui's launch callback.
fn run(cx: &mut App, engine: EngineHandle, settings: Settings, notes: Vec<Notification>) {
    components::text_input::bind_keys(cx);
    cx.bind_keys([KeyBinding::new("secondary-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());

    let commands = Commands::new(engine.commands.clone());
    let events = engine.events.clone();
    let state = cx.new(|_| AppState::new(settings, commands, notes));
    EngineBridge::spawn(&state, events, cx);

    // Stop the engine thread when the app quits. `shutdown` joins it, which
    // takes at most about a second.
    let engine = Rc::new(RefCell::new(Some(engine)));
    cx.on_app_quit(move |_| {
        let engine = engine.borrow_mut().take();
        async move {
            if let Some(engine) = engine {
                engine.shutdown();
            }
        }
    })
    .detach();

    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Riftlight".into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(960.), px(600.))),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let window = match cx.open_window(options, |window, cx| {
        // Wayland ignores `TitlebarOptions::title`; set it explicitly.
        window.set_window_title("Riftlight");
        let state = state.clone();
        cx.new(|cx| AppView::new(state, cx))
    }) {
        Ok(window) => window,
        Err(e) => {
            tracing::error!(error = %e, "could not open the main window");
            cx.quit();
            return;
        }
    };

    let main_id = window.window_id();
    cx.on_window_closed(move |cx| {
        if !cx.windows().iter().any(|w| w.window_id() == main_id) {
            overlay::close(cx);
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
}
