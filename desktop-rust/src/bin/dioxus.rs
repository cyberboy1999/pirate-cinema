#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[path = "ui/app_ui.rs"]
mod app_ui;

#[cfg(target_os = "linux")]
#[path = "ui/linux_diagnostics.rs"]
mod linux_diagnostics;

#[cfg(target_os = "linux")]
#[path = "ui/linux_posters.rs"]
mod linux_posters;

#[cfg(target_os = "linux")]
#[path = "ui/linux_renderer.rs"]
mod linux_renderer;

#[cfg(feature = "rutube-prototype")]
#[path = "../rutube_prototype.rs"]
mod rutube_prototype;

use app_ui::{
    CollectionPage, Detail, HistoryPage, Home, Icon, Library, NavButton, SearchPage, Settings,
    Welcome,
};
use base64::Engine;
use dioxus::prelude::*;
use pirate_cinema_core::desktop_engine::{
    self, add_magnet, default_data_dir, read_library, remove_torrent, search_source_titles,
    torrent_video_files,
};
use pirate_cinema_core::history::{
    CollectionList, HistoryStore, MediaMetadata, PlaybackPreferences,
};
use pirate_cinema_core::metadata::{self, Movie};
use pirate_cinema_core::migration::{legacy_profile_paths, migrate_legacy_profiles};
use pirate_cinema_core::remote_control::{self, RemoteStatus};
use pirate_cinema_core::settings::{self, CoverMode, Language, Preferences};
use pirate_cinema_core::{
    check_rust_update, magnet_info_hash, magnet_title, ReleaseUpdate, SearchResult, Torrent,
    VideoFile,
};

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, OnceLock,
};
use std::time::Duration;

static STARTUP_MAGNET: OnceLock<String> = OnceLock::new();
static INITIAL_PREFERENCES: OnceLock<Preferences> = OnceLock::new();
static ENGINE_STARTING: AtomicBool = AtomicBool::new(false);
static ENGINE_GENERATION: AtomicUsize = AtomicUsize::new(0);
static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);
static METADATA_SYNC_ACTIVE: AtomicBool = AtomicBool::new(false);
static PLAYBACK_VISIBLE: AtomicBool = AtomicBool::new(true);
static PLAYBACK_GENERATION: AtomicUsize = AtomicUsize::new(0);
static STARTUP_MIGRATION_ERROR: OnceLock<String> = OnceLock::new();
const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_ICON: &[u8] = include_bytes!("../../../public/favicon.png");
const HLS_JS: &str = include_str!("../../assets/hls.min.js");
const ARTPLAYER_JS: &str = include_str!("../../assets/artplayer.js");
const PLAYER_STATE_JS: &str = include_str!("../../assets/player-state.js");

const CSS: &str = include_str!("../../assets/app.css");

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Search,
    Library,
    Favorites,
    WatchLater,
    History,
    Detail,
    Player,
    Settings,
    Rutube,
}

#[derive(Clone, PartialEq)]
struct ServerState {
    version: String,
    torrents: Vec<Torrent>,
    error: String,
}

