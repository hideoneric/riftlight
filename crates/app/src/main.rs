// Release builds on Windows are GUI programs, so starting Riftlight opens
// no console window. Debug builds keep the console for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Riftlight: a League of Legends desktop companion.
//!
//! Startup: logging, settings, the background engine, then the gpui
//! application with the main window. Closing the main window quits the app
//! (the overlay window, if open, closes with it), and quitting asks the
//! engine to stop.
//!
//! Environment variables for development and screenshots:
//! - `RIFTLIGHT_DEMO=1`: demo mode. The engine is not started, so the app
//!   never talks to the League client, the game or the Riot API. Instead
//!   `demo.rs` fills every page with synthetic data and a small stand-in
//!   backend answers the pages' requests. Data Dragon data and images come
//!   from the cache (missing ones are downloaded, or stay placeholders when
//!   offline). Settings changes are not saved.
//! - `RIFTLIGHT_PAGE=<page>`: open this page at startup. One of `home`,
//!   `champ_select`, `champions`, `champion_detail` (Champions with the
//!   detail panel of a demo champion), `live_game`, `search`, `settings` or
//!   `overlay` (Live Game, plus the overlay window; in demo mode only).
//! - `RIFTLIGHT_WINDOW_TITLE=<title>`: main window title instead of
//!   "Riftlight". The overlay windows are then titled
//!   "`<title> Overlay <Widget>`".

mod app_view;
mod assets;
mod components;
mod content;
mod cs_reader;
mod demo;
mod format;
mod game_art;
mod game_focus;
mod keychain;
mod offer_reader;
mod overlay;
mod scoreboard;
mod sized_image;
mod state;
mod theme;
mod ult_reader;
mod views;
mod window_image;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AppContext, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, actions, px, size,
};
use rl_engine::{
    Command, Engine, EngineEvent, EngineHandle, Notification, NotificationLevel, Paths, Settings,
};
use tracing_subscriber::EnvFilter;

use crate::app_view::AppView;
use crate::demo::StartPage;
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
    let start_page = StartPage::from_env();
    if demo::enabled() {
        let settings = demo::settings(start_page);
        let (commands, events) = demo::start_backend(&paths, settings.clone(), start_page);
        let backend = Backend {
            commands,
            events,
            engine: None,
        };
        Application::new()
            .with_assets(assets::Assets)
            .run(move |cx: &mut App| run(cx, backend, settings, notes, start_page, true));
        return;
    }

    let settings = match Settings::load(&paths.settings_file()) {
        Ok(settings) => settings,
        Err(e) => {
            tracing::warn!(error = %e, "using default settings");
            notes.push(Notification {
                level: NotificationLevel::Warning,
                message: format!("{e}. Using default settings."),
            });
            // A settings file exists, so this is not a new install: skip the
            // first-run setup.
            Settings {
                onboarding_done: true,
                ..Settings::default()
            }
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

    let backend = Backend {
        commands: engine.commands.clone(),
        events: engine.events.clone(),
        engine: Some(engine),
    };
    Application::new()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| run(cx, backend, settings, notes, start_page, false));
}

/// The channels the UI talks to: the engine's, or the demo backend's.
struct Backend {
    commands: async_channel::Sender<Command>,
    events: async_channel::Receiver<EngineEvent>,
    /// The engine, to stop it on quit. `None` in demo mode.
    engine: Option<EngineHandle>,
}

/// Builds the app inside gpui's launch callback.
fn run(
    cx: &mut App,
    backend: Backend,
    settings: Settings,
    notes: Vec<Notification>,
    start_page: Option<StartPage>,
    demo_mode: bool,
) {
    assets::load_fonts(cx);
    components::text_input::bind_keys(cx);
    cx.bind_keys([KeyBinding::new("secondary-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());

    let commands = Commands::new(backend.commands);
    let demo_events = demo_mode.then(|| demo::initial_events(&settings, start_page));
    let state = cx.new(|cx| {
        let mut state = AppState::new(settings, commands, notes);
        for event in demo_events.into_iter().flatten() {
            state.apply(event, cx);
        }
        if demo_mode {
            state.overlay_ui.offers = demo::live_game::offers();
            state.overlay_ui.scoreboard_open = demo::live_game::scoreboard_open();
            state.overlay_ui.ultimates = demo::live_game::ultimates();
        }
        if demo_mode && !matches!(start_page, Some(StartPage::LookedUp(_))) {
            state.lookup_summoner(&demo::lookup_riot_id(), cx);
        }
        if let Some(start) = start_page {
            state.navigate(start.page(), cx);
        }
        state
    });
    EngineBridge::spawn(&state, backend.events, cx);
    keychain::load_at_startup(&state, cx);
    // Demo overlays have no game to follow, so they always show.
    if !demo_mode {
        game_focus::watch(&state, cx);
        offer_reader::watch(&state, cx);
        cs_reader::watch(&state, cx);
        scoreboard::watch(&state, cx);
        ult_reader::watch(&state, cx);
    }

    // Stop the engine thread when the app quits. `shutdown` joins it, which
    // takes at most about a second.
    let engine = Rc::new(RefCell::new(backend.engine));
    cx.on_app_quit(move |_| {
        let engine = engine.borrow_mut().take();
        async move {
            if let Some(engine) = engine {
                engine.shutdown();
            }
        }
    })
    .detach();

    let title = std::env::var("RIFTLIGHT_WINDOW_TITLE")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Riftlight".to_owned());
    let bounds = Bounds::centered(None, size(px(1600.), px(1000.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone().into()),
            appears_transparent: true,
            // Only macOS reads this.
            traffic_light_position: Some(theme::MAC_WINDOW_BUTTONS),
        }),
        // The title bar is drawn by `AppView` (window controls included)
        // where the platform allows it.
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(960.), px(600.))),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let window = match cx.open_window(options, |window, cx| {
        // Wayland ignores `TitlebarOptions::title`; set it explicitly.
        window.set_window_title(&title);
        let state = state.clone();
        cx.new(|cx| AppView::new(state, window, cx))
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
    match start_page {
        Some(StartPage::Champion(tab)) => {
            let (champion_id, role) = demo::DETAIL_CHAMPION;
            state.update(cx, |s, cx| {
                s.open_champion_on(champion_id, Some(role), tab, cx)
            });
        }
        Some(StartPage::Modal(modal)) => state.update(cx, |s, cx| {
            if modal == views::Modal::Search {
                s.recent_champions = demo::settings::RECENT_SEARCHES.to_vec();
            }
            s.set_modal(Some(modal), cx)
        }),
        Some(StartPage::LookedUp(tab)) => state.update(cx, |s, cx| {
            s.lookup_summoner(&demo::lookup_riot_id(), cx);
            s.open_profile(true, tab, cx);
        }),
        Some(StartPage::Overlay) => {
            if let Some(scene) = demo::live_game::scene() {
                overlay::open_scene(&scene, &state, cx);
            }
        }
        Some(StartPage::Page(page @ views::Page::MatchDetail(_))) if demo_mode => {
            state.update(cx, |s, cx| {
                let puuid = demo::profile::own_profile().puuid;
                s.open_match(&demo::profile::start_match(), &puuid, cx);
                s.navigate(page, cx);
            })
        }
        _ => {}
    }
    // A new install starts with the setup dialog, unless a start page was
    // asked for.
    if start_page.is_none() {
        state.update(cx, |s, cx| {
            if !s.settings.onboarding_done {
                s.set_modal(Some(views::Modal::Onboarding), cx)
            }
        });
    }
    cx.activate(true);
}
