use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use eframe::egui;
use velvet_core::VelvetEngine;
use velvet_core::models::{ActiveStreamInfo, EpisodeItem, HomeFeed, MediaDetail, MediaItem, StreamSource};

use crate::images::ImageCache;
use crate::motion::Spring;
use crate::mpv_gl::{EmbeddedMpvPlayer, PlaybackSnapshot};
use crate::storage::LocalStore;
use crate::theme::{Palette, install_fonts_and_style};
use crate::ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Home,
    Movies,
    Tv,
    MyList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFilter {
    All,
    Uhd4k,
    Fhd1080p,
    Hdr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerDrawer {
    None,
    Tracks,
    Sources,
}

pub enum Screen {
    Home,
    Detail,
    Player,
}

pub enum EngineEvent {
    EngineReady(Arc<VelvetEngine>),
    EngineError(String),
    HomeLoaded(HomeFeed),
    SearchLoaded(String, Vec<MediaItem>),
    DetailLoaded(MediaDetail),
    SeasonEpisodesLoaded(u64, u32, Vec<EpisodeItem>),
    StreamsLoaded(String, Vec<StreamSource>),
    StreamStarted(ActiveStreamInfo),
    StreamStats(ActiveStreamInfo),
    StreamError(String),
}

pub struct DetailState {
    pub stub: MediaItem,
    pub detail: Option<MediaDetail>,
    pub loading: bool,
    pub selected_season: u32,
    pub episodes: Vec<EpisodeItem>,
    pub loading_episodes: bool,
    pub selected_episode: Option<EpisodeItem>,
    pub streams: Vec<StreamSource>,
    pub loading_streams: bool,
    pub filter: StreamFilter,
    pub entered_at: Instant,
    pub autoplay_when_ready: bool,
}

pub struct PlayerState {
    pub item: MediaItem,
    pub episode: Option<EpisodeItem>,
    pub active_source: StreamSource,
    pub available_sources: Vec<StreamSource>,
    pub stream_info: Option<ActiveStreamInfo>,
    pub stream_error: Option<String>,
    pub mpv_loaded_url: Option<String>,
    pub snapshot: PlaybackSnapshot,
    pub last_poll: Instant,
    pub last_stats_poll: Instant,
    pub last_mouse_move: Instant,
    pub last_pointer_pos: Option<egui::Pos2>,
    pub osd_alpha: f32,
    pub scrub_spring: Spring,
    pub drawer: PlayerDrawer,
    pub drawer_opened_at: Instant,
    pub center_flash: Option<(&'static str, Instant)>,
    pub is_fullscreen: bool,
    pub entered_at: Instant,
    pub last_history_save: Instant,
}

pub struct VelvetApp {
    pub runtime: tokio::runtime::Handle,
    pub engine: Option<Arc<VelvetEngine>>,
    pub engine_error: Option<String>,
    pub tx: Sender<EngineEvent>,
    pub rx: Receiver<EngineEvent>,

    pub images: ImageCache,
    pub store: LocalStore,
    pub mpv: Option<EmbeddedMpvPlayer>,
    pub mpv_error: Option<String>,

    pub screen: Screen,
    pub nav_tab: NavTab,
    pub home_feed: Option<HomeFeed>,
    pub loading_home: bool,

    pub search_query: String,
    pub search_results: Vec<MediaItem>,
    pub searching: bool,
    pub last_search_edit: Option<Instant>,
    pub last_sent_search: String,
    pub focus_search: bool,

    pub detail: Option<DetailState>,
    pub player: Option<PlayerState>,
}

impl VelvetApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: tokio::runtime::Handle,
        tmdb_api_key: String,
        cache_dir: std::path::PathBuf,
    ) -> Self {
        install_fonts_and_style(&cc.egui_ctx);

        let (mpv, mpv_error) = match EmbeddedMpvPlayer::new(cc) {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e.to_string())),
        };

        let (tx, rx) = mpsc::channel();
        let tx_init = tx.clone();
        let ctx_init = cc.egui_ctx.clone();

        runtime.spawn(async move {
            match VelvetEngine::init(tmdb_api_key, cache_dir, 47912).await {
                Ok(engine) => {
                    let engine = Arc::new(engine);
                    let _ = tx_init.send(EngineEvent::EngineReady(engine.clone()));
                    match engine.get_home_feed().await {
                        Ok(feed) => {
                            let _ = tx_init.send(EngineEvent::HomeLoaded(feed));
                        }
                        Err(e) => {
                            let _ = tx_init.send(EngineEvent::EngineError(e.to_string()));
                        }
                    }
                    ctx_init.request_repaint();
                }
                Err(e) => {
                    let _ = tx_init.send(EngineEvent::EngineError(e.to_string()));
                    ctx_init.request_repaint();
                }
            }
        });

        Self {
            runtime: runtime.clone(),
            engine: None,
            engine_error: None,
            tx,
            rx,
            images: ImageCache::new(runtime),
            store: LocalStore::load(),
            mpv,
            mpv_error,
            screen: Screen::Home,
            nav_tab: NavTab::Home,
            home_feed: None,
            loading_home: true,
            search_query: String::new(),
            search_results: Vec::new(),
            searching: false,
            last_search_edit: None,
            last_sent_search: String::new(),
            focus_search: false,
            detail: None,
            player: None,
        }
    }

    pub fn open_detail(&mut self, item: MediaItem, autoplay: bool, ctx: &egui::Context) {
        let media_type = item.media_type.clone();
        let id = item.id;
        self.detail = Some(DetailState {
            stub: item,
            detail: None,
            loading: true,
            selected_season: 1,
            episodes: Vec::new(),
            loading_episodes: false,
            selected_episode: None,
            streams: Vec::new(),
            loading_streams: true,
            filter: StreamFilter::All,
            entered_at: Instant::now(),
            autoplay_when_ready: autoplay,
        });
        self.screen = Screen::Detail;

        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine.get_media_detail(&media_type, id).await {
                    Ok(detail) => {
                        let imdb_id = detail.imdb_id.clone();
                        let first_season = detail
                            .seasons
                            .iter()
                            .find(|s| s.season_number >= 1)
                            .map(|s| s.season_number);
                        let _ = tx.send(EngineEvent::DetailLoaded(detail));
                        ctx.request_repaint();

                        if media_type == "tv" {
                            if let Some(snum) = first_season {
                                if let Ok(eps) = engine.get_season_episodes(id, snum).await {
                                    let first_ep = eps.first().map(|e| e.episode_number);
                                    let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(id, snum, eps));
                                    ctx.request_repaint();
                                    if let (Some(imdb), Some(ep_num)) = (imdb_id, first_ep) {
                                        if let Ok(streams) = engine
                                            .resolve_streams("tv", &imdb, Some(snum), Some(ep_num))
                                            .await
                                        {
                                            let key = format!("tv:{imdb}:{snum}:{ep_num}");
                                            let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                            ctx.request_repaint();
                                        }
                                    }
                                }
                            }
                        } else if let Some(imdb) = imdb_id {
                            if let Ok(streams) =
                                engine.resolve_streams("movie", &imdb, None, None).await
                            {
                                let key = format!("movie:{imdb}");
                                let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                ctx.request_repaint();
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::EngineError(e.to_string()));
                        ctx.request_repaint();
                    }
                }
            });
        }
    }

    pub fn load_season(&mut self, tv_id: u64, season_number: u32, ctx: &egui::Context) {
        if let Some(d) = self.detail.as_mut() {
            d.selected_season = season_number;
            d.loading_episodes = true;
            d.episodes.clear();
        }
        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                if let Ok(eps) = engine.get_season_episodes(tv_id, season_number).await {
                    let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(tv_id, season_number, eps));
                    ctx.request_repaint();
                }
            });
        }
    }

    pub fn select_episode_and_resolve(&mut self, ep: EpisodeItem, autoplay: bool, ctx: &egui::Context) {
        let imdb = self
            .detail
            .as_ref()
            .and_then(|d| d.detail.as_ref())
            .and_then(|d| d.imdb_id.clone());
        if let Some(d) = self.detail.as_mut() {
            d.selected_episode = Some(ep.clone());
            d.loading_streams = true;
            d.streams.clear();
            d.autoplay_when_ready = autoplay;
        }
        if let (Some(engine), Some(imdb)) = (self.engine.clone(), imdb) {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine
                    .resolve_streams("tv", &imdb, Some(ep.season_number), Some(ep.episode_number))
                    .await
                {
                    Ok(streams) => {
                        let key = format!("tv:{imdb}:{}:{}", ep.season_number, ep.episode_number);
                        let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
        }
    }

    pub fn start_playback(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        source: StreamSource,
        all_sources: Vec<StreamSource>,
        ctx: &egui::Context,
    ) {
        if let Some(mpv) = &self.mpv {
            mpv.stop();
        }

        let season = episode.as_ref().map(|e| e.season_number);
        let ep_num = episode.as_ref().map(|e| e.episode_number);
        self.store.record_watch(item.clone(), season, ep_num, 0.0, 0.0);

        let info_hash = source.info_hash.clone();
        let file_idx = source.file_idx;
        let trackers = source.trackers.clone();

        self.player = Some(PlayerState {
            item,
            episode,
            active_source: source,
            available_sources: all_sources,
            stream_info: None,
            stream_error: None,
            mpv_loaded_url: None,
            snapshot: PlaybackSnapshot {
                volume: 100.0,
                buffering: true,
                idle: true,
                ..Default::default()
            },
            last_poll: Instant::now(),
            last_stats_poll: Instant::now(),
            last_mouse_move: Instant::now(),
            last_pointer_pos: None,
            osd_alpha: 1.0,
            scrub_spring: Spring::new(0.0, 320.0, 28.0),
            drawer: PlayerDrawer::None,
            drawer_opened_at: Instant::now(),
            center_flash: None,
            is_fullscreen: false,
            entered_at: Instant::now(),
            last_history_save: Instant::now(),
        });
        self.screen = Screen::Player;

        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine.start_stream(&info_hash, file_idx, &trackers).await {
                    Ok(info) => {
                        let _ = tx.send(EngineEvent::StreamStarted(info));
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
        }
    }

    pub fn close_player(&mut self, ctx: &egui::Context) {
        if let Some(mpv) = &self.mpv {
            mpv.stop();
        }
        if let Some(p) = self.player.take() {
            if p.is_fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            if p.snapshot.duration > 10.0 {
                self.store.record_watch(
                    p.item,
                    p.episode.as_ref().map(|e| e.season_number),
                    p.episode.as_ref().map(|e| e.episode_number),
                    p.snapshot.time_pos,
                    p.snapshot.duration,
                );
            }
            if let (Some(engine), Some(info)) = (self.engine.clone(), p.stream_info) {
                self.runtime.spawn(async move {
                    let _ = engine.stop_stream(&info.info_hash).await;
                });
            }
        }
        self.screen = if self.detail.is_some() {
            Screen::Detail
        } else {
            Screen::Home
        };
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                EngineEvent::EngineReady(e) => {
                    self.engine = Some(e);
                }
                EngineEvent::EngineError(err) => {
                    self.loading_home = false;
                    self.engine_error = Some(err);
                }
                EngineEvent::HomeLoaded(feed) => {
                    self.home_feed = Some(feed);
                    self.loading_home = false;
                }
                EngineEvent::SearchLoaded(query, items) => {
                    if query == self.search_query.trim() {
                        self.search_results = items;
                        self.searching = false;
                    }
                }
                EngineEvent::DetailLoaded(detail) => {
                    if let Some(d) = self.detail.as_mut() {
                        if d.stub.id == detail.id {
                            if let Some(first) = detail.seasons.iter().find(|s| s.season_number >= 1) {
                                d.selected_season = first.season_number;
                                d.loading_episodes = true;
                            }
                            d.detail = Some(detail);
                            d.loading = false;
                        }
                    }
                }
                EngineEvent::SeasonEpisodesLoaded(tv_id, season, eps) => {
                    if let Some(d) = self.detail.as_mut() {
                        if d.stub.id == tv_id && d.selected_season == season {
                            if d.selected_episode.is_none() {
                                d.selected_episode = eps.first().cloned();
                            }
                            d.episodes = eps;
                            d.loading_episodes = false;
                        }
                    }
                }
                EngineEvent::StreamsLoaded(_key, streams) => {
                    let mut autoplay_payload = None;
                    if let Some(d) = self.detail.as_mut() {
                        d.streams = streams.clone();
                        d.loading_streams = false;
                        if d.autoplay_when_ready {
                            d.autoplay_when_ready = false;
                            if let Some(best) = streams.first().cloned() {
                                autoplay_payload = Some((
                                    d.stub.clone(),
                                    d.selected_episode.clone(),
                                    best,
                                    streams,
                                ));
                            }
                        }
                    }
                    if let Some((item, ep, best, all)) = autoplay_payload {
                        self.start_playback(item, ep, best, all, ctx);
                    }
                }
                EngineEvent::StreamStarted(info) => {
                    if let Some(p) = self.player.as_mut() {
                        if p.active_source.info_hash == info.info_hash {
                            let url = info.stream_url.clone();
                            p.stream_info = Some(info);
                            if p.mpv_loaded_url.as_deref() != Some(&url) {
                                if let Some(mpv) = &self.mpv {
                                    mpv.load_url(&url);
                                }
                                p.mpv_loaded_url = Some(url);
                            }
                        }
                    }
                }
                EngineEvent::StreamStats(info) => {
                    if let Some(p) = self.player.as_mut() {
                        if p.active_source.info_hash == info.info_hash {
                            p.stream_info = Some(info);
                        }
                    }
                }
                EngineEvent::StreamError(err) => {
                    if let Some(p) = self.player.as_mut() {
                        p.stream_error = Some(err);
                    }
                }
            }
        }
    }

    fn poll_search_debounce(&mut self, ctx: &egui::Context) {
        if let Some(edited_at) = self.last_search_edit {
            let trimmed = self.search_query.trim().to_owned();
            if trimmed.is_empty() {
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
            } else if edited_at.elapsed().as_millis() >= 280 && trimmed != self.last_sent_search {
                self.last_search_edit = None;
                self.last_sent_search = trimmed.clone();
                self.searching = true;
                if let Some(engine) = self.engine.clone() {
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    self.runtime.spawn(async move {
                        if let Ok(items) = engine.search_media(&trimmed, 1).await {
                            let _ = tx.send(EngineEvent::SearchLoaded(trimmed, items));
                            ctx.request_repaint();
                        }
                    });
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Keyboard actions execute immediately with zero animation delay (Emil Kowalski rule).
        let text_focused = ctx.wants_keyboard_input();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            match self.screen {
                Screen::Player => {
                    if let Some(p) = self.player.as_mut() {
                        if p.drawer != PlayerDrawer::None {
                            p.drawer = PlayerDrawer::None;
                        } else {
                            self.close_player(ctx);
                        }
                    }
                }
                Screen::Detail => {
                    self.screen = Screen::Home;
                }
                Screen::Home => {
                    if !self.search_query.is_empty() {
                        self.search_query.clear();
                        self.search_results.clear();
                    }
                }
            }
            return;
        }

        if text_focused {
            return;
        }

        match self.screen {
            Screen::Home => {
                if ctx.input(|i| i.key_pressed(egui::Key::Slash)) {
                    self.focus_search = true;
                }
            }
            Screen::Player => {
                let mut wake_osd = false;
                if ctx.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::K)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.toggle_pause();
                    }
                    if let Some(p) = self.player.as_mut() {
                        let next_paused = !p.snapshot.paused;
                        p.snapshot.paused = next_paused;
                        p.center_flash = Some((if next_paused { "⏸" } else { "▶" }, Instant::now()));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::J)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_relative(-10.0);
                    }
                    if let Some(p) = self.player.as_mut() {
                        p.center_flash = Some(("↺ 10s", Instant::now()));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::L)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_relative(10.0);
                    }
                    if let Some(p) = self.player.as_mut() {
                        p.center_flash = Some(("↻ 10s", Instant::now()));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.toggle_mute();
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::F11)) {
                    if let Some(p) = self.player.as_mut() {
                        p.is_fullscreen = !p.is_fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(p.is_fullscreen));
                    }
                    wake_osd = true;
                }
                if wake_osd {
                    if let Some(p) = self.player.as_mut() {
                        p.last_mouse_move = Instant::now();
                    }
                }
            }
            Screen::Detail => {}
        }
    }
}

impl eframe::App for VelvetApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(mpv) = self.mpv.as_mut() {
            mpv.ensure_registered(frame);
        }

        self.images.poll(ctx);
        self.poll_events(ctx);
        self.poll_search_debounce(ctx);
        self.handle_shortcuts(ctx);

        // Render embedded libmpv video frame directly into OpenGL FBO when in Player screen
        if matches!(self.screen, Screen::Player) {
            let screen_rect = ctx.screen_rect();
            let ppp = ctx.pixels_per_point();
            let px_w = (screen_rect.width() * ppp).round() as i32;
            let px_h = (screen_rect.height() * ppp).round() as i32;
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(if matches!(self.screen, Screen::Player) {
                egui::Color32::BLACK
            } else {
                Palette::CANVAS
            }))
            .show(ctx, |ui| match self.screen {
                Screen::Home => ui::home::render_home(self, ui),
                Screen::Detail => ui::detail::render_detail(self, ui),
                Screen::Player => ui::player::render_player(self, ui),
            });
    }
}