impl ServerState {
    fn apply_health(&mut self, result: Result<String, String>, requested: usize, current: usize) {
        if requested != current {
            return;
        }
        match result {
            Ok(version) => {
                self.version = version;
                if self.error.starts_with("FX-Torrent недоступен: ") {
                    self.error.clear();
                }
            }
            Err(error) => {
                self.version.clear();
                if self.error.is_empty() {
                    self.error = format!("FX-Torrent недоступен: {error}");
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct LibraryCard {
    torrent: Torrent,
    metadata: Option<MediaMetadata>,
    media_type: Option<String>,
    viewed: bool,
    poster: Option<String>,
    position: i64,
    duration: i64,
    favorite: bool,
    watch_later: bool,
}

#[derive(Clone, PartialEq)]
struct PlayableFile {
    file: VideoFile,
    position: i64,
    duration: i64,
    viewed: bool,
}

#[derive(Clone, PartialEq)]
struct ContinueItem {
    torrent: Torrent,
    title: String,
    file_name: String,
    file_index: i64,
    position: i64,
    duration: i64,
}

#[derive(Clone, PartialEq)]
struct PendingPlayback {
    torrent: Torrent,
    file: VideoFile,
    resume: bool,
    queue: Vec<VideoFile>,
    auto_next: bool,
}

#[derive(Clone, PartialEq)]
struct WebPlayback {
    torrent: Torrent,
    file: VideoFile,
    queue: Vec<VideoFile>,
    auto_next: bool,
    url: String,
    probe_url: String,
    heartbeat_url: String,
    position: i64,
}

#[derive(Clone)]
struct TrayState(tray_icon::TrayIcon);

fn main() {
    #[cfg(target_os = "linux")]
    if let Err(error) = linux_renderer::apply_from_args(std::env::args_os().skip(1)) {
        eprintln!("{error}");
        std::process::exit(2);
    }
    #[cfg(target_os = "linux")]
    linux_diagnostics::startup();
    if let Some(magnet) = std::env::args()
        .skip(1)
        .find(|argument| argument.contains("magnet:") && !argument.is_empty())
    {
        let _ = STARTUP_MAGNET.set(magnet.trim_matches(|c| c == '\'' || c == '"').to_owned());
    }
    if let Ok(data_dir) = default_data_dir() {
        if let Some(root) = data_dir.parent() {
            let (electron, prototype) = legacy_profile_paths();
            if let Err(error) =
                migrate_legacy_profiles(root, electron.as_deref(), prototype.as_deref())
            {
                let _ = STARTUP_MIGRATION_ERROR.set(format!(
                    "Не удалось перенести данные Electron 0.5.8: {error}"
                ));
            }
        }
    }
    if let Err(error) = desktop_engine::profile_dir()
        .and_then(|path| pirate_cinema_core::network_route::initialize(&path))
    {
        eprintln!("Network route configuration: {error}");
        std::process::exit(2);
    }
    let preferences = settings_path()
        .ok()
        .and_then(|path| settings::load_preferences(&path).ok())
        .unwrap_or_else(default_preferences);
    let close_to_tray = preferences.close_to_tray;
    let _ = pirate_cinema_core::desktop_engine::set_buffer_limit_mib(preferences.buffer_limit_mib);
    let _ = INITIAL_PREFERENCES.set(preferences);
    let window_icon =
        dioxus::desktop::icon_from_memory::<dioxus::desktop::tao::window::Icon>(APP_ICON).ok();
    let config = dioxus::desktop::Config::new()
        .with_menu(None)
        .with_window(
            dioxus::desktop::WindowBuilder::new()
                .with_title(format!("Pirate Cinema {VERSION}"))
                .with_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(1440.0, 900.0))
                .with_min_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(1024.0, 700.0))
                .with_window_icon(window_icon),
        )
        .with_close_behaviour(if close_to_tray {
            dioxus::desktop::WindowCloseBehaviour::WindowHides
        } else {
            dioxus::desktop::WindowCloseBehaviour::WindowCloses
        });
    #[cfg(target_os = "linux")]
    let config = {
        use dioxus::desktop::tao::{
            event_loop::EventLoopBuilder, platform::unix::EventLoopWindowTargetExtUnix,
        };

        let event_loop = EventLoopBuilder::with_user_event().build();
        // Dioxus 0.7.10's fallback disables WebKitGTK's DMA-BUF renderer.
        // Keep that fallback for X11, including an explicit XWayland launch.
        let use_fallback = !event_loop.is_wayland();
        config
            .with_event_loop(event_loop)
            .with_navigation_handler(|_| false)
            .with_disable_dma_buf_on_wayland(use_fallback)
            .with_on_window(move |window, _| {
                linux_diagnostics::event("native_window_created", serde_json::json!({}));
                if !use_fallback {
                    compact_wayland_header(&window);
                }
            })
    };
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(App);
}

#[cfg(target_os = "linux")]
fn compact_wayland_header(window: &dioxus::desktop::tao::window::Window) {
    use dioxus::desktop::tao::platform::unix::WindowExtUnix;
    use gtk::prelude::*;

    let Some(header) = window
        .gtk_window()
        .titlebar()
        .and_then(|titlebar| titlebar.downcast::<gtk::Bin>().ok())
        .and_then(|container| container.child())
        .and_then(|child| child.downcast::<gtk::HeaderBar>().ok())
    else {
        return;
    };
    let Some(screen) = header.screen() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    if provider
        .load_from_data(
            b"headerbar.pc-compact-header { min-height: 28px; padding-top: 0; padding-bottom: 0; }
              headerbar.pc-compact-header button.titlebutton {
                  min-height: 28px; padding-top: 0; padding-bottom: 0;
                  margin-top: 0; margin-bottom: 0;
              }",
        )
        .is_err()
    {
        return;
    }
    header.style_context().add_class("pc-compact-header");
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    header.connect_destroy(move |_| {
        gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
    });
    if std::env::var_os("PIRATE_CINEMA_TEST_EVENTS").is_some() {
        let last_height = std::cell::Cell::new(0);
        header.connect_size_allocate(move |widget, allocation| {
            let height = allocation.height();
            if height > 0 && last_height.replace(height) != height {
                linux_diagnostics::event(
                    "wayland_header_allocation",
                    serde_json::json!({"height": height, "scale": widget.scale_factor()}),
                );
            }
        });
    }
}

#[component]
fn App() -> Element {
    #[cfg(target_os = "linux")]
    use_hook(|| linux_diagnostics::event("app_render_started", serde_json::json!({})));
    #[cfg(target_os = "linux")]
    use_future(linux_diagnostics::sample_ui);
    #[cfg(target_os = "linux")]
    linux_posters::register();
    let _shutdown_guard = use_hook(|| Arc::new(ShutdownGuard));
    let desktop = dioxus::desktop::use_window();
    let brand_icon = png_data_uri(APP_ICON);
    let tray = use_hook(|| {
        let menu = tray_icon::menu::Menu::new();
        let open = tray_icon::menu::MenuItem::with_id("open", "Открыть Pirate Cinema", true, None);
        let exit = tray_icon::menu::MenuItem::with_id("exit", "Выход", true, None);
        menu.append_items(&[&open, &exit]).ok()?;
        let decoded = image::load_from_memory(APP_ICON).ok()?.into_rgba8();
        let (width, height) = decoded.dimensions();
        let icon = tray_icon::Icon::from_rgba(decoded.into_raw(), width, height).ok()?;
        Some(TrayState(
            tray_icon::TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("Pirate Cinema")
                .with_icon(icon)
                .build()
                .ok()?,
        ))
    });
    #[cfg(target_os = "linux")]
    use_hook(|| linux_diagnostics::event("tray_setup_returned", serde_json::json!({})));
    let has_tray = tray.is_some();
    use_future({
        let desktop = desktop.clone();
        move || {
            let desktop = desktop.clone();
            let tray = tray.clone();
            async move {
                let Some(tray) = tray.as_ref() else {
                    desktop.set_close_behavior(dioxus::desktop::WindowCloseBehaviour::WindowCloses);
                    return;
                };
                let _keep_alive = &tray.0;
                loop {
                    while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if event.id == "open" {
                            desktop.window.set_visible(true);
                            desktop.window.set_focus();
                        } else if event.id == "exit" {
                            flush_web_progress().await;
                            desktop.set_close_behavior(
                                dioxus::desktop::WindowCloseBehaviour::WindowCloses,
                            );
                            shutdown_owned_processes();
                            desktop.close();
                            return;
                        }
                    }
                    while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                        if matches!(event, tray_icon::TrayIconEvent::DoubleClick { .. }) {
                            desktop.window.set_visible(true);
                            desktop.window.set_focus();
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    });
    let mut page = use_signal(|| Page::Home);
    use_effect(move || {
        let active = page() == Page::Rutube;
        document::eval(&format!("window.__pirateCinemaRutubeActive={active}; if ({active}) window.__pirateCinemaArt?.pause(); window.dispatchEvent(new Event('pc-visibility'));"));
    });
    let mut language = use_signal(|| {
        INITIAL_PREFERENCES
            .get()
            .map_or(Language::Russian, |preferences| preferences.language)
    });
    let cover_mode = use_signal(|| {
        INITIAL_PREFERENCES
            .get()
            .map_or(CoverMode::Auto, |preferences| preferences.cover_mode)
    });
    use_context_provider(|| cover_mode);
    let mut query = use_signal(String::new);
    // Temporary opaque context for shared function signatures. The embedded
    // engine owns its loopback endpoint and ignores this value.
    let endpoint = use_signal(String::new);
    let mut server = use_signal(|| ServerState {
        version: String::new(),
        torrents: Vec::new(),
        error: String::new(),
    });
    let mut strict_dht_unavailable = use_signal(pirate_cinema_core::network_route::dht_unavailable);
    use_future(move || async move {
        if !pirate_cinema_core::network_route::is_strict() {
            return;
        }
        loop {
            let unavailable = pirate_cinema_core::network_route::dht_unavailable();
            if unavailable != strict_dht_unavailable() {
                strict_dht_unavailable.set(unavailable);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    let mut cards = use_signal(Vec::<LibraryCard>::new);
    let recent = use_signal(Vec::<ContinueItem>::new);
    let results = use_signal(Vec::<SearchResult>::new);
    let search_metadata = use_signal(|| None::<Movie>);
    let search_poster = use_signal(String::new);
    let mut selected = use_signal(|| None::<Torrent>);
    let mut files = use_signal(Vec::<PlayableFile>::new);
    let mut web_player = use_signal(|| None::<WebPlayback>);
    let mut remote_modal = use_signal(|| None::<remote_control::RemoteInfo>);
    let mut closing = use_signal(|| false);
    let close_window = desktop.clone();
    let _close_hook = dioxus::desktop::use_wry_event_handler(move |event, _| {
        use dioxus::desktop::tao::event::{Event, WindowEvent};
        if let Event::WindowEvent {
            window_id,
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            if *window_id != close_window.window.id() || *closing.peek() {
                return;
            }
            smoke_trace("close_requested");
            let close_to_tray = settings_path()
                .ok()
                .and_then(|path| settings::load_preferences(&path).ok())
                .map(|preferences| preferences.close_to_tray)
                .unwrap_or(true);
            if close_to_tray && has_tray {
                smoke_trace("close_to_tray");
                close_window.set_close_behavior(dioxus::desktop::WindowCloseBehaviour::WindowHides);
                return;
            }
            smoke_trace("shutdown_requested");
            closing.set(true);
            close_window.set_close_behavior(dioxus::desktop::WindowCloseBehaviour::WindowHides);
            let close_window = close_window.clone();
            spawn(async move {
                smoke_trace("shutdown_task_started");
                flush_web_progress().await;
                smoke_trace("progress_flushed");
                let result = tokio::task::spawn_blocking(shutdown_owned_processes).await;
                smoke_trace(if result.is_ok() {
                    "shutdown_worker_finished"
                } else {
                    "shutdown_worker_error"
                });
                close_window
                    .set_close_behavior(dioxus::desktop::WindowCloseBehaviour::WindowCloses);
                close_window.close();
                smoke_trace("close_enqueued");
            });
        }
    });
    // In packaged smoke tests, acknowledge an actual rendered DOM before asking the OS to close.
    use_future(smoke_ready);
    let visibility_window = desktop.clone();
    use_future(move || {
        let visibility_window = visibility_window.clone();
        async move {
            loop {
                let visible = visibility_window.window.is_visible()
                    && !visibility_window.window.is_minimized();
                PLAYBACK_VISIBLE.store(visible, Ordering::Release);
                let mut eval = document::eval(&format!("if(window.__pirateCinemaVisible !== {visible}) {{ window.__pirateCinemaVisible={visible}; window.dispatchEvent(new Event('pc-visibility')); }} dioxus.send(true);"));
                let _ = eval.recv::<bool>().await;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
    });
    let remote_window = desktop.clone();
    use_future(move || {
        let remote_window = remote_window.clone();
        async move {
            loop {
                if remote_control::info().is_some() {
                    let commands = remote_control::take_commands();
                    let fullscreen_requested = commands
                        .iter()
                        .filter(|command| {
                            matches!(command, remote_control::RemoteCommand::Fullscreen)
                        })
                        .count()
                        % 2
                        == 1;
                    if let Some(playback) = web_player.peek().as_ref() {
                        let title = serde_json::to_string(&playback.file.name)
                            .unwrap_or_else(|_| "\"Video\"".into());
                        let commands =
                            serde_json::to_string(&commands).unwrap_or_else(|_| "[]".into());
                        let script = format!(
                            r#"
                        const art=window.__pirateCinemaArt;
                        const commands={commands};
                        let fullscreenState=Boolean(art?.fullscreen||art?.fullscreenWeb||document.fullscreenElement);
                        if(art) for(const command of commands) {{
                            if(command.action==='toggle') art.playing ? art.pause() : art.play();
                            else if(command.action==='seek_relative') art.currentTime=Math.max(0,Math.min(art.duration||0,(art.currentTime||0)+command.seconds));
                            else if(command.action==='seek_absolute') art.currentTime=Math.max(0,Math.min(art.duration||0,command.seconds));
                            else if(command.action==='volume') art.volume=Math.max(0,Math.min(1,command.value));
                            else if(command.action==='next') document.querySelector('.pc-next-episode')?.click();
                            else if(command.action==='fullscreen') {{ fullscreenState=!fullscreenState; art.fullscreen=false; art.fullscreenWeb=fullscreenState; if(!fullscreenState && document.fullscreenElement) document.exitFullscreen().catch(()=>{{}}); }}
                            else if(command.action==='audio') {{ const select=document.querySelector('.pc-audio'); if(select && [...select.options].some(option=>option.value===command.value)) {{ select.value=command.value; select.dispatchEvent(new Event('change')); }} }}
                        }}
                        const audio=document.querySelector('.pc-audio');
                        dioxus.send(art ? {{available:true,title:{title},playing:Boolean(art.playing),current_time:Number(art.currentTime)||0,duration:Number(art.duration)||0,volume:Number(art.volume)||0,audio:audio?[...audio.options].filter(option=>option.value).map(option=>({{value:option.value,label:option.textContent||option.value}})):[],selected_audio:audio?.value||'',fullscreen:fullscreenState}} : {{available:false,title:'',playing:false,current_time:0,duration:0,volume:1,audio:[],selected_audio:'',fullscreen:false}});
                        "#
                        );
                        let mut eval = document::eval(&script);
                        if let Ok(status) = eval.recv::<RemoteStatus>().await {
                            if fullscreen_requested {
                                remote_window.set_fullscreen(status.fullscreen);
                            }
                            remote_control::update_status(status);
                        }
                    } else {
                        remote_control::update_status(RemoteStatus::default());
                    }
                }
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
        }
    });
    let mut return_page = use_signal(|| Page::Library);
    let mut saving_video = use_signal(|| false);
    let mut save_status = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut metadata_status = use_signal(String::new);
    // Retain selected genres when a Home title opens Search and the user returns.
    let movie_genre = use_signal(|| Some("Action"));
    let series_genre = use_signal(|| Some("Drama"));
    let mut add_already_exists = use_signal(|| None::<bool>);
    let mut pending_duplicate = use_signal(|| None::<(SearchResult, bool)>);
    let mut pending_playback = use_signal(|| None::<PendingPlayback>);
    let mut onboarding = use_signal(|| {
        INITIAL_PREFERENCES
            .get()
            .is_some_and(|preferences| preferences.onboarding_complete)
    });
    let mut startup_update = use_signal(|| None::<ReleaseUpdate>);
    let mut startup_preview = use_signal(|| true);

    use_future(move || async move {
        // The Rust backend already lives in this process. Keep the brand visible
        // just long enough to avoid flashing partially initialized UI.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        startup_preview.set(false);
    });

    use_effect(move || {
        let Some(playback) = web_player() else {
            return;
        };
        if *page.peek() != Page::Player {
            return_page.set(*page.peek());
            page.set(Page::Player);
        }
        let key = format!("{}-{}", playback.torrent.hash, playback.file.id);
        let selector = serde_json::to_string(&key).unwrap_or_else(|_| "\"\"".into());
        let episodes = playback
            .queue
            .iter()
            .map(|file| {
                serde_json::json!({
                    "id": file.id,
                    "name": file.name,
                    "current": file.id == playback.file.id,
                })
            })
            .collect::<Vec<_>>();
        let episodes = serde_json::to_string(&episodes).unwrap_or_else(|_| "[]".into());
        let next_episode_id = next_episode(&playback.queue, playback.file.id).map(|file| file.id);
        let next_episode_id =
            serde_json::to_string(&next_episode_id).unwrap_or_else(|_| "null".into());
        let torrent_hash =
            serde_json::to_string(&playback.torrent.hash).unwrap_or_else(|_| "\"\"".into());
        let current_file_id = playback.file.id;
        let audio_preference = history_path()
            .ok()
            .and_then(|path| HistoryStore::open(&path).ok())
            .and_then(|history| {
                history
                    .web_audio_preference(&playback.torrent.hash)
                    .ok()
                    .flatten()
            })
            .map(|(language, title)| serde_json::json!({"language":language,"title":title}));
        let audio_preference =
            serde_json::to_string(&audio_preference).unwrap_or_else(|_| "null".into());
        let auto_next = playback.auto_next;
        let script = format!(
            r#"
            {player_state_js}
            const key = {selector};
            const episodes = {episodes};
            const torrentHash = {torrent_hash};
            let currentFileId = {current_file_id};
            let nextEpisodeId = {next_episode_id};
            let container = null;
            for (let attempt = 0; attempt < 50; attempt++) {{
                container = document.querySelector(`[data-playback-key="${{key}}"]`);
                if (container) break;
                await new Promise(resolve => setTimeout(resolve, 100));
            }}
            if (!container) return;
            if (window.__pirateCinemaContainer === container && window.__pirateCinemaTorrent === torrentHash && window.__pirateCinemaSwitch) {{
                await window.__pirateCinemaSwitch(currentFileId, nextEpisodeId);
                return;
            }}
            {hls_js}
            {artplayer_js}
            if (!window.Artplayer || !window.Hls || !window.Hls.isSupported()) {{
                dioxus.send({{ kind: 'error', message: 'WebView2 не поддерживает ArtPlayer или Media Source Extensions' }});
                return;
            }}
            if (window.__pirateCinemaDispose) window.__pirateCinemaDispose();
            if (window.__pirateCinemaArt) window.__pirateCinemaArt.destroy();
            if (window.__pirateCinemaHls) window.__pirateCinemaHls.destroy();
            window.__pirateCinemaSwitch = null;
            window.__pirateCinemaTorrent = torrentHash;
            window.__pirateCinemaContainer = container;
            let switching = false;
            let sourceReady = false;
            let failSwitch = null;
            let audioPreference = {audio_preference};
            let autoNext = {auto_next};
            let selectedAudio = null;
            let audioTracks = [];
            let restoringAudio = false;
            let preparedFile = null;
            let pendingEnd = false;
            let retryPosition = 0;
            const canStart = () => !window.__pirateCinemaRutubeActive && window.PiratePlayerState.canStart(window.__pirateCinemaVisible, document.hidden);
            let hls = null;
            let video = null;
            let recoveryAttempts = 0;
            let playbackStarted = false;
            let streamHealthy = false;
            let restorePositionListener = null;
            const bufferedAhead = () => {{
                if (!video) return 0;
                const position = video.currentTime || 0;
                for (let index = 0; index < video.buffered.length; index++) {{
                    if (video.buffered.start(index) <= position + 0.25 && video.buffered.end(index) >= position) {{
                        return video.buffered.end(index) - position;
                    }}
                }}
                return 0;
            }};
            const startWhenBuffered = () => {{
                if (playbackStarted || !canStart() || !window.PiratePlayerState.startupReady(video.duration, video.currentTime || 0, bufferedAhead())) return;
                playbackStarted = true;
                video.play().catch(() => {{ playbackStarted = false; }});
            }};
            const attachHls = (target, url) => {{
                if (hls) hls.destroy();
                if (video && restorePositionListener) video.removeEventListener('loadedmetadata',restorePositionListener);
                video = target;
                sourceReady = false;
                recoveryAttempts = 0;
                playbackStarted = false;
                streamHealthy = false;
                const source = new URL(url);
                const startPosition = Number(source.searchParams.get('seconds')) || 0;
                source.searchParams.set('seconds', '0');
                hls = new window.Hls({{
                    startPosition,
                    enableWorker: true,
                    startFragPrefetch: true,
                    fragLoadPolicy: {{
                        ...window.Hls.DefaultConfig.fragLoadPolicy,
                        default: {{
                            ...window.Hls.DefaultConfig.fragLoadPolicy.default,
                            maxTimeToFirstByteMs: 75000,
                        }},
                    }},
                    maxBufferLength: 60,
                    maxMaxBufferLength: 120,
                    backBufferLength: 30,
                    maxBufferHole: 0.5
                }});
                window.__pirateCinemaHls = hls;
                const restorePosition = () => {{
                    if (startPosition > 0 && Math.abs((video.currentTime || 0) - startPosition) > 1) {{
                        video.currentTime = startPosition;
                    }}
                }};
                restorePositionListener=restorePosition;
                target.addEventListener('loadedmetadata', restorePosition, {{ once: true }});
                hls.on(window.Hls.Events.FRAG_BUFFERED, startWhenBuffered);
                hls.on(window.Hls.Events.FRAG_LOADED, (_event, data) => {{
                    recoveryAttempts = 0;
                    if (!streamHealthy) {{
                        streamHealthy = true;
                        if ({playback_diagnostics}) {{
                            const time = data?.frag?.stats?.loading;
                            const elapsed = Number.isFinite(time?.start) && Number.isFinite(time?.first)
                                && time.first >= time.start ? time.first - time.start : null;
                            dioxus.send({{ kind: 'playback_diagnostics', phase: 'first_fragment_loaded',
                                first_byte_ms: elapsed }});
                        }}
                        dioxus.send({{ kind: 'healthy' }});
                    }}
                }});
                hls.on(window.Hls.Events.ERROR, (_event, data) => {{
                    if (!data.fatal) return;
                    if (recoveryAttempts++ < 3 && data.type === window.Hls.ErrorTypes.NETWORK_ERROR) {{
                        hls.startLoad(video.currentTime || -1);
                        return;
                    }}
                    if (recoveryAttempts <= 3 && data.type === window.Hls.ErrorTypes.MEDIA_ERROR) {{
                        hls.recoverMediaError();
                        return;
                    }}
                    dioxus.send({{ kind: 'error', message: data.details || data.type || 'Ошибка HLS' }});
                    showStatus('Не удалось загрузить поток', true);
                    if (failSwitch) failSwitch(new Error(data.details || 'Ошибка HLS'));
                }});
                hls.subtitleDisplay = true;
                hls.on(window.Hls.Events.SUBTITLE_TRACKS_UPDATED, (_event, data) => {{
                    subtitleTracks = data.subtitleTracks || [];
                    updateSubtitles();
                }});
                hls.loadSource(source.toString());
                hls.attachMedia(target);
            }};
            const art = new window.Artplayer({{
                container,
                url: container.dataset.hlsUrl,
                type: 'm3u8',
                title: container.dataset.title,
                theme: '#287cff',
                lang: 'ru',
                i18n: {{
                    ru: {{
                        'Play': 'Воспроизвести', 'Pause': 'Пауза', 'Replay': 'Повторить',
                        'Volume': 'Громкость', 'Mute': 'Без звука', 'Video Info': 'О видео', 'Close': 'Закрыть',
                        'Rate': 'Скорость', 'Default': 'По умолчанию', 'Normal': 'Обычная', 'Open': 'Открыть',
                        'Play Speed': 'Скорость', 'Aspect Ratio': 'Соотношение сторон',
                        'Fullscreen': 'Полный экран', 'Exit Fullscreen': 'Выйти из полного экрана',
                        'Web Fullscreen': {linux_fullscreen} ? 'Полный экран' : 'На всё окно',
                        'Exit Web Fullscreen': {linux_fullscreen} ? 'Выйти из полного экрана' : 'Выйти из режима окна',
                        'PIP Mode': 'Картинка в картинке', 'Exit PIP Mode': 'Выйти из PiP',
                        'Mini Player': 'Мини-плеер', 'Video Flip': 'Отразить видео',
                        'Horizontal': 'Горизонтально', 'Vertical': 'Вертикально', 'Reconnect': 'Переподключиться',
                        'Show Setting': 'Показать настройки', 'Hide Setting': 'Скрыть настройки', 'Screenshot': 'Снимок кадра',
                        'Switch Video': 'Сменить видео', 'Switch Subtitle': 'Сменить субтитры',
                        'Subtitle Offset': 'Смещение субтитров', 'Video Load Failed': 'Не удалось загрузить видео',
                        'PIP Not Supported': 'Режим PiP не поддерживается', 'Fullscreen Not Supported': 'Полный экран не поддерживается',
                        'Last Seen': 'Последняя позиция', 'Jump Play': 'Перейти к просмотру',
                        'AirPlay': 'AirPlay', 'AirPlay Not Available': 'AirPlay недоступен'
                    }}
                }},
                autoplay: false,
                fullscreen: !{linux_fullscreen},
                fullscreenWeb: true,
                pip: true,
                hotkey: true,
                setting: true,
                playbackRate: true,
                aspectRatio: true,
                customType: {{ m3u8: attachHls }}
            }});
            window.__pirateCinemaArt = art;
            // ArtPlayer's customType callback runs asynchronously after construction.
            video = art.template.$video;
            video.addEventListener('loadedmetadata', () => {{sourceReady=true;}});
            let subtitleTracks = [];
            let subtitleBlob = null;
            let localSubtitleTrack = null;
            const localSubtitle = document.createElement('input');
            localSubtitle.type='file'; localSubtitle.accept='.srt,.vtt';
            const clearLocalSubtitle = () => {{
                art.subtitle.show=false;
                if(localSubtitleTrack) localSubtitleTrack.remove();
                localSubtitleTrack=null;
                if (subtitleBlob) URL.revokeObjectURL(subtitleBlob);
                subtitleBlob=null;
            }};
            localSubtitle.addEventListener('change', async () => {{
                const file=localSubtitle.files?.[0];
                if (!file) return;
                if (file.size > 2 * 1024 * 1024 || !/\.(srt|vtt)$/i.test(file.name)) {{ art.notice.show='Нужен SRT/VTT размером до 2 МБ'; return; }}
                const fileId=currentFileId;
                const text=await file.text();
                if (fileId !== currentFileId) return;
                clearLocalSubtitle();
                if(hls) hls.subtitleTrack=-1;
                subtitleBlob=URL.createObjectURL(new Blob([window.PiratePlayerState.subtitleVtt(text)],{{type:'text/vtt'}}));
                // Native track avoids ArtPlayer's textTracks[0] assumption with HLS subtitles.
                localSubtitleTrack=document.createElement('track');
                localSubtitleTrack.kind='subtitles';
                localSubtitleTrack.label=file.name;
                localSubtitleTrack.src=subtitleBlob;
                video.append(localSubtitleTrack);
                localSubtitleTrack.track.mode='showing';
                art.notice.show=file.name;
                localSubtitle.value='';
            }});
            const subtitleSetting = {{
                name:'pc-subtitles',html:'Субтитры',selector:[{{html:'Отключены',value:-1}},{{html:'Локальный SRT/VTT…',value:-2}}],
                onSelect: item => {{
                    if(item.value===-2) {{localSubtitle.click();return 'Локальный файл';}}
                    clearLocalSubtitle();
                    if(hls) {{hls.subtitleDisplay=true;hls.subtitleTrack=item.value;}}
                    return item.html;
                }}
            }};
            art.setting.add(subtitleSetting);
            art.setting.add({{
                name:'pc-remote',html:'Веб-пульт',tooltip:'QR',
                selector:[{{html:'Показать QR-код',value:'open'}}],
                onSelect:item=>{{dioxus.send({{kind:'remote'}});return item.html;}}
            }});
            const updateSubtitles = () => art.setting.update({{...subtitleSetting,selector:[
                {{html:'Отключены',value:-1}},
                ...subtitleTracks.map((track,index) => ({{html:String(track.name || track.lang || `Дорожка ${{index+1}}`).replace(/[<>&"']/g,''),value:index}})),
                {{html:'Локальный SRT/VTT…',value:-2}}
            ]}});
            const saveProgress = () => {{
                if (!switching && sourceReady && art.duration > 0) dioxus.send({{ kind:'progress', file_id:currentFileId, position:art.currentTime || 0, duration:art.duration || 0 }});
            }};
            window.__pirateCinemaSave = saveProgress;
            window.__pirateCinemaSnapshot = () => switching || !sourceReady || art.duration <= 0 ? null : ({{hash:torrentHash,file_id:currentFileId,position:art.currentTime || 0,duration:art.duration || 0}});
            const status = document.createElement('div');
            status.className = 'pc-stream-status';
            status.setAttribute('role', 'status');
            const statusText = document.createElement('span');
            const retryButton = document.createElement('button');
            retryButton.textContent = 'Повторить';
            retryButton.type = 'button';
            retryButton.hidden = true;
            status.append(statusText, retryButton);
            art.template.$player.append(status);
            const showStatus = (text, retry = false) => {{ statusText.textContent=text; retryButton.hidden=!retry; status.hidden=!text; }};
            showStatus(canStart() ? 'Подготовка потока…' : 'Ожидание восстановления окна…');
            art.on('video:playing', () => showStatus(''));
            art.on('video:waiting', () => {{ retryPosition = art.currentTime || retryPosition; showStatus('Буферизация…'); }});
            art.on('video:pause', saveProgress);
            art.on('video:seeked', saveProgress);
            const samplePlayback = (phase) => {{
                if (!{playback_diagnostics} || !video || window.__pirateCinemaArt !== art) return;
                const quality = video.getVideoPlaybackQuality?.();
                const ranges = [];
                for (let i = 0; i < Math.min(video.buffered?.length || 0, 8); i++) {{
                    ranges.push([video.buffered.start(i), video.buffered.end(i)]);
                }}
                dioxus.send({{ kind: 'playback_diagnostics', phase, position: video.currentTime,
                    ready_state: video.readyState, paused: video.paused, ranges,
                    frames_total: quality?.totalVideoFrames, frames_dropped: quality?.droppedVideoFrames }});
            }};
            if ({playback_diagnostics}) {{
                for (const phase of ['seeking', 'seeked', 'waiting', 'stalled', 'playing']) {{
                    art.on('video:' + phase, () => samplePlayback(phase));
                }}
            }}

            art.on('video:play', () => {{ if (!canStart()) {{ art.pause(); showStatus('Ожидание восстановления окна…'); }} }});
            const onVisibility = () => {{
                saveProgress();
                if (canStart()) {{
                    if (pendingEnd && autoNext) {{ pendingEnd=false; dioxus.send({{kind:'ended',source_file_id:currentFileId,auto_next:autoNext}}); }}
                    else startWhenBuffered();
                }}
            }};
            const pixelSamples = [];
            let pixelCallback = null;
            const pixelVideo = art.template.$video;
            if ({test_pixel_order} && pixelVideo.requestVideoFrameCallback) {{
                const frameCanvas = document.createElement('canvas');
                frameCanvas.width = 108;
                frameCanvas.height = 42;
                const pixels = frameCanvas.getContext('2d', {{willReadFrequently:true}});
                const sampleFrame = (_, metadata) => {{
                    if (window.__pirateCinemaArt !== art) return;
                    try {{
                        pixels.drawImage(pixelVideo,0,0,108,42,0,0,108,42);
                        const data = pixels.getImageData(0,0,108,42).data;
                        const packed = new Uint8Array(567);
                        for (let i=0; i<4536; i++) {{
                            if (data[i*4+1] > 100) packed[i>>3] |= 1 << (i&7);
                        }}
                        if (pixelSamples.length < 240) pixelSamples.push([
                            metadata.mediaTime, metadata.presentedFrames,
                            btoa(String.fromCharCode(...packed))
                        ]);
                    }} catch (_) {{ return; }}
                    pixelCallback = pixelVideo.requestVideoFrameCallback(sampleFrame);
                }};
                pixelCallback = pixelVideo.requestVideoFrameCallback(sampleFrame);
            }}
            const seekSchedule = {test_seek_series} ? [60, 120, 180, 240] : [30];
            let seekIndex = 0;
            let testPlaybackStartedAt = null;
            if ({test_backward_seek}) {{
                art.on('video:timeupdate', () => {{
                    if (window.__pirateCinemaArt !== art || pixelVideo.paused || seekIndex >= seekSchedule.length) return;
                    testPlaybackStartedAt ??= performance.now();
                    const progress = {test_seek_series}
                        ? (performance.now() - testPlaybackStartedAt) / 1000 : art.currentTime;
                    if (progress < seekSchedule[seekIndex] || art.currentTime < 20) return;
                    seekIndex++;
                    samplePlayback('before_test_seek');
                    art.currentTime -= 20;
                    if ({test_fullscreen}) {{
                        setTimeout(() => {{
                            if (window.__pirateCinemaArt === art) art.fullscreenWeb = true;
                        }}, 3000);
                        setTimeout(() => {{
                            if (window.__pirateCinemaArt === art) art.fullscreenWeb = false;
                        }}, 6000);
                    }}

                }});
            }}
            document.addEventListener('visibilitychange', onVisibility);
            window.addEventListener('pc-visibility', onVisibility);
            const retryStream = () => {{
                if (switching) return;
                saveProgress();
                retryPosition = art.currentTime || retryPosition;
                const url = new URL(art.url || container.dataset.hlsUrl);
                url.searchParams.set('seconds', String(Math.floor(retryPosition)));
                art.pause();
                attachHls(art.template.$video, url.toString());
                showStatus('Переподключение…');
            }};
            retryButton.addEventListener('click', retryStream);
            const switchSource = url => new Promise((resolve,reject) => {{
                switching=true;
                art.pause();
                const ready=() => finish();
                const finish=error => {{
                    clearTimeout(timer);
                    video.removeEventListener('loadedmetadata',ready);
                    failSwitch=null;
                    switching=false;
                    if(error) reject(error); else resolve();
                }};
                const timer=setTimeout(() => finish(new Error('Поток не подготовлен за 40 секунд')),40000);
                failSwitch=finish;
                video.addEventListener('loadedmetadata',ready,{{once:true}});
                try {{ art.url=url; }} catch(error) {{ finish(error); }}
            }});
            const topbar = document.createElement('div');
            topbar.className = 'pc-player-topbar';
            const addSelect = (className, label) => {{
                const select = document.createElement('select');
                select.className = className;
                select.title = label;
                select.setAttribute('aria-label', label);
                topbar.append(select);
                return select;
            }};
            const parsedEpisodes = episodes.map((item, index) => {{
                const match = item.name.match(/\bS(\d{{1,2}})E(\d{{1,3}})\b/i);
                return {{ ...item, season: match ? Number(match[1]) : 1, episode: match ? Number(match[2]) : index + 1 }};
            }});
            let seasonSelect = null;
            let episodeSelect = null;
            let selectedSeason = parsedEpisodes.find(item => item.id === currentFileId)?.season ?? 1;
            let fillEpisodes = () => {{}};
            if (episodes.length > 1) {{
                const seasons = [...new Set(parsedEpisodes.map(item => item.season))];
                selectedSeason = parsedEpisodes.find(item => item.id === currentFileId)?.season ?? seasons[0];
                episodeSelect = addSelect('pc-episode', 'Выбор серии');
                fillEpisodes = () => {{
                    const choices = parsedEpisodes.filter(item => item.season === selectedSeason);
                    episodeSelect.replaceChildren(...choices.map(item => new Option(`Серия ${{item.episode}}`, String(item.id), false, item.id === currentFileId)));
                    if (!choices.some(item => item.id === currentFileId)) episodeSelect.value = String(choices[0]?.id ?? '');
                }};
                if (seasons.length > 1) {{
                    seasonSelect = addSelect('pc-season', 'Выбор сезона');
                    seasonSelect.replaceChildren(...seasons.map(season => new Option(`Сезон ${{season}}`, String(season), false, season === selectedSeason)));
                    topbar.insertBefore(seasonSelect, episodeSelect);
                    seasonSelect.addEventListener('change', () => {{ selectedSeason = Number(seasonSelect.value); fillEpisodes(); }});
                }}
                fillEpisodes();
                episodeSelect.addEventListener('change', () => {{
                    if (switching) {{ fillEpisodes(); return; }}
                    const fileId = Number(episodeSelect.value);
                    if (fileId !== currentFileId && canStart()) {{ saveProgress(); dioxus.send({{ kind: 'episode', file_id: fileId, source_file_id: currentFileId,auto_next:autoNext }}); }}
                }});
            }}
            const audioSelect = addSelect('pc-audio', 'Выбор озвучки');
            audioSelect.append(new Option('Озвучка…', ''));
            art.template.$player.append(topbar);
            const autoLabel = document.createElement('label');
            autoLabel.className='pc-auto-next';
            const autoCheck=document.createElement('input');
            autoCheck.type='checkbox'; autoCheck.checked=autoNext;
            autoLabel.append(autoCheck, ' Автопереход');
            if (episodes.length > 1) topbar.append(autoLabel);
            autoCheck.addEventListener('change', () => {{ autoNext=autoCheck.checked; dioxus.send({{kind:'auto_next',active:autoNext}}); }});
            const nextButton = document.createElement('button');
            nextButton.className = 'pc-next-episode';
            nextButton.type = 'button';
            nextButton.textContent = 'Следующая серия';
            nextButton.setAttribute('aria-label', 'Следующая серия');
            art.template.$player.append(nextButton);
            const updateNextButton = () => {{
                const duration = art.duration;
                const remaining = duration - art.currentTime;
                nextButton.style.display = !switching && nextEpisodeId !== null && Number.isFinite(duration) && duration > 0 && remaining > 0 && remaining <= 120 ? 'block' : 'none';
                if (nextEpisodeId !== null && window.PiratePlayerState.shouldPrepare(remaining, bufferedAhead(), canStart(), preparedFile === nextEpisodeId)) {{
                    preparedFile=nextEpisodeId;
                    const probe = new URL(container.dataset.probeUrl);
                    probe.searchParams.set('index', String(nextEpisodeId));
                    fetch(probe, {{signal:AbortSignal.timeout(4000)}}).catch(() => {{}});
                }}
            }};
            art.template.$video.addEventListener('timeupdate', updateNextButton);
            art.template.$video.addEventListener('durationchange', updateNextButton);
            nextButton.addEventListener('click', () => {{
                if (switching || !canStart() || nextEpisodeId === null) return;
                saveProgress();
                dioxus.send({{ kind: 'episode', file_id: nextEpisodeId, source_file_id: currentFileId, resume: false,auto_next:autoNext }});
            }});
            requestAnimationFrame(() => {{
                if (!canStart()) return;
                window.focus();
                container.scrollIntoView({{ block: 'start', behavior: 'smooth' }});
                container.tabIndex = -1;
                container.focus({{ preventScroll: true }});
            }});
            art.on({linux_fullscreen} ? 'fullscreenWeb' : 'fullscreen', active => dioxus.send({{ kind: 'fullscreen', active }}));
            art.on('video:ended', () => {{
                saveProgress();
                if (!switching && autoNext) {{
                    if (canStart()) dioxus.send({{ kind: 'ended', source_file_id: currentFileId,auto_next:autoNext }});
                    else pendingEnd=true;
                }}
            }});
            audioSelect.addEventListener('change', () => {{
                if (switching) return;
                saveProgress();
                const track = audioTracks.find(track => String(track.Index) === audioSelect.value);
                if (track && !restoringAudio) {{
                    audioPreference={{language:track.Language || '',title:track.Title || ''}};
                    dioxus.send({{kind:'audio_preference',...audioPreference}});
                }}
                selectedAudio=audioSelect.value;
                const restoringSavedAudio=restoringAudio;
                restoringAudio=false;
                const next = new URL(container.dataset.hlsUrl);
                next.searchParams.set('audio', audioSelect.value);
                const savedStart=Number(next.searchParams.get('seconds')) || 0;
                const audioPosition=restoringSavedAudio && !sourceReady ? savedStart : (art.currentTime || 0);
                next.searchParams.set('seconds', String(Math.floor(audioPosition)));
                switchSource(next.toString())
                    .catch(error => {{ if(window.__pirateCinemaArt !== art) return; showStatus(String(error),true); dioxus.send({{ kind: 'error', message: String(error) }}); }});
            }});
            const loadAudioTracks = async () => {{
                const probeUrl = container.dataset.probeUrl;
                for (let attempt = 0; attempt < 4; attempt++) {{
                    try {{
                        const response = await fetch(probeUrl, {{signal:AbortSignal.timeout(5000)}});
                        const info = response.ok ? await response.json() : null;
                        if (window.__pirateCinemaArt !== art || probeUrl !== container.dataset.probeUrl) return;
                        const tracks = (info?.Tracks || []).filter(track => String(track.Type).toLowerCase() === 'audio');
                        if (!tracks.length) throw new Error('audio tracks unavailable');
                        audioTracks=tracks.map((track,index) => ({{...track,Index:track.Index ?? index}}));
                        audioSelect.replaceChildren(...tracks.map((track, index) => new Option(
                            [track.Title, track.Language, track.Channels ? `${{track.Channels}} ch` : ''].filter(Boolean).join(' · ') || `Дорожка ${{index + 1}}`,
                            String(track.Index ?? index)
                        )));
                        const preferred=window.PiratePlayerState.preferredTrack(audioTracks,audioPreference);
                        if (preferred >= 0) {{
                            audioSelect.value=String(audioTracks[preferred].Index);
                            if (selectedAudio !== audioSelect.value && !switching) {{ restoringAudio=true; audioSelect.dispatchEvent(new Event('change')); }}
                        }}
                        return;
                    }} catch (_) {{
                        if (attempt < 3) await new Promise(resolve => setTimeout(resolve, 2000));
                    }}
                }}
                if (window.__pirateCinemaArt !== art || probeUrl !== container.dataset.probeUrl) return;
                audioSelect.replaceChildren(new Option('Озвучка недоступна', ''));
                audioSelect.disabled = true;
            }};
            window.__pirateCinemaSwitch = async (fileId, followingId) => {{
                switching = true;
                pendingEnd=false;
                clearLocalSubtitle();
                subtitleTracks=[];
                updateSubtitles();
                selectedAudio=null;
                retryPosition=0;
                preparedFile=null;
                currentFileId = fileId;
                nextEpisodeId = followingId;
                nextButton.style.display = 'none';
                const current = parsedEpisodes.find(item => item.id === fileId);
                if (current && episodeSelect) {{
                    selectedSeason = current.season;
                    if (seasonSelect) seasonSelect.value = String(selectedSeason);
                    fillEpisodes();
                }}
                audioSelect.disabled = false;
                audioSelect.replaceChildren(new Option('Озвучка…', ''));
                try {{
                    await switchSource(container.dataset.hlsUrl);
                    void loadAudioTracks();
                }} catch (error) {{
                    if(window.__pirateCinemaArt !== art) return;
                    showStatus(String(error),true);
                    dioxus.send({{ kind: 'error', message: String(error) }});
                }} finally {{
                    switching = false;
                }}
            }};
            void loadAudioTracks();
            const dispose = () => {{
                if (pixelCallback !== null) pixelVideo.cancelVideoFrameCallback(pixelCallback);
                if ({linux_fullscreen} && window.__pirateCinemaArt === art && art.fullscreenWeb) art.fullscreenWeb = false;
                document.removeEventListener('visibilitychange',onVisibility);
                window.removeEventListener('pc-visibility',onVisibility);
                clearLocalSubtitle();
                if(failSwitch) failSwitch(new Error('Плеер закрыт'));
            }};
            window.__pirateCinemaDispose=dispose;
            while (document.contains(container) && window.__pirateCinemaArt === art) {{
                await new Promise(resolve => setTimeout(resolve, 5000));
                fetch(container.dataset.heartbeatUrl, {{signal:AbortSignal.timeout(4000)}}).then(async response => {{
                    if (!response.ok || status.hidden || !retryButton.hidden) return;
                    const state=await response.json();
                    if ((state.active_peers ?? state.ActivePeers) === 0) showStatus('Поиск пиров…');
                }}).catch(() => {{}});
                saveProgress();
                samplePlayback('sample');
                if (pixelSamples.length) dioxus.send({{kind:'playback_diagnostics',phase:'pixels',frames:pixelSamples.splice(0)}});
            }}
            dispose();
            if (window.__pirateCinemaArt === art) {{
                window.__pirateCinemaArt = null;
                window.__pirateCinemaSwitch = null;
                window.__pirateCinemaTorrent = null;
                window.__pirateCinemaContainer = null;
                window.__pirateCinemaSave = null;
                window.__pirateCinemaSnapshot = null;
                window.__pirateCinemaDispose = null;
                if (window.__pirateCinemaHls === hls) window.__pirateCinemaHls = null;
                if (hls) hls.destroy();
                art.destroy();
            }}
            "#,
            hls_js = HLS_JS,
            artplayer_js = ARTPLAYER_JS,
            episodes = episodes,
            next_episode_id = next_episode_id,
            torrent_hash = torrent_hash,
            current_file_id = current_file_id,
            player_state_js = PLAYER_STATE_JS,
            audio_preference = audio_preference,
            auto_next = auto_next,
            linux_fullscreen = cfg!(target_os = "linux"),
            playback_diagnostics = cfg!(target_os = "linux")
                && std::env::var_os("PIRATE_CINEMA_TEST_EVENTS").is_some(),
            test_backward_seek = cfg!(target_os = "linux")
                && std::env::var_os("PIRATE_CINEMA_TEST_EVENTS").is_some()
                && std::env::var("PIRATE_CINEMA_TEST_BACKWARD_SEEK").as_deref() == Ok("1"),
            test_fullscreen = std::env::var("PIRATE_CINEMA_TEST_FULLSCREEN").as_deref() == Ok("1"),
            test_seek_series =
                std::env::var("PIRATE_CINEMA_TEST_SEEK_SERIES").as_deref() == Ok("1"),
            test_pixel_order = cfg!(target_os = "linux")
                && std::env::var_os("PIRATE_CINEMA_TEST_EVENTS").is_some()
                && std::env::var("PIRATE_CINEMA_TEST_PIXEL_ORDER").as_deref() == Ok("1")
        );
        let player_window = desktop.clone();
        spawn(async move {
            let mut eval = document::eval(&script);
            while let Ok(value) = eval.recv::<serde_json::Value>().await {
                let Some(current_playback) = web_player.read().clone() else {
                    break;
                };
                if current_playback.torrent.hash != playback.torrent.hash {
                    break;
                }
                let playback = current_playback;
                if value.get("kind").and_then(|item| item.as_str()) == Some("remote") {
                    match remote_control::start() {
                        Ok(info) => remote_modal.set(Some(info)),
                        Err(error) => server.write().error = error,
                    }
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("audio_preference") {
                    if let Ok(path) = history_path() {
                        if let Ok(history) = HistoryStore::open(&path) {
                            let _ = history.save_web_audio_preference(
                                &playback.torrent.hash,
                                value
                                    .get("language")
                                    .and_then(|item| item.as_str())
                                    .unwrap_or(""),
                                value
                                    .get("title")
                                    .and_then(|item| item.as_str())
                                    .unwrap_or(""),
                            );
                        }
                    }
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("auto_next") {
                    if let Ok(path) = history_path() {
                        if let Ok(history) = HistoryStore::open(&path) {
                            if let Ok(mut preferences) =
                                history.playback_preferences(&playback.torrent.hash)
                            {
                                preferences.auto_next = value
                                    .get("active")
                                    .and_then(|item| item.as_bool())
                                    .unwrap_or(false);
                                let _ = history.save_playback_preferences(
                                    &playback.torrent.hash,
                                    &preferences,
                                );
                            }
                        }
                    }
                    continue;
                }
                if matches!(
                    value.get("kind").and_then(|item| item.as_str()),
                    Some("episode" | "ended")
                ) && (busy()
                    || value.get("source_file_id").and_then(|item| item.as_i64())
                        != Some(playback.file.id))
                {
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("playback_diagnostics")
                {
                    #[cfg(target_os = "linux")]
                    linux_diagnostics::event("playback_timing", value);
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("fullscreen") {
                    let active = value
                        .get("active")
                        .and_then(|item| item.as_bool())
                        .unwrap_or(false);
                    player_window.set_fullscreen(active);
                    #[cfg(target_os = "linux")]
                    linux_diagnostics::event(
                        "fullscreen_request",
                        serde_json::json!({"active": active}),
                    );
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("error") {
                    let message = value
                        .get("message")
                        .and_then(|item| item.as_str())
                        .unwrap_or("Неизвестная ошибка HLS");
                    server.write().error = format!("Встроенный HLS-плеер: {message}");
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("healthy") {
                    if server.read().error.starts_with("Встроенный HLS-плеер:") {
                        server.write().error.clear();
                    }
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("episode") {
                    if let Some(file) = value
                        .get("file_id")
                        .and_then(|item| item.as_i64())
                        .and_then(|id| playback.queue.iter().find(|file| file.id == id))
                        .cloned()
                    {
                        launch_playback(
                            PendingPlayback {
                                torrent: playback.torrent.clone(),
                                file,
                                resume: value
                                    .get("resume")
                                    .and_then(|item| item.as_bool())
                                    .unwrap_or(true),
                                queue: playback.queue.clone(),
                                auto_next: value
                                    .get("auto_next")
                                    .and_then(|item| item.as_bool())
                                    .unwrap_or(playback.auto_next),
                            },
                            endpoint(),
                            busy,
                            web_player,
                            server,
                        );
                    }
                    continue;
                }
                if value.get("kind").and_then(|item| item.as_str()) == Some("ended") {
                    if value
                        .get("auto_next")
                        .and_then(|item| item.as_bool())
                        .unwrap_or(playback.auto_next)
                    {
                        if let Some(file) = playback
                            .queue
                            .iter()
                            .position(|file| file.id == playback.file.id)
                            .and_then(|position| playback.queue.get(position + 1))
                            .cloned()
                        {
                            launch_playback(
                                PendingPlayback {
                                    torrent: playback.torrent.clone(),
                                    file,
                                    resume: true,
                                    queue: playback.queue.clone(),
                                    auto_next: true,
                                },
                                endpoint(),
                                busy,
                                web_player,
                                server,
                            );
                        }
                    }
                    continue;
                }
                if value.get("file_id").and_then(|item| item.as_i64()) != Some(playback.file.id) {
                    continue;
                }
                let position = value
                    .get("position")
                    .and_then(|item| item.as_f64())
                    .unwrap_or(0.0);
                let duration = value
                    .get("duration")
                    .and_then(|item| item.as_f64())
                    .unwrap_or(0.0);
                if let Ok(path) = history_path() {
                    if let Ok(history) = HistoryStore::open(&path) {
                        let _ = history.save_progress(
                            &playback.torrent.hash,
                            playback.file.id,
                            position as i64,
                            duration as i64,
                        );
                    }
                }
            }
        });
    });

    use_future(move || async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Ok(Ok(update)) = tokio::task::spawn_blocking(|| check_rust_update(VERSION)).await {
            startup_update.set(update);
        }
    });

    use_future(move || async move {
        for _ in 0..20 {
            if !server.read().version.is_empty() {
                break;
            }
            refresh_server(endpoint(), busy, server, cards, recent);
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });

    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if busy() || ENGINE_STARTING.load(Ordering::Acquire) {
                continue;
            }
            let url = endpoint();
            let target = url.clone();
            let generation = ENGINE_GENERATION.load(Ordering::Acquire);
            let result =
                tokio::task::spawn_blocking(move || desktop_engine::health_version(&target)).await;
            // Discard a health result that raced with a restart or endpoint change.
            if endpoint() == url && !busy() && !ENGINE_STARTING.load(Ordering::Acquire) {
                let mut next = server.peek().clone();
                next.apply_health(
                    result.unwrap_or_else(|error| Err(error.to_string())),
                    generation,
                    ENGINE_GENERATION.load(Ordering::Acquire),
                );
                if next != *server.peek() {
                    server.set(next);
                }
            }
        }
    });

    use_future(move || async move {
        for _ in 0..20 {
            let missing = missing_metadata_torrents(&cards());
            if !missing.is_empty() {
                let request_endpoint = endpoint();
                let _ = tokio::task::spawn_blocking(move || {
                    sync_library_metadata(&request_endpoint, &missing, None)
                })
                .await;
                cards.set(load_library_cards(&server.read().torrents).unwrap_or_default());
                return;
            }
            if !server.read().version.is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });

    use_future(move || async move {
        if let Some(magnet) = STARTUP_MAGNET.get().cloned() {
            let title = pirate_cinema_core::magnet_title(&magnet);
            busy.set(true);
            let endpoint_value = endpoint();
            spawn(async move {
                let request_endpoint = endpoint_value.clone();
                let request_title = title.clone();
                let added = tokio::task::spawn_blocking(move || {
                    add_magnet(&request_endpoint, &magnet, &request_title)
                })
                .await;
                match added {
                    Ok(Ok(added)) => open_torrent(
                        Torrent {
                            title,
                            hash: added.hash,
                        },
                        endpoint_value,
                        page,
                        busy,
                        selected,
                        files,
                        server,
                    ),
                    Ok(Err(error)) => {
                        server.write().error = error;
                        busy.set(false);
                    }
                    Err(error) => {
                        server.write().error = error.to_string();
                        busy.set(false);
                    }
                }
            });
        }
    });

    let open_saved = move |torrent: Torrent| {
        open_torrent(torrent, endpoint(), page, busy, selected, files, server);
    };
    let mut add_result = move |(item, open): (SearchResult, bool)| {
        let existing = {
            let state = server.read();
            state
                .torrents
                .iter()
                .find(|torrent| torrent.hash.eq_ignore_ascii_case(&item.hash))
                .cloned()
        };
        if let Some(existing) = existing {
            if open {
                open_torrent(existing, endpoint(), page, busy, selected, files, server);
            } else {
                add_already_exists.set(Some(true));
            }
        } else if server.read().torrents.iter().any(|torrent| {
            !torrent.hash.eq_ignore_ascii_case(&item.hash)
                && metadata::same_release(&torrent.title, &item.title)
        }) {
            pending_duplicate.set(Some((item, open)));
        } else {
            add_search_result(
                item,
                open,
                endpoint(),
                page,
                busy,
                selected,
                files,
                server,
                cards,
                recent,
                add_already_exists,
            );
        }
    };

    let mut run_search = move || {
        let value = query.read().trim().to_owned();
        if value.len() < 2 {
            return;
        }
        if value.to_ascii_lowercase().starts_with("magnet:?") {
            let Some(hash) = magnet_info_hash(&value) else {
                server.write().error = "Magnet-ссылка не содержит корректный BTIH".into();
                return;
            };
            add_result((
                SearchResult {
                    title: magnet_title(&value),
                    magnet: value,
                    hash,
                    size: String::new(),
                    seeders: 0,
                    source: "Magnet".into(),
                    tracker: String::new(),
                },
                true,
            ));
        } else {
            start_search(
                value,
                page,
                busy,
                results,
                search_metadata,
                search_poster,
                server,
            );
        }
    };

    let play_file = move |(file, resume, auto_next): (VideoFile, bool, bool)| {
        let Some(torrent) = selected.read().clone() else {
            return;
        };
        if web_player.read().as_ref().is_some_and(|playback| {
            playback.torrent.hash == torrent.hash && playback.file.id == file.id
        }) {
            return_page.set(page());
            page.set(Page::Player);
            return;
        }
        #[cfg(target_os = "linux")]
        linux_diagnostics::event("playback_watch", serde_json::json!({ "resume": resume }));
        let queue = files
            .read()
            .iter()
            .map(|item| item.file.clone())
            .collect::<Vec<_>>();
        if web_player.read().is_none() {
            launch_playback(
                PendingPlayback {
                    torrent,
                    file,
                    resume,
                    queue,
                    auto_next,
                },
                endpoint(),
                busy,
                web_player,
                server,
            );
        } else {
            pending_playback.set(Some(PendingPlayback {
                torrent,
                file,
                resume,
                queue,
                auto_next,
            }));
        }
    };

    let save_video = move |(hash, file): (String, VideoFile)| {
        if saving_video() {
            return;
        }
        saving_video.set(true);
        save_status.set(String::new());
        let locale = language();
        let parent = dioxus::desktop::window().window.clone();
        spawn(async move {
            let name = file.name.rsplit(['/', '\\']).next().unwrap_or("video");
            let name = name.replace([':', '*', '?', '"', '<', '>', '|'], "_");
            if let Some(destination) = rfd::AsyncFileDialog::new()
                .set_parent(parent.as_ref())
                .set_title(locale.pick("Сохранить видео", "Save video"))
                .set_file_name(name)
                .save_file()
                .await
            {
                save_status.set(locale.pick("Сохранение видео…", "Saving video…").into());
                let path = destination.path().to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    desktop_engine::save_video_file(&hash, &file, &path)
                })
                .await;
                let message = match result {
                    Ok(Ok(())) => locale.pick("Видео сохранено", "Video saved").to_owned(),
                    Ok(Err(error)) => format!(
                        "{}: {error}",
                        locale.pick("Не удалось сохранить видео", "Could not save video")
                    ),
                    Err(error) => error.to_string(),
                };
                save_status.set(message);
            }
            saving_video.set(false);
        });
    };

    let toggle_collection = move |(torrent, list, included): (Torrent, CollectionList, bool)| {
        let result = history_path()
            .and_then(|path| HistoryStore::open(&path).map_err(|error| error.to_string()))
            .and_then(|history| {
                history
                    .set_collection(&torrent.hash, list, included)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => cards.set(load_library_cards(&server.read().torrents).unwrap_or_default()),
            Err(error) => server.write().error = error,
        }
    };

    let resume_continue = move |item: ContinueItem| {
        let endpoint_value = endpoint();
        let torrent = item.torrent.clone();
        let no_files = language()
            .pick(
                "В этой раздаче нет видеофайлов",
                "This release has no video files",
            )
            .to_owned();
        let auto_next = history_path()
            .ok()
            .and_then(|path| HistoryStore::open(&path).ok())
            .and_then(|history| history.playback_preferences(&torrent.hash).ok())
            .is_some_and(|preferences| preferences.auto_next);
        busy.set(true);
        spawn(async move {
            let hash = torrent.hash.clone();
            let result =
                tokio::task::spawn_blocking(move || torrent_video_files(&endpoint_value, &hash))
                    .await;
            match result {
                Ok(Ok(found)) => {
                    let playable = load_file_history(&torrent.hash, found);
                    let selected_file = playable
                        .iter()
                        .find(|file| file.file.id == item.file_index)
                        .cloned()
                        .or_else(|| playable.first().cloned());
                    if let Some(file) = selected_file {
                        let queue = playable.iter().map(|item| item.file.clone()).collect();
                        launch_playback(
                            PendingPlayback {
                                torrent,
                                file: file.file,
                                resume: true,
                                queue,
                                auto_next,
                            },
                            endpoint(),
                            busy,
                            web_player,
                            server,
                        );
                    } else {
                        server.write().error = no_files;
                        busy.set(false);
                    }
                }
                Ok(Err(error)) => {
                    server.write().error = error;
                    busy.set(false);
                }
                Err(error) => {
                    server.write().error = error.to_string();
                    busy.set(false);
                }
            }
        });
    };

    let update_media_type = move |kind: String| {
        let Some(torrent) = selected.read().clone() else {
            return;
        };
        let result = history_path()
            .and_then(|path| HistoryStore::open(&path).map_err(|error| error.to_string()))
            .and_then(|history| {
                history
                    .set_media_type(&torrent.hash, &kind)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => cards.set(load_library_cards(&server.read().torrents).unwrap_or_default()),
            Err(error) => server.write().error = error,
        }
    };

    let update_title = move |title: String| {
        let Some(torrent) = selected.read().clone() else {
            return;
        };
        let result = history_path()
            .and_then(|path| HistoryStore::open(&path).map_err(|error| error.to_string()))
            .and_then(|history| {
                history
                    .set_title(&torrent.hash, &title)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => cards.set(load_library_cards(&server.read().torrents).unwrap_or_default()),
            Err(error) => server.write().error = error,
        }
    };

    let refresh_selected_metadata = move |_| {
        let Some(torrent) = selected.read().clone() else {
            return;
        };
        busy.set(true);
        metadata_status.set("Обновляем описание и постер…".into());
        let endpoint_value = endpoint();
        spawn(async move {
            let torrent_for_request = torrent.clone();
            let result = tokio::task::spawn_blocking(move || {
                sync_library_metadata(&endpoint_value, &[torrent_for_request], None)
            })
            .await;
            match result {
                Ok(Ok((updated, failed, _))) => {
                    cards.set(load_library_cards(&server.read().torrents).unwrap_or_default());
                    metadata_status.set(format!(
                        "Карточка обновлена: {updated}, без результата: {failed}"
                    ));
                }
                Ok(Err(error)) => metadata_status.set(error),
                Err(error) => metadata_status.set(error.to_string()),
            }
            busy.set(false);
        });
    };

    let remove_saved = move |_| {
        let Some(torrent) = selected.read().clone() else {
            return;
        };
        let endpoint_value = endpoint();
        busy.set(true);
        spawn(async move {
            let result =
                tokio::task::spawn_blocking(move || remove_torrent(&endpoint_value, &torrent.hash))
                    .await;
            match result {
                Ok(Ok(())) => {
                    selected.set(None);
                    files.set(Vec::new());
                    page.set(Page::Library);
                    refresh_server(endpoint(), busy, server, cards, recent);
                }
                Ok(Err(error)) => {
                    server.write().error = error;
                    busy.set(false);
                }
                Err(error) => {
                    server.write().error = error.to_string();
                    busy.set(false);
                }
            }
        });
    };

    let sync_metadata = move |_| {
        if busy() {
            return;
        }
        let torrents = server.read().torrents.clone();
        let endpoint_value = endpoint();
        busy.set(true);
        metadata_status.set(format!("Обновляем карточки: 0/{}", torrents.len()));
        spawn(async move {
            let total = torrents.len();
            let progress = Arc::new(AtomicUsize::new(0));
            let worker_progress = progress.clone();
            let mut task = tokio::task::spawn_blocking(move || {
                sync_library_metadata(&endpoint_value, &torrents, Some(&worker_progress))
            });
            let result = loop {
                tokio::select! {
                    result = &mut task => break result,
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {
                        metadata_status.set(format!("Обновляем карточки: {}/{total}", progress.load(Ordering::Relaxed)));
                    }
                }
            };
            match result {
                Ok(Ok((updated, failed, refreshed))) => {
                    cards.set(refreshed);
                    metadata_status.set(format!(
                        "Карточки обновлены: {updated}, без результата: {failed}"
                    ));
                }
                Ok(Err(error)) => metadata_status.set(error),
                Err(error) => metadata_status.set(error.to_string()),
            }
            busy.set(false);
        });
    };

    let engine_online = !server.read().version.is_empty();
    let engine_version = server.read().version.clone();
    let engine_label = if engine_online {
        engine_version
    } else {
        language()
            .pick("Движок недоступен", "Engine offline")
            .to_owned()
    };
    let favorite_count = cards.read().iter().filter(|card| card.favorite).count();
    let watch_later_count = cards.read().iter().filter(|card| card.watch_later).count();
    let history_count = recent.read().len();
    let can_go_back = matches!(
        page(),
        Page::Detail
            | Page::Player
            | Page::Settings
            | Page::Favorites
            | Page::WatchLater
            | Page::History
            | Page::Rutube
    );
    let detail_torrent = selected();
    let detail_card = detail_torrent.as_ref().and_then(|torrent| {
        cards
            .read()
            .iter()
            .find(|card| card.torrent.hash == torrent.hash)
            .cloned()
    });
    let detail_metadata = detail_card.as_ref().and_then(|card| card.metadata.clone());
    let detail_media_type = detail_card
        .as_ref()
        .and_then(|card| card.media_type.clone());
    let detail_poster = detail_card
        .as_ref()
        .map(|card| app_ui::card_cover(card, cover_mode()));
    let detail_favorite = detail_card.as_ref().is_some_and(|card| card.favorite);
    let detail_watch_later = detail_card.as_ref().is_some_and(|card| card.watch_later);

    let view = rsx! {
        style { {CSS} }
        document::Title { "Pirate Cinema {VERSION}" }
        if startup_preview() {
            div { class: "startup-preview", role: "status", "aria-label": "Pirate Cinema запускается",
                div { class: "startup-preview-content",
                    img { src: "{brand_icon}", alt: "" }
                    strong { "Pirate Cinema" }
                    span { {language().pick("Локальная медиатека", "Local media library")} }
                }
            }
        }
        if let Some(info) = remote_modal() {
            div { class: "remote-overlay", role: "dialog", "aria-modal": "true", "aria-label": language().pick("Веб-пульт", "Web remote"),
                section { class: "remote-card",
                    h2 { {language().pick("Веб пул", "Web remote")} }
                    img { src: "{info.qr_data_uri}", alt: language().pick("QR-код веб-пульта", "Web remote QR code") }
                    p { {language().pick("Отсканируйте QR-код телефоном в той же Wi-Fi сети.", "Scan the QR code with a phone on the same Wi-Fi network.")} }
                    if cfg!(target_os = "linux") {
                        p { {language().pick("Открывайте пульт только в доверенной сети Wi-Fi. Ссылка даёт доступ к управлению, соединение по HTTP не шифруется.", "Use the remote only on trusted Wi-Fi. The link allows control and the HTTP connection is unencrypted.")} }
                    }
                    input { readonly: true, value: "{info.url}" }
                    div { class: "remote-actions",
                        button { class: "secondary", onclick: move |_| remote_modal.set(None), {language().pick("Закрыть", "Close")} }
                        button { class: "secondary", onclick: move |_| { remote_control::stop(); remote_modal.set(None); }, {language().pick("Выключить пульт", "Stop remote")} }
                        if cfg!(target_os = "linux") {
                            button { class: "secondary", onclick: move |_| {
                                #[cfg(target_os = "linux")]
                                {
                                    if let Err(error) = remote_control::revoke_pairing() {
                                        server.write().error = error;
                                    }
                                    remote_modal.set(None);
                                }
                            }, {language().pick("Выключить и отозвать ссылку", "Stop and revoke link")} }
                        }
                    }
                }
            }
        }
        if !onboarding() {
            Welcome { on_complete: move |preferences: Preferences| {
                language.set(preferences.language);
                let result = settings_path().and_then(|path| settings::save_preferences(&path, &preferences));
                match result {
                    Ok(()) => { onboarding.set(true); refresh_server(endpoint(), busy, server, cards, recent); }
                    Err(error) => server.write().error = error,
                }
            } }
        } else {
            div { class: "app-shell",
                aside { class: "app-rail",
                    button {
                        class: "rail-brand",
                        title: "Pirate Cinema",
                        onclick: move |_| page.set(Page::Home),
                        img { class: "rail-brand-mark", src: "{brand_icon}", alt: "" }
                        div { class: "rail-brand-copy",
                            strong { "Pirate Cinema" }
                            small { {language().pick("Личный кинотеатр", "Private cinema")} }
                        }
                    }
                    nav { class: "rail-nav", "aria-label": language().pick("Основная навигация", "Primary navigation"),
                        NavButton {
                            label: language().pick("Главная", "Home").to_string(),
                            icon: "home",
                            active: page() == Page::Home,
                            count: None,
                            onclick: move |_| page.set(Page::Home),
                        }
                        NavButton {
                            label: language().pick("Поиск", "Search").to_string(),
                            icon: "search",
                            active: page() == Page::Search,
                            count: None,
                            onclick: move |_| page.set(Page::Search),
                        }
                        NavButton {
                            label: language().pick("Медиатека", "Library").to_string(),
                            icon: "library",
                            active: page() == Page::Library,
                            count: Some(cards.read().len()).filter(|count| *count > 0),
                            onclick: move |_| page.set(Page::Library),
                        }
                        div { class: "rail-divider" }
                        NavButton {
                            label: language().pick("Избранное", "Favorites").to_string(),
                            icon: "heart",
                            active: page() == Page::Favorites,
                            count: Some(favorite_count).filter(|count| *count > 0),
                            onclick: move |_| page.set(Page::Favorites),
                        }
                        NavButton {
                            label: language().pick("Смотреть позже", "Watch later").to_string(),
                            icon: "clock",
                            active: page() == Page::WatchLater,
                            count: Some(watch_later_count).filter(|count| *count > 0),
                            onclick: move |_| page.set(Page::WatchLater),
                        }
                        NavButton {
                            label: language().pick("История", "History").to_string(),
                            icon: "history",
                            active: page() == Page::History,
                            count: Some(history_count).filter(|count| *count > 0),
                            onclick: move |_| page.set(Page::History),
                        }
                        if cfg!(feature = "rutube-prototype") {
                            NavButton {
                                label: "Rutube".to_string(),
                                icon: "external",
                                active: page() == Page::Rutube,
                                count: None,
                                onclick: move |_| {
                                    document::eval("window.__pirateCinemaRutubeActive=true; window.__pirateCinemaArt?.pause();");
                                    page.set(Page::Rutube);
                                },
                            }
                        }
                    }
                    div { class: "rail-bottom",
                        div { class: if engine_online { "rail-engine" } else { "rail-engine offline" },
                            span { class: "rail-engine-dot" }
                            span { class: "engine-copy", "{engine_label}" }
                        }
                        NavButton {
                            label: language().pick("Настройки", "Settings").to_string(),
                            icon: "settings",
                            active: page() == Page::Settings,
                            count: None,
                            onclick: move |_| page.set(Page::Settings),
                        }
                        div { class: "rail-version", "Pirate Cinema · v{VERSION}" }
                    }
                }
                div { class: "app-workspace",
                    header { class: "app-topbar",
                        button {
                            class: "icon-button subtle topbar-back",
                            style: if can_go_back { "" } else { "visibility:hidden;pointer-events:none;" },
                            disabled: !can_go_back,
                            title: language().pick("Назад", "Back"),
                            "aria-label": language().pick("Назад", "Back"),
                            onclick: move |_| match page() {
                                Page::Player => page.set(return_page()),
                                Page::Detail => page.set(Page::Library),
                                _ => page.set(Page::Home),
                            },
                            Icon { name: "arrow-left", size: 18 }
                        }
                        form {
                            class: "topbar-search",
                            onsubmit: move |event| {
                                event.prevent_default();
                                run_search();
                            },
                            Icon { name: "search", size: 18 }
                            input {
                                id: "pc-global-search",
                                value: "{query}",
                                placeholder: language().pick("Найти фильм, сериал или вставить magnet-ссылку", "Find a film, series, or paste a magnet link"),
                                "aria-label": language().pick("Поиск по раздачам", "Search releases"),
                                oninput: move |event| query.set(event.value()),
                            }
                            span { class: "search-shortcut", "Enter" }
                            button {
                                r#type: "submit",
                                class: "search-submit",
                                disabled: busy(),
                                if busy() { {language().pick("Ищем…", "Searching…")} } else { {language().pick("Найти", "Find")} }
                            }
                        }
                        div { class: "topbar-actions",
                            div { class: if engine_online { "engine-pill" } else { "engine-pill offline" },
                                span { class: "engine-dot" }
                                span { class: "engine-copy", "{engine_label}" }
                            }
                            button {
                                class: "icon-button",
                                title: language().pick("Обновить описания и постеры", "Refresh metadata"),
                                "aria-label": language().pick("Обновить описания и постеры", "Refresh metadata"),
                                disabled: busy(),
                                onclick: sync_metadata,
                                Icon { name: "refresh", size: 18 }
                            }
                            button {
                                class: if page() == Page::Settings { "icon-button active" } else { "icon-button" },
                                title: language().pick("Настройки", "Settings"),
                                "aria-label": language().pick("Настройки", "Settings"),
                                onclick: move |_| page.set(if page() == Page::Settings { Page::Home } else { Page::Settings }),
                                Icon { name: "settings", size: 18 }
                            }
                        }
                    }
                    main { class: "app-content",
                        if strict_dht_unavailable() {
                            div { class: "app-notice", role: "status",
                                {language().pick("Строгий SOCKS5: последняя попытка DHT не удалась. Если указаны трекеры, используются только через выбранный прокси; прямых подключений нет.", "Strict SOCKS5: the last DHT attempt failed. Configured trackers are used only through the selected proxy; no direct fallback.")}
                            }
                        }
                        if !save_status.read().is_empty() {
                            div { class: "app-notice", role: "status",
                                span { "{save_status.read()}" }
                                if !saving_video() {
                                    button { class: "button ghost small", onclick: move |_| save_status.set(String::new()), {language().pick("Закрыть", "Dismiss")} }
                                }
                            }
                        }
                        if let Some(already_exists) = add_already_exists() {
                            div { class: "app-notice", role: "status",
                                span {
                                    if already_exists {
                                        {language().pick("Эта раздача уже сохранена в медиатеке", "This release is already in your library")}
                                    } else {
                                        {language().pick("Раздача добавлена в медиатеку", "Release added to your library")}
                                    }
                                }
                                button {
                                    class: "button ghost small",
                                    onclick: move |_| add_already_exists.set(None),
                                    {language().pick("Закрыть", "Dismiss")}
                                }
                            }
                        }
                        if !server.read().error.is_empty() {
                            div { class: "app-notice error", role: "alert",
                                span { "{server.read().error}" }
                                button {
                                    class: "button ghost small",
                                    onclick: move |_| server.write().error.clear(),
                                    Icon { name: "x", size: 14 }
                                    {language().pick("Закрыть", "Dismiss")}
                                }
                            }
                        }
                        if let Some(error) = STARTUP_MIGRATION_ERROR.get() {
                            div { class: "app-notice error", role: "alert", "{error}" }
                        }
                        if let Some(update) = startup_update() {
                            div { class: "app-notice",
                                span { {language().pick("Доступна новая версия Pirate Cinema", "A new Pirate Cinema version is available")} " {update.version}." }
                                button {
                                    class: "button secondary small",
                                    onclick: move |_| page.set(Page::Settings),
                                    {language().pick("Открыть настройки", "Open settings")}
                                }
                            }
                        }
                        if let Some((item, open)) = pending_duplicate() {
                            div { class: "app-notice",
                                span { {language().pick("В медиатеке уже есть другой релиз с этим названием. Добавить его всё равно?", "The library already contains another release with this title. Add it anyway?")} }
                                div { class: "notice-actions",
                                    button {
                                        class: "button primary small",
                                        onclick: {
                                            let item = item.clone();
                                            move |_| {
                                                pending_duplicate.set(None);
                                                add_search_result(item.clone(), open, endpoint(), page, busy, selected, files, server, cards, recent, add_already_exists);
                                            }
                                        },
                                        {language().pick("Добавить", "Add")}
                                    }
                                    button {
                                        class: "button ghost small",
                                        onclick: move |_| pending_duplicate.set(None),
                                        {language().pick("Отмена", "Cancel")}
                                    }
                                }
                            }
                        }
                        if let Some(request) = pending_playback() {
                            div { class: "app-notice",
                                span { {language().pick("Плеер уже воспроизводит другой файл. Заменить его?", "The player is already playing another file. Replace it?")} }
                                div { class: "notice-actions",
                                    button {
                                        class: "button primary small",
                                        onclick: {
                                            let request = request.clone();
                                            move |_| {
                                                pending_playback.set(None);
                                                launch_playback(request.clone(), endpoint(), busy, web_player, server);
                                            }
                                        },
                                        {language().pick("Заменить", "Replace")}
                                    }
                                    button {
                                        class: "button ghost small",
                                        onclick: move |_| pending_playback.set(None),
                                        {language().pick("Отмена", "Cancel")}
                                    }
                                }
                            }
                        }
                        RutubePrototype { active: page() == Page::Rutube, home: page() == Page::Home, on_open: move |_| page.set(Page::Rutube) }
                        if let Some(playback) = web_player() {
                            if page() != Page::Rutube {
                                div {
                                    class: if page() == Page::Player { "web-player" } else { "web-player mini" },
                                    header {
                                        ondoubleclick: move |_| {
                                            if page() != Page::Player {
                                                return_page.set(page());
                                                page.set(Page::Player);
                                            }
                                        },
                                        div { class: "player-heading",
                                            small { {language().pick("Сейчас играет", "Now playing")} }
                                            strong { title: "{playback.file.name}", "{playback.file.name}" }
                                        }
                                        div { class: "player-actions",
                                            if page() != Page::Player {
                                                button {
                                                    class: "button secondary small",
                                                    onclick: move |_| { return_page.set(page()); page.set(Page::Player); },
                                                    {language().pick("Развернуть", "Expand")}
                                                }
                                            } else {
                                                button {
                                                    class: "button secondary small",
                                                    onclick: move |_| page.set(return_page()),
                                                    {language().pick("Свернуть", "Minimize")}
                                                }
                                            }
                                            button {
                                                class: "icon-button small",
                                                title: language().pick("Закрыть плеер", "Close player"),
                                                "aria-label": language().pick("Закрыть плеер", "Close player"),
                                                onclick: move |_| {
                                                    PLAYBACK_GENERATION.fetch_add(1, Ordering::AcqRel);
                                                    spawn(async move {
                                                        flush_web_progress().await;
                                                        web_player.set(None);
                                                        let _ = tokio::task::spawn_blocking(pirate_cinema_core::web_stream::close).await;
                                                        if page() == Page::Player {
                                                            page.set(return_page());
                                                        }
                                                    });
                                                },
                                                Icon { name: "x", size: 16 }
                                            }
                                        }
                                    }
                                    div {
                                        class: "artplayer-host",
                                        id: "pirate-cinema-video",
                                        "data-playback-key": "{playback.torrent.hash}-{playback.file.id}",
                                        "data-hls-url": "{playback.url}",
                                        "data-probe-url": "{playback.probe_url}",
                                        "data-heartbeat-url": "{playback.heartbeat_url}",
                                        "data-title": "{playback.file.name}",
                                    }
                                }
                            }
                        }
                        match page() {
                            Page::Home => rsx! {
                                Home {
                                    language: language(),
                                    recent: recent(),
                                    cards: cards(),
                                    on_open: open_saved,
                                    on_resume: resume_continue,
                                    on_collection: toggle_collection,
                                    on_browse: move |_| page.set(Page::Library),
                                    on_search: move |_| page.set(Page::Search),
                                    movie_genre,
                                    series_genre,
                                    on_popular: move |title: String| {
                                        query.set(title);
                                        run_search();
                                    },
                                }
                            },
                            Page::Search => rsx! {
                                SearchPage {
                                    language: language(),
                                    query: query(),
                                    metadata: search_metadata(),
                                    poster: search_poster(),
                                    results: results(),
                                    busy: busy(),
                                    on_add: add_result,
                                    on_source_change: move |_| run_search(),
                                }
                            },
                            Page::Library => rsx! {
                                Library {
                                    language: language(),
                                    cards: cards(),
                                    busy: busy(),
                                    status: metadata_status(),
                                    on_open: open_saved,
                                    on_collection: toggle_collection,
                                    on_sync: sync_metadata,
                                }
                            },
                            Page::Favorites => rsx! {
                                CollectionPage {
                                    language: language(),
                                    cards: cards(),
                                    list: CollectionList::Favorites,
                                    on_open: open_saved,
                                    on_collection: toggle_collection,
                                    on_browse: move |_| page.set(Page::Library),
                                }
                            },
                            Page::WatchLater => rsx! {
                                CollectionPage {
                                    language: language(),
                                    cards: cards(),
                                    list: CollectionList::WatchLater,
                                    on_open: open_saved,
                                    on_collection: toggle_collection,
                                    on_browse: move |_| page.set(Page::Library),
                                }
                            },
                            Page::History => rsx! {
                                HistoryPage {
                                    language: language(),
                                    recent: recent(),
                                    cards: cards(),
                                    on_open: open_saved,
                                    on_resume: resume_continue,
                                    on_browse: move |_| page.set(Page::Library),
                                }
                            },
                            Page::Detail => rsx! {
                                Detail {
                                    language: language(),
                                    torrent: detail_torrent.clone(),
                                    metadata: detail_metadata.clone(),
                                    media_type: detail_media_type.clone(),
                                    poster: detail_poster.clone(),
                                    favorite: detail_favorite,
                                    watch_later: detail_watch_later,
                                    files: files(),
                                    busy: busy(),
                                    metadata_status: metadata_status(),
                                    on_back: move |_| page.set(Page::Library),
                                    on_play: play_file,
                                    on_save: save_video,
                                    saving: saving_video(),
                                    shared_busy: busy,
                                    on_media_type: update_media_type,
                                    on_title: update_title,
                                    on_refresh_metadata: refresh_selected_metadata,
                                    on_remove: remove_saved,
                                    on_collection: toggle_collection,
                                }
                            },
                            Page::Player => rsx! {
                                if web_player().is_none() {
                                    section { class: "screen now-playing-screen",
                                        div { class: "empty-state",
                                            div { class: "empty-state-icon", Icon { name: "play", size: 30 } }
                                            h1 { {language().pick("Сейчас ничего не играет", "Nothing is playing")} }
                                            p { {language().pick("Выберите фильм или серию в медиатеке, чтобы начать просмотр.", "Choose a film or episode in the library to start watching.")} }
                                            button {
                                                class: "button primary",
                                                onclick: move |_| page.set(Page::Library),
                                                Icon { name: "library", size: 16 }
                                                {language().pick("Открыть медиатеку", "Open library")}
                                            }
                                        }
                                    }
                                }
                            },
                            Page::Rutube => rsx! {},
                            Page::Settings => rsx! {
                                Settings {
                                    language,
                                    busy,
                                    server,
                                    cards,
                                    recent,
                                    metadata_status,
                                    on_sync: sync_metadata,
                                }
                            },
                        }
                    }
                }
            }
        }
    };
    #[cfg(target_os = "linux")]
    {
        static RENDER_RETURNED: std::sync::Once = std::sync::Once::new();
        RENDER_RETURNED.call_once(|| {
            linux_diagnostics::event("app_render_returned", serde_json::json!({}));
        });
    }
    view
}

// Opt-in CI trace: only an already-created file, only fixed lifecycle markers.
// This neither changes normal shutdown behavior nor writes user content.
fn smoke_trace(event: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("PIRATE_CINEMA_SMOKE_TRACE") {
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) {
            let _ = writeln!(file, "{event}");
        }
    }
}

fn owned_smoke_enabled() -> bool {
    std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
        && std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted")
        && std::env::var_os("PIRATE_CINEMA_DATA_DIR").is_some()
        && matches!(
            std::env::var("PIRATE_CINEMA_SMOKE_PLAYBACK").as_deref(),
            Ok("initial" | "resume")
        )
}

async fn smoke_owned_playback() {
    // The test script is fixed, never loaded from a user-controlled file or enabled in normal runs.
    if !owned_smoke_enabled() {
        return;
    }
    let Ok(mode) = std::env::var("PIRATE_CINEMA_SMOKE_PLAYBACK") else {
        return;
    };
    let resume_at = match mode.as_str() {
        "initial" => 0,
        "resume" => match std::env::var("PIRATE_CINEMA_SMOKE_RESUME")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
        {
            Some(value @ 4..=12) => value,
            _ => {
                smoke_trace("playback_failed");
                return;
            }
        },
        _ => return,
    };
    let script = format!(
        "const resumeAt = {resume_at};
{}",
        include_str!("smoke_owned_playback.js")
    );
    let mut eval = document::eval(&script);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(140);
    loop {
        match tokio::time::timeout_at(deadline, eval.recv::<String>()).await {
            Ok(Ok(event)) => match event.as_str() {
                "library_clicked"
                | "library_ready"
                | "fixture_opened"
                | "detail_ready"
                | "fixture_row_found"
                | "play_clicked"
                | "playback_started"
                | "backward_seeked"
                | "playback_resumed"
                | "resume_verified"
                | "diag_library_missing"
                | "diag_library_card_missing"
                | "diag_detail_missing"
                | "diag_files_unavailable"
                | "diag_files_filtered"
                | "diag_files_missing"
                | "diag_fixture_row_mismatch"
                | "diag_button_label_mismatch"
                | "diag_button_disabled"
                | "diag_button_available"
                | "diag_app_error_visible" => {
                    smoke_trace(&event);
                }
                "playback_paused" | "playback_failed" => {
                    smoke_trace(&event);
                    return;
                }
                _ => {}
            },
            _ => {
                smoke_trace("playback_failed");
                return;
            }
        }
    }
}

async fn smoke_genre_home() {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
        || std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
        || std::env::var("PIRATE_CINEMA_SMOKE_GENRES").as_deref() != Ok("1")
        || std::env::var_os("PIRATE_CINEMA_DATA_DIR").is_none()
    {
        return;
    }
    let mut eval = document::eval(include_str!("smoke_genre_home.js"));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(110);
    loop {
        match tokio::time::timeout_at(deadline, eval.recv::<String>()).await {
            Ok(Ok(event)) => match event.as_str() {
                "genres_home_visible"
                | "genres_stale_preview"
                | "genres_defaults_loaded"
                | "genres_movie_loaded"
                | "genres_series_loaded"
                | "genres_titles_localized"
                | "genres_popular_titles_localized"
                | "genres_scroll_verified"
                | "genres_switch_verified"
                | "genres_return_verified" => smoke_trace(&event),
                "genres_passed"
                | "genres_failed_home"
                | "genres_failed_defaults"
                | "genres_failed_movie"
                | "genres_failed_series"
                | "genres_failed_titles"
                | "genres_failed_scroll"
                | "genres_failed_switch"
                | "genres_failed_return" => {
                    smoke_trace(&event);
                    return;
                }
                _ => {}
            },
            _ => {
                smoke_trace("genres_failed_timeout");
                return;
            }
        }
    }
}

async fn smoke_ready() {
    if std::env::var_os("PIRATE_CINEMA_SMOKE_TRACE").is_none() {
        return;
    }
    smoke_trace("ui_probe_started");
    // A native handle and SQLite file can precede the WebView's first rendered UI.
    for _ in 0..40 {
        let mut eval = document::eval(
            "requestAnimationFrame(() => dioxus.send(!!document.querySelector('.app-shell') && !document.hidden));",
        );
        if matches!(
            tokio::time::timeout(Duration::from_millis(750), eval.recv::<bool>()).await,
            Ok(Ok(true))
        ) {
            smoke_trace("ui_ready");
            smoke_genre_home().await;
            smoke_owned_playback().await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    smoke_trace("ui_probe_timeout");
}

struct ShutdownGuard;

#[component]
fn RutubePrototype(active: bool, home: bool, on_open: EventHandler<()>) -> Element {
    #[cfg(feature = "rutube-prototype")]
    if pirate_cinema_core::network_route::is_strict() {
        return rsx! {
            if active {
                div { class: "settings-card",
                    "RuTube недоступен в строгом SOCKS5 / RuTube unavailable in strict SOCKS5"
                }
            }
        };
    }
    #[cfg(feature = "rutube-prototype")]
    let content = rsx! { div { style: if active || home { "display:block" } else { "display:none" }, rutube_prototype::RutubePage { active, home, on_open } } };
    #[cfg(not(feature = "rutube-prototype"))]
    let content = {
        let _ = (active, home, on_open);
        rsx! {}
    };
    content
}

struct MetadataSyncGuard;

impl Drop for MetadataSyncGuard {
    fn drop(&mut self) {
        METADATA_SYNC_ACTIVE.store(false, Ordering::Release);
    }
}

impl Drop for ShutdownGuard {
    fn drop(&mut self) {
        smoke_trace("shutdown_guard_started");
        shutdown_owned_processes();
        smoke_trace("shutdown_guard_finished");
    }
}

fn png_data_uri(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn jpeg_data_uri(bytes: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn short_hash(hash: &str) -> String {
    hash.chars().take(12).collect()
}

fn release_quality(title: &str) -> &'static str {
    let title = title.to_ascii_lowercase();
    if title.contains("2160p") || title.contains("4k") || title.contains("uhd") {
        "2160p"
    } else if title.contains("1080p") || title.contains("1080i") {
        "1080p"
    } else if title.contains("720p") {
        "720p"
    } else {
        "Другое"
    }
}

fn refresh_server(
    endpoint: String,
    mut busy: Signal<bool>,
    mut server: Signal<ServerState>,
    mut cards: Signal<Vec<LibraryCard>>,
    mut recent: Signal<Vec<ContinueItem>>,
) {
    busy.set(true);
    spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "linux")]
            let library = linux_diagnostics::timed("read_library", || read_library(&endpoint));
            #[cfg(not(target_os = "linux"))]
            let library = read_library(&endpoint);
            let (version, torrents) = library?;
            let load = || {
                (
                    load_library_cards(&torrents).unwrap_or_default(),
                    load_continue_items(&torrents).unwrap_or_default(),
                )
            };
            #[cfg(target_os = "linux")]
            let (loaded_cards, loaded_recent) = linux_diagnostics::timed("load_library_ui", load);
            #[cfg(not(target_os = "linux"))]
            let (loaded_cards, loaded_recent) = load();
            Ok::<_, String>((version, torrents, loaded_cards, loaded_recent))
        })
        .await;
        server.set(match result {
            Ok(Ok((version, torrents, loaded_cards, loaded_recent))) => {
                cards.set(loaded_cards);
                recent.set(loaded_recent);
                ServerState {
                    version,
                    torrents,
                    error: String::new(),
                }
            }
            Ok(Err(error)) => ServerState {
                version: String::new(),
                torrents: Vec::new(),
                error,
            },
            Err(error) => ServerState {
                version: String::new(),
                torrents: Vec::new(),
                error: error.to_string(),
            },
        });
        busy.set(false);
    });
}

#[allow(clippy::too_many_arguments)]
static SEARCH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[allow(clippy::too_many_arguments)]
fn start_search(
    value: String,
    mut page: Signal<Page>,
    mut busy: Signal<bool>,
    mut results: Signal<Vec<SearchResult>>,
    mut metadata: Signal<Option<Movie>>,
    mut poster: Signal<String>,
    mut server: Signal<ServerState>,
) {
    let generation = SEARCH_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let current = move || SEARCH_GENERATION.load(std::sync::atomic::Ordering::SeqCst) == generation;
    let source = settings_path()
        .and_then(|p| settings::search_source(&p))
        .unwrap_or_else(|_| "rutor".into());
    results.set(Vec::new());
    page.set(Page::Search);
    busy.set(true);
    metadata.set(None);
    poster.set(String::new());
    spawn(async move {
        let metadata_query = value.clone();
        let metadata_query_for_aliases = metadata_query.clone();
        // Metadata and the primary source are independent network/CPU work.
        // Start them together; never delay the first search result for posters.
        let lookup = tokio::task::spawn_blocking(move || metadata::lookup_search(&metadata_query));
        let primary_source = source.clone();
        let result = tokio::task::spawn_blocking(move || {
            search_source_titles(&primary_source, &value, std::slice::from_ref(&value))
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);
        if !current() {
            return;
        }
        let primary_error = match result {
            Ok(found) => {
                results.set(found);
                server.write().error.clear();
                None
            }
            Err(error) => {
                results.set(Vec::new());
                server.write().error = error.clone();
                Some(error)
            }
        };
        busy.set(false);
        let lookup = lookup.await;
        if !current() {
            return;
        }
        if let Ok(Ok(Some(item))) = lookup {
            let titles = desktop_engine::alternate_search_titles(
                &metadata_query_for_aliases,
                [&item.title, &item.original_title],
            );
            let poster_item = item.clone();
            metadata.set(Some(item));
            if !titles.is_empty() {
                let aliases = tokio::task::spawn_blocking(move || {
                    search_source_titles(&source, &metadata_query_for_aliases, &titles)
                })
                .await;
                if !current() {
                    return;
                }
                if let Ok(Ok(items)) = aliases {
                    let mut results = results.write();
                    for item in items {
                        if !results.iter().any(|saved| saved.hash == item.hash) {
                            results.push(item);
                        }
                    }
                    if let Some(error) = primary_error {
                        let mut server = server.write();
                        if server.error == error {
                            server.error.clear();
                        }
                    }
                }
            }
            if let Ok(Ok(bytes)) = tokio::task::spawn_blocking(move || {
                metadata::movie_poster_jpeg(&poster_item, false)
            })
            .await
            {
                if !current() {
                    return;
                }
                poster.set(jpeg_data_uri(&bytes));
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn add_search_result(
    item: SearchResult,
    open: bool,
    endpoint: String,
    page: Signal<Page>,
    mut busy: Signal<bool>,
    selected: Signal<Option<Torrent>>,
    files: Signal<Vec<PlayableFile>>,
    mut server: Signal<ServerState>,
    mut cards: Signal<Vec<LibraryCard>>,
    mut recent: Signal<Vec<ContinueItem>>,
    mut add_already_exists: Signal<Option<bool>>,
) {
    add_already_exists.set(None);
    busy.set(true);
    spawn(async move {
        let title = item.title.clone();
        let link = item.magnet.clone();
        let request_endpoint = endpoint.clone();
        let added =
            tokio::task::spawn_blocking(move || add_magnet(&request_endpoint, &link, &title)).await;
        match added {
            Ok(Ok(added)) => {
                let torrent = Torrent {
                    title: item.title,
                    hash: added.hash,
                };
                if !server
                    .read()
                    .torrents
                    .iter()
                    .any(|saved| saved.hash.eq_ignore_ascii_case(&torrent.hash))
                {
                    server.write().torrents.push(torrent.clone());
                }
                cards.set(load_library_cards(&server.read().torrents).unwrap_or_default());
                recent.set(load_continue_items(&server.read().torrents).unwrap_or_default());
                server.write().error.clear();
                add_already_exists.set(Some(added.already_exists));
                if open {
                    open_torrent(
                        torrent.clone(),
                        endpoint.clone(),
                        page,
                        busy,
                        selected,
                        files,
                        server,
                    );
                } else {
                    busy.set(false);
                }
                if !added.already_exists {
                    let enriched = tokio::task::spawn_blocking(move || {
                        initialize_added_torrent(&endpoint, &torrent)
                    })
                    .await;
                    if matches!(enriched, Ok(Ok(()))) {
                        cards.set(load_library_cards(&server.read().torrents).unwrap_or_default());
                    }
                }
            }
            Ok(Err(error)) => {
                server.write().error = error;
                busy.set(false);
            }
            Err(error) => {
                server.write().error = error.to_string();
                busy.set(false);
            }
        }
    });
}

fn open_torrent(
    torrent: Torrent,
    endpoint: String,
    mut page: Signal<Page>,
    mut busy: Signal<bool>,
    mut selected: Signal<Option<Torrent>>,
    mut files: Signal<Vec<PlayableFile>>,
    mut server: Signal<ServerState>,
) {
    selected.set(Some(torrent.clone()));
    files.set(Vec::new());
    page.set(Page::Detail);
    busy.set(true);
    let fixture_trace = owned_smoke_enabled() && torrent.title == "Owned fixture";
    if fixture_trace {
        smoke_trace("fixture_metadata_requested");
    }
    spawn(async move {
        let hash = torrent.hash.clone();
        let result =
            tokio::task::spawn_blocking(move || torrent_video_files(&endpoint, &hash)).await;
        match result {
            Ok(Ok(found)) => {
                if fixture_trace {
                    smoke_trace(
                        if found
                            .iter()
                            .any(|file| file.id == 1 && file.name == "owned-fixture.mp4")
                        {
                            "fixture_metadata_resolved"
                        } else {
                            "fixture_metadata_unexpected_files"
                        },
                    );
                }
                files.set(load_file_history(&torrent.hash, found));
                server.write().error.clear();
            }
            Ok(Err(error)) => {
                if fixture_trace {
                    smoke_trace("fixture_metadata_error");
                }
                server.write().error = error;
            }
            Err(error) => {
                if fixture_trace {
                    smoke_trace("fixture_metadata_worker_error");
                }
                server.write().error = error.to_string();
            }
        }
        busy.set(false);
    });
}

fn history_path() -> Result<PathBuf, String> {
    let data = default_data_dir()?;
    let root = data.parent().ok_or("Не удалось определить папку истории")?;
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    Ok(root.join("history.sqlite"))
}

fn save_detail_preferences(hash: &str, season: &str, episode: &str, auto_next: bool) {
    let preferences = PlaybackPreferences {
        season: season.parse().ok(),
        episode: episode.parse().ok(),
        auto_next,
    };
    if let Ok(path) = history_path() {
        if let Ok(history) = HistoryStore::open(&path) {
            let _ = history.save_playback_preferences(hash, &preferences);
        }
    }
}

fn initialize_added_torrent(endpoint: &str, torrent: &Torrent) -> Result<(), String> {
    let files = torrent_video_files(endpoint, &torrent.hash)?;
    let series = infer_series(&torrent.title, &files);
    let history = HistoryStore::open(&history_path()?).map_err(|error| error.to_string())?;
    history
        .set_media_type(&torrent.hash, if series { "series" } else { "movie" })
        .map_err(|error| error.to_string())?;
    let _ = sync_library_metadata(endpoint, std::slice::from_ref(torrent), None);
    Ok(())
}

fn settings_path() -> Result<PathBuf, String> {
    let data = default_data_dir()?;
    let root = data
        .parent()
        .ok_or("Не удалось определить папку настроек")?;
    Ok(root.join("settings.json"))
}

fn default_preferences() -> Preferences {
    Preferences {
        language: Language::Russian,
        onboarding_complete: false,
        torznab_url: String::new(),
        torznab_api_key: String::new(),
        close_to_tray: true,
        cover_mode: pirate_cinema_core::settings::CoverMode::Auto,
        buffer_limit_mib: pirate_cinema_core::settings::DEFAULT_BUFFER_LIMIT_MIB,
    }
}

fn shutdown_owned_processes() {
    PLAYBACK_GENERATION.fetch_add(1, Ordering::AcqRel);
    SHUTDOWN_REQUESTED.store(true, Ordering::Release);
    pirate_cinema_core::web_stream::close();
    desktop_engine::shutdown();
}

fn system_diagnostics() -> Vec<String> {
    let mut checks = Vec::new();
    if let Ok(path) = history_path() {
        if let Some(root) = path.parent() {
            let db_bytes = [
                path.clone(),
                path.with_extension("sqlite-wal"),
                path.with_extension("sqlite-shm"),
            ]
            .iter()
            .filter_map(|file| std::fs::metadata(file).ok())
            .map(|meta| meta.len())
            .sum::<u64>();
            checks.push(format!("SQLite: {:.1} MiB", db_bytes as f64 / 1048576.0));
            let cache_bytes = std::fs::read_dir(root.join("cache/posters"))
                .ok()
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter_map(|entry| entry.metadata().ok())
                .filter(|meta| meta.is_file())
                .map(|meta| meta.len())
                .sum::<u64>();
            checks.push(format!(
                "Кэш постеров: {:.1} MiB",
                cache_bytes as f64 / 1048576.0
            ));
            #[cfg(target_os = "linux")]
            {
                if let Ok(output) = std::process::Command::new("df")
                    .args(["-Pk", "--"])
                    .arg(root)
                    .output()
                {
                    let text = String::from_utf8_lossy(&output.stdout);
                    if let Some(free) = text
                        .lines()
                        .nth(1)
                        .and_then(|line| line.split_whitespace().nth(3))
                        .and_then(|value| value.parse::<u64>().ok())
                    {
                        checks.push(format!(
                            "Свободно на диске: {:.1} GiB",
                            free as f64 / 1048576.0
                        ));
                    }
                }
                for codec in ["avdec_h264", "h264parse", "aacparse"] {
                    let available = std::process::Command::new("gst-inspect-1.0")
                        .arg(codec)
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|status| status.success());
                    checks.push(format!(
                        "{} GStreamer: {codec}",
                        if available { "✓" } else { "✕" }
                    ));
                }
            }
        }
    }
    checks.push(match desktop_engine::health_version("") {
        Ok(version) => format!("✓ Торрент-движок: {version}"),
        Err(error) => format!("✕ Торрент-движок: {error}"),
    });
    checks.push(match pirate_cinema_core::web_stream::executable() {
        Ok(path) if path.is_file() => format!("✓ FFmpeg для ArtPlayer: {}", path.display()),
        Ok(path) => format!("✕ FFmpeg не найден: {}", path.display()),
        Err(error) => format!("✕ FFmpeg: {error}"),
    });
    checks.push(
        match history_path().and_then(|path| {
            HistoryStore::open(&path)
                .map_err(|error| error.to_string())
                .and_then(|history| history.integrity_check())
                .map(|()| path)
        }) {
            Ok(path) => format!("✓ SQLite: {}", path.display()),
            Err(error) => format!("✕ SQLite: {error}"),
        },
    );
    checks.push(match read_library("") {
        Ok((_, torrents)) => format!("✓ Локальный каталог: {} раздач", torrents.len()),
        Err(error) => format!("✕ Локальный каталог: {error}"),
    });
    let buffer = desktop_engine::buffer_status();
    checks.push(format!(
        "✓ RAM-буфер (общий): {:.1} / {:.0} МиБ, свободно {:.1} МиБ, пик {:.1} МиБ, сессий: {}, статус: {}",
        buffer["used_bytes"].as_u64().unwrap_or(0) as f64 / 1048576.0,
        buffer["limit_bytes"].as_u64().unwrap_or(0) as f64 / 1048576.0,
        buffer["headroom_bytes"].as_u64().unwrap_or(0) as f64 / 1048576.0,
        buffer["peak_bytes"].as_u64().unwrap_or(0) as f64 / 1048576.0,
        buffer["sessions"].as_u64().unwrap_or(0),
        buffer["playback_status"].as_str().unwrap_or("idle"),
    ));
    checks
}

#[cfg(windows)]
fn launch_update_installer(installer: &PathBuf) -> Result<(), String> {
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Process -FilePath $env:PIRATE_CINEMA_UPDATE -Verb RunAs",
        ])
        .env("PIRATE_CINEMA_UPDATE", installer)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Не удалось запросить права для установщика: {error}"))
}

#[cfg(not(windows))]
fn launch_update_installer(installer: &PathBuf) -> Result<(), String> {
    std::process::Command::new(installer)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Не удалось запустить установщик: {error}"))
}

async fn flush_web_progress() {
    let mut eval = document::eval("dioxus.send(window.__pirateCinemaSnapshot?.() || null);");
    if let Ok(Ok(value)) =
        tokio::time::timeout(Duration::from_millis(700), eval.recv::<serde_json::Value>()).await
    {
        if let (Some(hash), Some(file_id), Some(position), Some(duration)) = (
            value.get("hash").and_then(|value| value.as_str()),
            value.get("file_id").and_then(|value| value.as_i64()),
            value.get("position").and_then(|value| value.as_f64()),
            value.get("duration").and_then(|value| value.as_f64()),
        ) {
            if let Ok(path) = history_path() {
                if let Ok(history) = HistoryStore::open(&path) {
                    let _ = history.save_progress(hash, file_id, position as i64, duration as i64);
                }
            }
        }
    }
}

fn launch_playback(
    request: PendingPlayback,
    _endpoint: String,
    mut busy: Signal<bool>,
    mut web_player: Signal<Option<WebPlayback>>,
    mut server: Signal<ServerState>,
) {
    if pirate_cinema_core::preflight::is_checking() {
        server.write().error = "Дождитесь завершения проверки раздачи или отмените её".into();
        return;
    }
    let window = dioxus::desktop::window();
    if window.window.is_minimized() || !window.window.is_visible() {
        server.write().error = "Восстановите окно приложения, чтобы начать воспроизведение".into();
        return;
    }
    let generation = PLAYBACK_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    #[cfg(target_os = "linux")]
    let stream_epoch = pirate_cinema_core::web_stream::begin_preparation();
    #[cfg(not(target_os = "linux"))]
    let stream_epoch = pirate_cinema_core::web_stream::epoch();
    busy.set(true);
    spawn(async move {
        flush_web_progress().await;
        let PendingPlayback {
            torrent,
            file,
            resume,
            queue,
            auto_next,
            ..
        } = request;
        let result = tokio::task::spawn_blocking(move || {
            if SHUTDOWN_REQUESTED.load(Ordering::Acquire) {
                return Err("Приложение завершает работу".into());
            }
            if PLAYBACK_GENERATION.load(Ordering::Acquire) != generation {
                return Err("Воспроизведение отменено".into());
            }
            if !PLAYBACK_VISIBLE.load(Ordering::Acquire) {
                return Err("Воспроизведение не запущено: окно свёрнуто".into());
            }
            let history =
                HistoryStore::open(&history_path()?).map_err(|error| error.to_string())?;
            let position = if resume {
                history
                    .get(&torrent.hash, file.id)
                    .map_err(|error| error.to_string())?
                    .and_then(|record| record.playback_timecode)
                    .unwrap_or(0)
                    .max(0)
            } else {
                0
            };
            #[cfg(target_os = "linux")]
            let prepared = pirate_cinema_core::web_stream::prepare_at_observed(
                &torrent.hash,
                &file,
                stream_epoch,
                |phase| {
                    linux_diagnostics::event(
                        "playback_prepare",
                        serde_json::json!({ "phase": phase }),
                    )
                },
            );
            #[cfg(not(target_os = "linux"))]
            let prepared =
                pirate_cinema_core::web_stream::prepare_at(&torrent.hash, &file, stream_epoch);
            let (mut url, probe_url, heartbeat_url) = prepared?;
            #[cfg(target_os = "linux")]
            linux_diagnostics::event(
                "playback_prepare",
                serde_json::json!({ "phase": "hls_ready" }),
            );
            if SHUTDOWN_REQUESTED.load(Ordering::Acquire)
                || PLAYBACK_GENERATION.load(Ordering::Acquire) != generation
                || !PLAYBACK_VISIBLE.load(Ordering::Acquire)
            {
                pirate_cinema_core::web_stream::release(&url);
                if SHUTDOWN_REQUESTED.load(Ordering::Acquire) {
                    pirate_cinema_core::web_stream::close();
                }
                return Err("Воспроизведение отменено".into());
            }
            if position > 0 {
                url.push_str(&format!("?seconds={position}"));
            }
            if let Err(error) =
                history.mark_played(&torrent.hash, file.id, &file.name, Some(&file.path))
            {
                pirate_cinema_core::web_stream::release(&url);
                return Err(error.to_string());
            }
            Ok::<_, String>(WebPlayback {
                torrent,
                file,
                queue,
                auto_next,
                url,
                probe_url,
                heartbeat_url,
                position,
            })
        })
        .await;
        if SHUTDOWN_REQUESTED.load(Ordering::Acquire) {
            pirate_cinema_core::web_stream::close();
            desktop_engine::shutdown();
            busy.set(false);
            return;
        }
        #[cfg(target_os = "linux")]
        if PLAYBACK_GENERATION.load(Ordering::Acquire) != generation {
            if let Ok(Ok(playback)) = result {
                pirate_cinema_core::web_stream::release(&playback.url);
            }
            return;
        }
        match result {
            Ok(Ok(playback)) => {
                web_player.set(Some(playback));
                server.write().error.clear();
            }
            Ok(Err(error)) => server.write().error = error,
            Err(error) => server.write().error = error.to_string(),
        }
        busy.set(false);
    });
}

fn load_library_cards(torrents: &[Torrent]) -> Result<Vec<LibraryCard>, String> {
    let history_path = history_path()?;
    let history = HistoryStore::open(&history_path).map_err(|error| error.to_string())?;
    let poster_dir = history_path
        .parent()
        .ok_or_else(|| "Не удалось определить каталог локального кэша постеров".to_owned())?
        .join("cache")
        .join("posters");
    let favorites = history
        .collection_hashes(CollectionList::Favorites)
        .unwrap_or_default()
        .into_iter()
        .collect::<HashSet<_>>();
    let watch_later = history
        .collection_hashes(CollectionList::WatchLater)
        .unwrap_or_default()
        .into_iter()
        .collect::<HashSet<_>>();
    let recent = history.recent(50).unwrap_or_default();
    Ok(torrents
        .iter()
        .cloned()
        .map(|torrent| {
            let metadata = history.metadata(&torrent.hash).ok().flatten();
            let media_type = history.media_type(&torrent.hash).ok().flatten();
            let viewed = history.has_viewed_file(&torrent.hash).unwrap_or(false);
            let progress = recent.iter().find(|item| item.torrent_hash == torrent.hash);
            let poster = metadata
                .as_ref()
                .and_then(|item| item.poster_file.as_ref())
                .and_then(|name| {
                    #[cfg(target_os = "linux")]
                    return linux_posters::url(&poster_dir, name);
                    #[cfg(not(target_os = "linux"))]
                    {
                        pirate_cinema_core::history::read_cached_poster(&poster_dir, name)
                            .map(|bytes| jpeg_data_uri(&bytes))
                    }
                });
            LibraryCard {
                favorite: favorites.contains(&torrent.hash),
                watch_later: watch_later.contains(&torrent.hash),
                position: progress.map_or(0, |item| item.playback_timecode),
                duration: progress.map_or(0, |item| item.playback_duration),
                torrent,
                metadata,
                media_type,
                viewed,
                poster,
            }
        })
        .collect())
}

fn load_continue_items(torrents: &[Torrent]) -> Result<Vec<ContinueItem>, String> {
    let history = HistoryStore::open(&history_path()?).map_err(|error| error.to_string())?;
    let mut seen = HashSet::new();
    Ok(history
        .recently_played(48)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter_map(|item| {
            if !seen.insert(item.torrent_hash.clone()) {
                return None;
            }
            let torrent = torrents
                .iter()
                .find(|torrent| torrent.hash == item.torrent_hash)?
                .clone();
            let title = history
                .metadata(&torrent.hash)
                .ok()
                .flatten()
                .map_or_else(|| torrent.title.clone(), |metadata| metadata.title);
            Some(ContinueItem {
                torrent,
                title,
                file_name: item.file_name,
                file_index: item.file_index,
                position: item.playback_timecode,
                duration: item.playback_duration,
            })
        })
        .take(36)
        .collect())
}

fn sync_library_metadata(
    _endpoint: &str,
    torrents: &[Torrent],
    progress: Option<&AtomicUsize>,
) -> Result<(usize, usize, Vec<LibraryCard>), String> {
    if METADATA_SYNC_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("Обновление карточек уже выполняется".into());
    }
    let _sync_guard = MetadataSyncGuard;
    let path = history_path()?;
    let history = HistoryStore::open(&path).map_err(|error| error.to_string())?;
    let poster_dir = path
        .parent()
        .ok_or("Не удалось определить папку постеров")?
        .join("cache")
        .join("posters");
    std::fs::create_dir_all(&poster_dir).map_err(|error| error.to_string())?;
    let mut updated = 0;
    let mut failed = 0;

    for (index, torrent) in torrents.iter().enumerate() {
        if let Some(progress) = progress {
            progress.store(index, Ordering::Relaxed);
        }
        let current = history
            .metadata(&torrent.hash)
            .map_err(|error| error.to_string())?;
        let titles = metadata_queries(
            current.as_ref().map(|item| item.title.as_str()),
            &torrent.title,
        );
        let series = match history
            .media_type(&torrent.hash)
            .map_err(|error| error.to_string())?
            .as_deref()
        {
            Some("series") => true,
            Some("movie") => false,
            _ => {
                let detected = infer_series(&torrent.title, &[]);
                history
                    .set_media_type(&torrent.hash, if detected { "series" } else { "movie" })
                    .map_err(|error| error.to_string())?;
                detected
            }
        };
        let movie = titles
            .iter()
            .find_map(|title| metadata::lookup(title, series).ok().flatten());
        let Some(movie) = movie else {
            failed += 1;
            continue;
        };
        let downloaded_poster =
            metadata::movie_poster_jpeg(&movie, series)
                .ok()
                .and_then(|bytes| {
                    let name = format!("{}.jpg", torrent.hash);
                    std::fs::write(poster_dir.join(&name), bytes).ok()?;
                    Some(name)
                });
        let metadata = MediaMetadata {
            title: movie.title,
            overview: movie
                .overview
                .or_else(|| current.as_ref().and_then(|item| item.overview.clone())),
            year: movie
                .year
                .or_else(|| current.as_ref().and_then(|item| item.year)),
            rating: movie
                .rating
                .or_else(|| current.as_ref().and_then(|item| item.rating)),
            poster_file: downloaded_poster
                .or_else(|| current.as_ref().and_then(|item| item.poster_file.clone())),
            genres: if movie.genres.is_empty() {
                current
                    .as_ref()
                    .map(|item| item.genres.clone())
                    .unwrap_or_default()
            } else {
                movie.genres
            },
        };
        history
            .merge_remote_metadata(&torrent.hash, &torrent.title, &metadata)
            .map_err(|error| error.to_string())?;
        updated += 1;
    }
    if let Some(progress) = progress {
        progress.store(torrents.len(), Ordering::Relaxed);
    }
    let cards = load_library_cards(torrents)?;
    Ok((updated, failed, cards))
}

fn metadata_queries(stored_title: Option<&str>, torrent_title: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    stored_title
        .into_iter()
        .chain(std::iter::once(torrent_title))
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .flat_map(metadata::title_candidates)
        .filter(|title| seen.insert(title.to_lowercase()))
        .collect()
}

fn missing_metadata_torrents(cards: &[LibraryCard]) -> Vec<Torrent> {
    cards
        .iter()
        .filter(|card| card.metadata.is_none() || card.poster.is_none())
        .map(|card| card.torrent.clone())
        .collect()
}

fn load_file_history(hash: &str, files: Vec<VideoFile>) -> Vec<PlayableFile> {
    let history = history_path()
        .ok()
        .and_then(|path| HistoryStore::open(&path).ok());
    files
        .into_iter()
        .map(|file| {
            let saved = history
                .as_ref()
                .and_then(|store| store.get(hash, file.id).ok().flatten());
            PlayableFile {
                file,
                position: saved
                    .as_ref()
                    .and_then(|item| item.playback_timecode)
                    .unwrap_or(0),
                duration: saved
                    .as_ref()
                    .and_then(|item| item.playback_duration)
                    .unwrap_or(0),
                viewed: saved.is_some_and(|item| item.is_watched),
            }
        })
        .collect()
}

fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

fn file_season(path: &str) -> Option<u8> {
    let lower = path.to_lowercase();
    if ["special", "ova", "спецвыпуск"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Some(0);
    }
    for marker in ["season", "сезон"] {
        if let Some(offset) = lower.find(marker) {
            let digits = lower[offset + marker.len()..]
                .trim_start_matches(|character: char| !character.is_ascii_digit())
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>();
            if let Ok(number) = digits.parse::<u8>() {
                return Some(number);
            }
        }
    }
    let bytes = lower.as_bytes();
    for index in 0..bytes.len().saturating_sub(2) {
        if bytes[index] == b's' && bytes[index + 1].is_ascii_digit() {
            let digits = lower[index + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>();
            if let Ok(number) = digits.parse::<u8>() {
                return Some(number);
            }
        }
    }
    None
}

fn file_episode(path: &str) -> Option<u16> {
    let lower = path.to_lowercase();
    for marker in ["episode", "эпизод", "серия"] {
        if let Some(offset) = lower.find(marker) {
            let digits = lower[offset + marker.len()..]
                .trim_start_matches(|character: char| !character.is_ascii_digit())
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>();
            if let Ok(number) = digits.parse::<u16>() {
                return Some(number);
            }
        }
    }
    let bytes = lower.as_bytes();
    for index in 1..bytes.len().saturating_sub(1) {
        if bytes[index] == b'e' && bytes[index - 1].is_ascii_digit() {
            let digits = lower[index + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>();
            if let Ok(number) = digits.parse::<u16>() {
                return Some(number);
            }
        }
    }
    None
}

fn is_episode(path: &str) -> bool {
    file_season(path).is_some() || file_episode(path).is_some()
}

fn next_episode(queue: &[VideoFile], current_id: i64) -> Option<&VideoFile> {
    let position = queue.iter().position(|file| file.id == current_id)?;
    is_episode(&queue[position].path).then_some(())?;
    queue[position + 1..]
        .iter()
        .find(|file| is_episode(&file.path))
}

fn infer_series(title: &str, files: &[VideoFile]) -> bool {
    let episodic = files.iter().filter(|file| is_episode(&file.path)).count();
    episodic > 1
        || episodic * 2 > files.len()
        || is_episode(title)
        || title.to_lowercase().contains("сезон")
}

#[cfg(test)]
mod tests {
    use super::{
        file_episode, file_season, history_path, infer_series, metadata_queries,
        missing_metadata_torrents, next_episode, release_quality, short_hash,
        sync_library_metadata, LibraryCard,
    };
    use pirate_cinema_core::{history::HistoryStore, Torrent, VideoFile};

    #[test]
    fn short_hash_never_splits_utf8_or_overflows() {
        assert_eq!(short_hash("ae30a8d74972abcdef"), "ae30a8d74972");
        assert_eq!(short_hash("короткий"), "короткий");
    }

    #[test]
    fn finds_common_season_labels() {
        assert_eq!(file_season("Season_12/Episode 1.mkv"), Some(12));
        assert_eq!(file_season("Сезон 2/серия.mkv"), Some(2));
        assert_eq!(file_season("Show.S03E08.mkv"), Some(3));
        assert_eq!(file_season("Show/OVA 1.mkv"), Some(0));
        assert_eq!(file_season("Movie.2026.mkv"), None);
    }

    #[test]
    fn detects_and_classifies_episodic_releases() {
        assert_eq!(file_episode("Show.S03E08.mkv"), Some(8));
        assert_eq!(file_episode("Сезон 2/Серия 11.mkv"), Some(11));
        let files = ["Movie.mkv", "Show.S01E01.mkv", "Show.S01E02.mkv"]
            .into_iter()
            .enumerate()
            .map(|(id, path)| VideoFile {
                id: id as i64,
                name: path.into(),
                path: path.into(),
                length: 1,
            })
            .collect::<Vec<_>>();
        assert!(infer_series("Collection", &files));
    }

    #[test]
    fn groups_release_quality_like_the_electron_filters() {
        assert_eq!(release_quality("Movie.2160p.UHD.BluRay"), "2160p");
        assert_eq!(release_quality("Movie.1080i.HDTV"), "1080p");
        assert_eq!(release_quality("Movie.720p.WEB-DL"), "720p");
        assert_eq!(release_quality("Movie.DVDRip"), "Другое");
    }

    #[test]
    fn next_episode_skips_movies_and_stops_after_the_last_episode() {
        let files = ["Show.S01E01.mkv", "Film.mkv", "Show.S01E02.mkv"]
            .into_iter()
            .enumerate()
            .map(|(id, path)| VideoFile {
                id: id as i64,
                name: path.into(),
                path: path.into(),
                length: 1,
            })
            .collect::<Vec<_>>();
        assert_eq!(next_episode(&files, 0).map(|file| file.id), Some(2));
        assert!(next_episode(&files, 1).is_none());
        assert!(next_episode(&files, 2).is_none());
    }

    #[test]
    fn refresh_tries_the_saved_title_then_the_original_release_title() {
        assert_eq!(
            metadata_queries(Some("Сёгун"), "Shogun.2024.S01.1080p"),
            ["Сёгун", "Shogun"]
        );
        assert_eq!(metadata_queries(Some("  "), "Тачки"), ["Тачки"]);
    }

    #[test]
    fn refresh_deduplicates_nonadjacent_bilingual_titles_in_first_seen_order() {
        assert_eq!(
            metadata_queries(Some("Сёгун / Shogun"), "СЁГУН / shogun.2024.S01.1080p"),
            ["Shogun", "Сёгун"]
        );
        assert_eq!(
            metadata_queries(Some("Сёгун / Shogun"), "Другая запись / SHOGUN"),
            ["Shogun", "Сёгун", "Другая запись"]
        );
    }

    #[test]
    fn startup_refresh_selects_only_incomplete_cards() {
        let complete = LibraryCard {
            torrent: Torrent {
                hash: "a".repeat(40),
                title: "Готово".into(),
            },
            metadata: Some(pirate_cinema_core::history::MediaMetadata {
                title: "Готово".into(),
                overview: Some("Описание".into()),
                year: None,
                rating: None,
                poster_file: Some("a.jpg".into()),
                genres: vec![],
            }),
            media_type: Some("movie".into()),
            viewed: false,
            poster: Some("data:image/jpeg;base64,x".into()),
            position: 0,
            duration: 0,
            favorite: false,
            watch_later: false,
        };
        let incomplete = LibraryCard {
            torrent: Torrent {
                hash: "b".repeat(40),
                title: "Без постера".into(),
            },
            metadata: complete.metadata.clone(),
            media_type: Some("movie".into()),
            viewed: false,
            poster: None,
            position: 0,
            duration: 0,
            favorite: false,
            watch_later: false,
        };
        assert_eq!(
            missing_metadata_torrents(&[complete, incomplete])[0].title,
            "Без постера"
        );
    }

    #[test]
    #[ignore = "uses public Cinemeta, TVmaze and Wikidata"]
    fn live_refresh_writes_a_description_and_poster() {
        let root = std::env::temp_dir().join(format!(
            "pirate-cinema-metadata-refresh-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        unsafe { std::env::set_var("PIRATE_CINEMA_DATA_DIR", &root) };
        let torrent = Torrent {
            hash: "a".repeat(40),
            title: "Сёгун / Shogun (2024)".into(),
        };
        let history = HistoryStore::open(&history_path().unwrap()).unwrap();
        history.set_media_type(&torrent.hash, "series").unwrap();
        let (updated, failed, cards) =
            sync_library_metadata("http://127.0.0.1:8090", &[torrent], None).unwrap();
        assert_eq!((updated, failed), (1, 0));
        let card = cards.first().unwrap();
        assert!(card
            .metadata
            .as_ref()
            .and_then(|item| item.overview.as_ref())
            .is_some());
        assert!(card.poster.is_some());
        drop(cards);
        drop(history);
        unsafe { std::env::remove_var("PIRATE_CINEMA_DATA_DIR") };
        std::fs::remove_dir_all(root).unwrap();
    }
}
