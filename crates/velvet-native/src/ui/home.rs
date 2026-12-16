use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{
    AnimeKind, AnimeSeason, CatalogRow, HomeFeed, HomeRowKind, MediaItem, PersonalizedHomeFeed,
    RowSource,
};

use crate::app::{NavTab, VelvetApp};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{cover_uv, cover_uv_biased};
use crate::ui::browse::BrowseMediaType;

/// State for the 700ms dwell hover-expand preview card + pool-of-1 muted trailer preview.
pub struct HoverPreviewState {
    pub hovered_key: Option<(String, u64)>,
    pub hovered_since: Option<Instant>,
    pub active_item: Option<MediaItem>,
    pub active_rect: Option<Rect>,
    pub open_anim: f32, // 0.0..=1.0, 220ms ease-out (150ms opacity-only under reduced motion)
    pub trailer_requested_for: Option<(String, u64)>,
}

impl Default for HoverPreviewState {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverPreviewState {
    pub fn new() -> Self {
        Self {
            hovered_key: None,
            hovered_since: None,
            active_item: None,
            active_rect: None,
            open_anim: 0.0,
            trailer_requested_for: None,
        }
    }

    pub fn clear(&mut self) {
        self.hovered_key = None;
        self.hovered_since = None;
        self.active_item = None;
        self.active_rect = None;
        self.open_anim = 0.0;
        self.trailer_requested_for = None;
    }
}
use crate::motion::{
    Spring, animate_exp_bool, ease_out_quint, exp_decay, fade_duration, is_reduced_motion,
    stagger_progress,
};
use crate::storage::HistoryEntry;
use crate::theme::{
    GUTTER_X, HARBOR_HAIRLINE, HARBOR_SURFACE, LayoutScale, Palette, Radius, cinema_button,
    font_bold, font_regular, lerp_color,
    measure_badge, padded_section, paint_badge, paint_elevation_shadow, paint_horizontal_gradient,
    paint_rounded_image, paint_skeleton_rect, paint_vertical_gradient,
    paint_vertical_gradient_rounded, render_home_skeleton, truncate_chars, with_alpha,
};

pub fn render_home(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let live_accent = app.accent_color();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_accent"), live_accent));

    if !app.settings_page.harbor.show_anime_tab && app.nav_tab == NavTab::Anime {
        app.nav_tab = NavTab::Home;
        app.nav_tab_changed_at = Instant::now();
        app.hero_idx = 0;
        app.hero_prev_idx = None;
    }

    let is_searching_now = !app.search_query.trim().is_empty();
    if !is_searching_now && app.engine.is_some() && app.nav_tab == NavTab::Anime {
        app.ensure_anime_loaded(&ctx);
    }

    let scroll_salt_key: u8 = if is_searching_now {
        255
    } else {
        app.nav_tab as u8
    };
    let scroll_reset_key = egui::Id::new("home_scroll_reset_top");
    let reset_scroll_top = ctx.data_mut(|d| {
        let v = d.get_temp::<bool>(scroll_reset_key).unwrap_or(false);
        if v {
            d.insert_temp(scroll_reset_key, false);
        }
        v
    });

    let scroll_out = crate::theme::with_floating_cinema_scrollbar(ui, |ui| {
        let mut area = egui::ScrollArea::vertical()
            .id_salt(("home_scroll", scroll_salt_key))
            .auto_shrink([false, false]);
        if reset_scroll_top {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            let is_searching = !app.search_query.trim().is_empty();
            let home_entry_key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                is_searching.hash(&mut h);
                (app.nav_tab as u8).hash(&mut h);
                h.finish()
            };
            let (entry_alpha, entry_y) = crate::theme::page_entry_progress(
                &ctx,
                egui::Id::new("page_entry_home"),
                home_entry_key,
                0.20,
            );
            ui.multiply_opacity(entry_alpha);
            if entry_y > 0.01 {
                ui.add_space(entry_y);
            }

            if is_searching {
                ui.add_space(92.0);
                render_search_results(app, ui, dt);
            } else if app.nav_tab == NavTab::MyList {
                ui.add_space(92.0);
                render_my_list_grid(app, ui, dt);
            } else if app.loading_home && app.home_feed.is_none() {
                render_home_skeleton(ui, full_rect.width());
            } else if app.home_feed.is_none() && app.home_error.is_some() {
                let err = app.home_error.clone().unwrap_or_default();
                render_home_error_card(app, ui, full_rect, &err);
            } else if let Some(err) = app.engine_error.clone() {
                ui.add_space(140.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Could not initialize Velvet")
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_regular(13.0))
                            .color(Palette::INK_SECONDARY),
                    );
                });
            } else if let Some(feed) = app.home_feed.clone() {
                let pfeed_opt = if app.nav_tab == NavTab::Home {
                    app.personalized_feed
                        .clone()
                        .filter(|pf| !pf.rows.is_empty())
                } else {
                    None
                };

                let hero_pool = if app.nav_tab == NavTab::Anime {
                    collect_anime_hero_pool(
                        &app.anime_rows,
                        &app.anime_grid_items,
                        &feed,
                        &app.hidden_keys,
                    )
                } else if let Some(ref pfeed) = pfeed_opt {
                    collect_personalized_hero_pool(pfeed, &feed, &app.hidden_keys)
                } else {
                    dedup_filter_hidden(&collect_hero_pool(&feed, app.nav_tab), &app.hidden_keys)
                };
                if !hero_pool.is_empty() {
                    render_hero_banner(app, ui, &hero_pool, full_rect.width(), dt);
                }

                ui.add_space(24.0);

                let lang = app.app_language().to_owned();
                match app.nav_tab {
                    NavTab::Home => {
                        if let Some(pfeed) = pfeed_opt {
                            render_personalized_home_rows(app, ui, &pfeed, &feed, dt);
                        } else {
                            let mut first_rail = true;
                            let mut row_gap = |ui: &mut egui::Ui| {
                                if !first_rail {
                                    ui.add_space(28.0);
                                }
                                first_rail = false;
                            };
                            let mut seen_leading: HashSet<(String, u64)> = HashSet::new();

                            let cw_entries: Vec<HistoryEntry> = app
                                .store
                                .history
                                .iter()
                                .filter(|h| !is_hidden(&app.hidden_keys, &h.item))
                                .cloned()
                                .collect();
                            if !cw_entries.is_empty() {
                                row_gap(ui);
                                render_continue_watching_rail(app, ui, &cw_entries, dt);
                            }

                            let t_all = demote_seen_leading(
                                dedup_filter_hidden(&feed.trending_all, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            if !t_all.is_empty() {
                                row_gap(ui);
                                if app.settings_page.harbor.show_top10_row {
                                    render_top10_rail(
                                        app,
                                        ui,
                                        crate::i18n::tr(&lang, "home.trending_now"),
                                        &t_all,
                                        dt,
                                    );
                                } else {
                                    render_paginated_media_rail(
                                        app,
                                        ui,
                                        "home_trending_now",
                                        crate::i18n::tr(&lang, "home.trending_now"),
                                        None,
                                        &t_all,
                                        RowSource::TrendingAll,
                                        dt,
                                    );
                                }
                            }

                            let pop_movies_src = if !feed.popular_movies.is_empty() {
                                &feed.popular_movies
                            } else {
                                &feed.trending_movies
                            };
                            let pop_tv_src = if !feed.popular_tv.is_empty() {
                                &feed.popular_tv
                            } else {
                                &feed.trending_tv
                            };

                            let pop_movies = demote_seen_leading(
                                dedup_filter_hidden(pop_movies_src, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let pop_tv = demote_seen_leading(
                                dedup_filter_hidden(pop_tv_src, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let anime_merged = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[&feed.anime_tv, &feed.anime_movies],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let action_thriller = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[&feed.action_movies, &feed.thriller_movies],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let scifi_fantasy = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[
                                        &feed.scifi_movies,
                                        &feed.fantasy_adventure_movies,
                                        &feed.scifi_fantasy_tv,
                                    ],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let medieval_fantasy = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[&feed.medieval_fantasy_movies, &feed.medieval_fantasy_tv],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let crime_drama_tv = demote_seen_leading(
                                dedup_filter_hidden(&feed.crime_drama_tv, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let kdrama_intl = demote_seen_leading(
                                dedup_filter_hidden(&feed.kdrama_intl_tv, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let comedy = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[&feed.comedy_movies, &feed.comedy_tv],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let classics = demote_seen_leading(
                                dedup_filter_hidden(&feed.classics_movies, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let intl_cinema = demote_seen_leading(
                                dedup_filter_hidden(&feed.international_movies, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let tr_movies = demote_seen_leading(
                                dedup_filter_hidden(&feed.top_rated_movies, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let miniseries = demote_seen_leading(
                                dedup_filter_hidden(&feed.miniseries_tv, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let docs = demote_seen_leading(
                                merge_dedup_filter_hidden(
                                    &[&feed.documentary_movies, &feed.docuseries_tv],
                                    &app.hidden_keys,
                                ),
                                &mut seen_leading,
                                6,
                            );
                            let tr_tv = demote_seen_leading(
                                dedup_filter_hidden(&feed.top_rated_tv, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );
                            let now_pl = demote_seen_leading(
                                dedup_filter_hidden(&feed.now_playing, &app.hidden_keys),
                                &mut seen_leading,
                                6,
                            );

                            for (rail_id, title, items, source) in [
                                (
                                    "home_popular_movies",
                                    crate::i18n::tr(&lang, "home.popular_movies"),
                                    &pop_movies,
                                    RowSource::PopularMovies,
                                ),
                                (
                                    "home_popular_tv",
                                    crate::i18n::tr(&lang, "home.popular_tv_shows"),
                                    &pop_tv,
                                    RowSource::PopularTv,
                                ),
                                (
                                    "home_anime_animation",
                                    crate::i18n::tr(&lang, "home.anime_animation"),
                                    &anime_merged,
                                    RowSource::AnimePopular {
                                        kind: AnimeKind::Seasons,
                                        year: None,
                                        season: AnimeSeason::All,
                                    },
                                ),
                                (
                                    "home_action_thriller",
                                    crate::i18n::tr(&lang, "home.action_thriller"),
                                    &action_thriller,
                                    RowSource::DiscoverMovie { genre_id: 28 },
                                ),
                                (
                                    "home_scifi_fantasy",
                                    crate::i18n::tr(&lang, "home.scifi_fantasy"),
                                    &scifi_fantasy,
                                    RowSource::DiscoverMovie { genre_id: 878 },
                                ),
                                (
                                    "home_medieval_fantasy",
                                    crate::i18n::tr(&lang, "home.medieval_fantasy"),
                                    &medieval_fantasy,
                                    RowSource::MedievalFantasyMovies,
                                ),
                                (
                                    "home_crime_drama_tv",
                                    crate::i18n::tr(&lang, "home.crime_drama"),
                                    &crime_drama_tv,
                                    RowSource::DiscoverTv { genre_id: 80 },
                                ),
                                (
                                    "home_kdrama_intl_tv",
                                    crate::i18n::tr(&lang, "home.kdrama_intl"),
                                    &kdrama_intl,
                                    RowSource::KdramaIntlTv,
                                ),
                                (
                                    "home_comedy",
                                    crate::i18n::tr(&lang, "home.comedy"),
                                    &comedy,
                                    RowSource::DiscoverMovie { genre_id: 35 },
                                ),
                                (
                                    "home_classics",
                                    crate::i18n::tr(&lang, "home.classics"),
                                    &classics,
                                    RowSource::ClassicsMovies,
                                ),
                                (
                                    "home_intl_cinema",
                                    crate::i18n::tr(&lang, "home.intl_cinema"),
                                    &intl_cinema,
                                    RowSource::InternationalMovies,
                                ),
                                (
                                    "home_top_rated_movies",
                                    crate::i18n::tr(&lang, "home.top_rated"),
                                    &tr_movies,
                                    RowSource::TopRatedMovies,
                                ),
                                (
                                    "home_miniseries",
                                    crate::i18n::tr(&lang, "home.miniseries"),
                                    &miniseries,
                                    RowSource::MiniseriesTv,
                                ),
                                (
                                    "home_documentaries",
                                    crate::i18n::tr(&lang, "home.documentaries"),
                                    &docs,
                                    RowSource::DiscoverMovie { genre_id: 99 },
                                ),
                                (
                                    "home_top_rated_tv",
                                    crate::i18n::tr(&lang, "detail.critically_acclaimed"),
                                    &tr_tv,
                                    RowSource::TopRatedTv,
                                ),
                                (
                                    "home_latest_releases",
                                    crate::i18n::tr(&lang, "home.latest_releases"),
                                    &now_pl,
                                    RowSource::NowPlayingMovies,
                                ),
                            ] {
                                if !items.is_empty() {
                                    row_gap(ui);
                                    render_paginated_media_rail(
                                        app, ui, rail_id, title, None, items, source, dt,
                                    );
                                }
                            }
                        }
                    }
                    NavTab::Movies => {
                        let mut first_rail = true;
                        let mut row_gap = |ui: &mut egui::Ui| {
                            if !first_rail {
                                ui.add_space(28.0);
                            }
                            first_rail = false;
                        };
                        let mut seen_leading: HashSet<(String, u64)> = HashSet::new();

                        let t_movies = demote_seen_leading(
                            dedup_filter_hidden(&feed.trending_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        if app.settings_page.harbor.show_top10_row && !t_movies.is_empty() {
                            row_gap(ui);
                            render_top10_rail(
                                app,
                                ui,
                                crate::i18n::tr(&lang, "home.top10_movies"),
                                &t_movies,
                                dt,
                            );
                        }

                        let pop_movies = demote_seen_leading(
                            dedup_filter_hidden(&feed.popular_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let now_pl = demote_seen_leading(
                            dedup_filter_hidden(&feed.now_playing, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let action_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.action_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let thriller_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.thriller_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let scifi_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.scifi_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let medieval_fantasy_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.medieval_fantasy_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let fantasy_adv_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.fantasy_adventure_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let comedy_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.comedy_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let drama_crime_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.drama_crime_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let romance_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.romance_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let horror_mystery_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.horror_mystery_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let classics_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.classics_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let intl_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.international_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let doc_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.documentary_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let anime_m = demote_seen_leading(
                            dedup_filter_hidden(&feed.anime_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let tr_movies = demote_seen_leading(
                            dedup_filter_hidden(&feed.top_rated_movies, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );

                        for (rail_id, title, items, source) in [
                            (
                                "movies_popular",
                                crate::i18n::tr(&lang, "home.popular_movies"),
                                &pop_movies,
                                RowSource::PopularMovies,
                            ),
                            (
                                "movies_latest",
                                crate::i18n::tr(&lang, "home.latest_releases"),
                                &now_pl,
                                RowSource::NowPlayingMovies,
                            ),
                            (
                                "movies_action",
                                crate::i18n::tr(&lang, "home.action_adventure"),
                                &action_m,
                                RowSource::DiscoverMovie { genre_id: 28 },
                            ),
                            (
                                "movies_thriller",
                                crate::i18n::tr(&lang, "home.thriller_psych"),
                                &thriller_m,
                                RowSource::DiscoverMovie { genre_id: 53 },
                            ),
                            (
                                "movies_scifi",
                                crate::i18n::tr(&lang, "home.scifi_fantasy"),
                                &scifi_m,
                                RowSource::DiscoverMovie { genre_id: 878 },
                            ),
                            (
                                "movies_medieval_fantasy",
                                crate::i18n::tr(&lang, "home.medieval_fantasy"),
                                &medieval_fantasy_m,
                                RowSource::MedievalFantasyMovies,
                            ),
                            (
                                "movies_fantasy_adv",
                                crate::i18n::tr(&lang, "home.epic_adventure"),
                                &fantasy_adv_m,
                                RowSource::DiscoverMovie { genre_id: 12 },
                            ),
                            (
                                "movies_comedy",
                                crate::i18n::tr(&lang, "home.comedy"),
                                &comedy_m,
                                RowSource::DiscoverMovie { genre_id: 35 },
                            ),
                            (
                                "movies_drama_crime",
                                crate::i18n::tr(&lang, "home.drama_crime"),
                                &drama_crime_m,
                                RowSource::DiscoverMovie { genre_id: 18 },
                            ),
                            (
                                "movies_romance",
                                crate::i18n::tr(&lang, "home.romance"),
                                &romance_m,
                                RowSource::DiscoverMovie { genre_id: 10749 },
                            ),
                            (
                                "movies_horror_mystery",
                                crate::i18n::tr(&lang, "home.horror_mystery"),
                                &horror_mystery_m,
                                RowSource::DiscoverMovie { genre_id: 27 },
                            ),
                            (
                                "movies_classics",
                                crate::i18n::tr(&lang, "home.classics"),
                                &classics_m,
                                RowSource::ClassicsMovies,
                            ),
                            (
                                "movies_intl",
                                crate::i18n::tr(&lang, "home.intl_cinema"),
                                &intl_m,
                                RowSource::InternationalMovies,
                            ),
                            (
                                "movies_doc",
                                crate::i18n::tr(&lang, "home.documentaries"),
                                &doc_m,
                                RowSource::DiscoverMovie { genre_id: 99 },
                            ),
                            (
                                "movies_anime",
                                crate::i18n::tr(&lang, "home.anime_movies"),
                                &anime_m,
                                RowSource::DiscoverMovie { genre_id: 16 },
                            ),
                            (
                                "movies_top_rated",
                                crate::i18n::tr(&lang, "home.top_rated"),
                                &tr_movies,
                                RowSource::TopRatedMovies,
                            ),
                        ] {
                            if !items.is_empty() {
                                row_gap(ui);
                                render_paginated_media_rail(
                                    app, ui, rail_id, title, None, items, source, dt,
                                );
                            }
                        }
                    }
                    NavTab::Tv => {
                        let mut first_rail = true;
                        let mut row_gap = |ui: &mut egui::Ui| {
                            if !first_rail {
                                ui.add_space(28.0);
                            }
                            first_rail = false;
                        };
                        let mut seen_leading: HashSet<(String, u64)> = HashSet::new();

                        let t_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.trending_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        if app.settings_page.harbor.show_top10_row && !t_tv.is_empty() {
                            row_gap(ui);
                            render_top10_rail(
                                app,
                                ui,
                                crate::i18n::tr(&lang, "home.top10_tv"),
                                &t_tv,
                                dt,
                            );
                        }

                        let pop_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.popular_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let crime_drama_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.crime_drama_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let thriller_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.thriller_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let scifi_fantasy_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.scifi_fantasy_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let medieval_fantasy_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.medieval_fantasy_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let action_adv_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.action_adventure_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let comedy_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.comedy_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let mystery_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.mystery_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let kdrama_intl_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.kdrama_intl_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let miniseries_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.miniseries_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let docuseries_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.docuseries_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let anime_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.anime_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );
                        let tr_tv = demote_seen_leading(
                            dedup_filter_hidden(&feed.top_rated_tv, &app.hidden_keys),
                            &mut seen_leading,
                            6,
                        );

                        for (rail_id, title, items, source) in [
                            (
                                "tv_popular",
                                crate::i18n::tr(&lang, "home.popular_tv_shows"),
                                &pop_tv,
                                RowSource::PopularTv,
                            ),
                            (
                                "tv_crime_drama",
                                crate::i18n::tr(&lang, "home.crime_drama"),
                                &crime_drama_tv,
                                RowSource::DiscoverTv { genre_id: 80 },
                            ),
                            (
                                "tv_thriller",
                                crate::i18n::tr(&lang, "home.gritty_thrillers"),
                                &thriller_tv,
                                RowSource::OnTheAirTv,
                            ),
                            (
                                "tv_scifi_fantasy",
                                crate::i18n::tr(&lang, "home.scifi_fantasy"),
                                &scifi_fantasy_tv,
                                RowSource::DiscoverTv { genre_id: 10765 },
                            ),
                            (
                                "tv_medieval_fantasy",
                                crate::i18n::tr(&lang, "home.medieval_fantasy"),
                                &medieval_fantasy_tv,
                                RowSource::MedievalFantasyTv,
                            ),
                            (
                                "tv_action_adv",
                                crate::i18n::tr(&lang, "home.action_adventure"),
                                &action_adv_tv,
                                RowSource::DiscoverTv { genre_id: 10759 },
                            ),
                            (
                                "tv_comedy",
                                crate::i18n::tr(&lang, "home.comedy_series"),
                                &comedy_tv,
                                RowSource::DiscoverTv { genre_id: 35 },
                            ),
                            (
                                "tv_mystery",
                                crate::i18n::tr(&lang, "home.mystery_suspense"),
                                &mystery_tv,
                                RowSource::DiscoverTv { genre_id: 9648 },
                            ),
                            (
                                "tv_kdrama_intl",
                                crate::i18n::tr(&lang, "home.kdrama_world"),
                                &kdrama_intl_tv,
                                RowSource::KdramaIntlTv,
                            ),
                            (
                                "tv_miniseries",
                                crate::i18n::tr(&lang, "home.miniseries"),
                                &miniseries_tv,
                                RowSource::MiniseriesTv,
                            ),
                            (
                                "tv_docuseries",
                                crate::i18n::tr(&lang, "home.docuseries"),
                                &docuseries_tv,
                                RowSource::DiscoverTv { genre_id: 99 },
                            ),
                            (
                                "tv_anime",
                                crate::i18n::tr(&lang, "home.anime_series"),
                                &anime_tv,
                                RowSource::DiscoverTv { genre_id: 16 },
                            ),
                            (
                                "tv_top_rated",
                                crate::i18n::tr(&lang, "home.top_rated"),
                                &tr_tv,
                                RowSource::TopRatedTv,
                            ),
                        ] {
                            if !items.is_empty() {
                                row_gap(ui);
                                render_paginated_media_rail(
                                    app, ui, rail_id, title, None, items, source, dt,
                                );
                            }
                        }
                    }
                    NavTab::Anime => {
                        render_anime_tab(app, ui, dt);
                    }
                    NavTab::MyList => {}
                }

                ui.add_space(56.0);
            }
        })
    });

    app.home_scroll_y = scroll_out.state.offset.y;
    let near_bottom = scroll_out.content_size.y > 0.0
        && scroll_out.state.offset.y + scroll_out.inner_rect.height()
            >= scroll_out.content_size.y - 650.0;
    if !is_searching_now
        && near_bottom
        && app.home_feed.is_some()
        && app.nav_tab == NavTab::Anime
        && app.is_anime_filtered()
        && !app.anime_loading
        && (!app.anime_rows.is_empty() || !app.anime_grid_items.is_empty())
    {
        app.load_more_anime_page(&ctx);
    }
    render_hover_preview_card(app, &ctx, dt);
    render_top_navbar(app, &ctx, full_rect, dt);
}

fn render_home_error_card(app: &mut VelvetApp, ui: &mut egui::Ui, full_rect: Rect, err: &str) {
    let card_w = (full_rect.width() - 48.0).clamp(300.0, 460.0);
    let top_space = ((full_rect.height() - 240.0) * 0.42).max(110.0);
    ui.add_space(top_space);
    ui.vertical_centered(|ui| {
        egui::Frame::NONE
            .fill(HARBOR_SURFACE)
            .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .inner_margin(egui::Margin::symmetric(28, 26))
            .show(ui, |ui| {
                ui.set_width(card_w - 56.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Couldn't load catalog")
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_regular(13.5))
                            .color(Palette::INK_SECONDARY),
                    );
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        let total_w = 132.0 + 10.0 + 132.0;
                        let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
                        ui.add_space(pad);
                        if cinema_button(
                            ui,
                            "home_error_retry",
                            Some(Icon::Refresh),
                            "Retry",
                            true,
                            Vec2::new(132.0, 40.0),
                        )
                        .clicked()
                        {
                            app.retry_home();
                        }
                        ui.add_space(10.0);
                        if cinema_button(
                            ui,
                            "home_error_settings",
                            Some(Icon::Settings),
                            "Settings",
                            false,
                            Vec2::new(132.0, 40.0),
                        )
                        .clicked()
                        {
                            app.open_settings();
                            app.settings_page.section =
                                crate::ui::settings::SettingsSection::SourcesLibrary;
                            app.settings_page.active_sub_item = Some("library_cards");
                            app.settings_page
                                .collapsed_categories
                                .remove(&crate::ui::settings::SettingsSection::SourcesLibrary);
                        }
                    });
                });
            });
    });
}

fn render_top_navbar(app: &mut VelvetApp, ctx: &egui::Context, full_rect: Rect, dt: f32) {
    let nav_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 68.0));
    let scroll_t = (app.home_scroll_y / 80.0).clamp(0.0, 1.0);

    egui::Area::new(egui::Id::new("velvet_top_nav"))
        .fixed_pos(nav_rect.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let painter = ui.painter();
            // Smooth transition from top gradient to solid GLASS_BG + 28px soft edge feather (no harsh 1px line)
            if scroll_t < 0.99 {
                paint_vertical_gradient(
                    painter,
                    nav_rect,
                    Color32::from_rgba_unmultiplied(10, 10, 13, (235.0 * (1.0 - scroll_t)) as u8),
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    14,
                );
            }
            if scroll_t > 0.01 {
                painter.rect_filled(nav_rect, 0.0, with_alpha(Palette::GLASS_BG, scroll_t));
                let feather_rect = Rect::from_min_size(
                    Pos2::new(nav_rect.left(), nav_rect.bottom()),
                    Vec2::new(nav_rect.width(), 28.0),
                );
                paint_vertical_gradient(
                    painter,
                    feather_rect,
                    Color32::from_rgba_unmultiplied(16, 16, 20, (148.0 * scroll_t) as u8),
                    Color32::from_rgba_unmultiplied(16, 16, 20, 0),
                    12,
                );
            }

            let mut active_tab_rect: Option<Rect> = None;

            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(nav_rect.shrink2(Vec2::new(GUTTER_X, 14.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        let nav_accent = app.accent_color();
                        let nav_lang = app.app_language().to_owned();
                        let logo_resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new("VELVET")
                                    .font(font_bold(24.0))
                                    .color(nav_accent)
                                    .extra_letter_spacing(2.4),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if logo_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if logo_resp.clicked() {
                            if app.nav_tab != NavTab::Home {
                                app.nav_tab = NavTab::Home;
                                app.nav_tab_changed_at = Instant::now();
                                app.hero_idx = 0;
                                app.hero_prev_idx = None;
                                app.hero_switched_at = Instant::now();
                                app.hero_last_auto_at = Instant::now();
                            } else {
                                ctx.data_mut(|d| {
                                    d.insert_temp(egui::Id::new("home_scroll_reset_top"), true);
                                });
                            }
                            app.search_query.clear();
                            app.search_results.clear();
                        }

                        ui.add_space(32.0);

                        let mut nav_tabs: Vec<(NavTab, &str, String)> = vec![
                            (
                                NavTab::Home,
                                "nav.home",
                                crate::i18n::tr(&nav_lang, "nav.home").to_owned(),
                            ),
                            (
                                NavTab::Tv,
                                "nav.tv_shows",
                                crate::i18n::tr(&nav_lang, "nav.tv_shows").to_owned(),
                            ),
                            (
                                NavTab::Movies,
                                "nav.movies",
                                crate::i18n::tr(&nav_lang, "nav.movies").to_owned(),
                            ),
                        ];
                        if app.settings_page.harbor.show_anime_tab {
                            nav_tabs.push((
                                NavTab::Anime,
                                "nav.anime",
                                crate::i18n::tr(&nav_lang, "nav.anime").to_owned(),
                            ));
                        }
                        nav_tabs.push((
                            NavTab::MyList,
                            "nav.my_list",
                            crate::i18n::tr(&nav_lang, "nav.my_list").to_owned(),
                        ));

                        for (tab, key, label) in nav_tabs {
                            let active = app.nav_tab == tab && app.search_query.trim().is_empty();
                            let tab_id = ui.make_persistent_id(("nav_tab", key));
                            let prev_hover = ctx.data_mut(|d| d.get_temp::<f32>(tab_id).unwrap_or(0.0));
                            let col = if active {
                                Palette::INK
                            } else {
                                lerp_color(Palette::INK_SECONDARY, Palette::INK, prev_hover)
                            };
                            let resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label)
                                        .font(if active { font_bold(14.0) } else { font_regular(14.0) })
                                        .color(col),
                                )
                                .sense(egui::Sense::click()),
                            );
                            let _ = animate_exp_bool(ctx, tab_id, resp.hovered(), 18.0, 14.0, dt);
                            if active {
                                active_tab_rect = Some(resp.rect);
                            }
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                if app.nav_tab != tab {
                                    app.nav_tab = tab;
                                    app.nav_tab_changed_at = Instant::now();
                                    app.hero_idx = 0;
                                    app.hero_prev_idx = None;
                                    app.hero_switched_at = Instant::now();
                                    app.hero_last_auto_at = Instant::now();
                                    if tab == NavTab::Anime {
                                        app.ensure_anime_loaded(ctx);
                                    }
                                } else {
                                    ctx.data_mut(|d| {
                                        d.insert_temp(egui::Id::new("home_scroll_reset_top"), true);
                                    });
                                }
                                app.search_query.clear();
                                app.search_results.clear();
                            }
                            ui.add_space(20.0);
                        }

                        // "Genres" nav tab -> opens Genre Browse Grid (matches text nav tab style)
                        {
                            let tab_id = ui.make_persistent_id(("nav_tab", "Genres"));
                            let prev_hover = ctx.data_mut(|d| d.get_temp::<f32>(tab_id).unwrap_or(0.0));
                            let col = lerp_color(Palette::INK_SECONDARY, Palette::INK, prev_hover);
                            let resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(crate::i18n::tr(&nav_lang, "nav.genres"))
                                        .font(font_regular(14.0))
                                        .color(col),
                                )
                                .sense(egui::Sense::click()),
                            );
                            let _ = animate_exp_bool(ctx, tab_id, resp.hovered(), 18.0, 14.0, dt);
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                app.hover_preview.clear();
                                app.stop_hover_preview_trailer();
                                app.open_genre_browse(BrowseMediaType::Movie, None);
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut open_settings = false;
                            let profile_act = crate::ui::profiles::render_nav_profile_menu(
                                &mut app.store,
                                &mut app.profile_ui,
                                ui,
                                ctx,
                                &mut open_settings,
                            );
                            if open_settings {
                                app.open_settings();
                            }
                            if profile_act != crate::ui::profiles::ProfileAction::None {
                                app.handle_profile_action(profile_act, ctx);
                            }

                            ui.add_space(12.0);

                            // Responsive Search Bar with Icon::Search + clickable Icon::Close clear button
                            let search_w = (full_rect.width() * 0.20).clamp(185.0, 270.0);
                            let (sbox_rect, _) = ui.allocate_exact_size(
                                Vec2::new(search_w, 34.0),
                                egui::Sense::hover(),
                            );
                            let has_query = !app.search_query.is_empty();
                            ui.painter().rect_filled(
                                sbox_rect,
                                CornerRadius::same(Radius::CONTROL),
                                Color32::from_rgba_unmultiplied(24, 24, 30, 224),
                            );
                            ui.painter().rect_stroke(
                                sbox_rect,
                                CornerRadius::same(Radius::CONTROL),
                                Stroke::new(1.0_f32, Palette::BORDER),
                                egui::StrokeKind::Inside,
                            );

                            let search_ic_rect = Rect::from_center_size(
                                Pos2::new(sbox_rect.left() + 17.0, sbox_rect.center().y),
                                Vec2::splat(14.0),
                            );
                            paint_icon(ui.painter(), search_ic_rect, Icon::Search, Palette::INK_MUTED);

                            let right_pad = if has_query { 30.0 } else { 58.0 };
                            let edit_rect = Rect::from_min_max(
                                Pos2::new(sbox_rect.left() + 30.0, sbox_rect.top() + 3.0),
                                Pos2::new(sbox_rect.right() - right_pad, sbox_rect.bottom() - 3.0),
                            );
                            let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
                            let search_resp = edit_ui.add_sized(
                                edit_rect.size(),
                                egui::TextEdit::singleline(&mut app.search_query)
                                    .frame(false)
                                    .hint_text(crate::i18n::tr(&nav_lang, "nav.search_placeholder"))
                                    .font(font_regular(13.5))
                                    .vertical_align(egui::Align::Center),
                            );
                            if app.focus_search {
                                search_resp.request_focus();
                                app.focus_search = false;
                            }
                            if search_resp.changed() {
                                app.last_search_edit = Some(Instant::now());
                            }

                            if has_query {
                                let clear_id = egui::Id::new("home_search_clear");
                                let clear_rect = Rect::from_center_size(
                                    Pos2::new(sbox_rect.right() - 15.0, sbox_rect.center().y),
                                    Vec2::splat(20.0),
                                );
                                let clear_resp = ui.interact(
                                    clear_rect,
                                    clear_id,
                                    egui::Sense::click(),
                                );
                                let c_hover = animate_exp_bool(ctx, clear_id.with("h"), clear_resp.hovered(), 18.0, 14.0, dt);
                                let c_press = animate_exp_bool(ctx, clear_id.with("p"), clear_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
                                let c_scale = 1.0 - 0.03 * c_press;
                                if clear_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(clear_rect.center(), Vec2::splat(11.0 * c_scale)),
                                    Icon::Close,
                                    lerp_color(Palette::INK_MUTED, Palette::INK, c_hover),
                                );
                                if clear_resp.clicked() {
                                    app.search_query.clear();
                                    app.search_results.clear();
                                    app.searching = false;
                                    app.last_search_edit = None;
                                    app.last_sent_search.clear();
                                }
                            } else {
                                // Subtle clickable Ctrl+K keycap hint -> opens Command Palette
                                let kbd_id = egui::Id::new("home_search_ctrl_k");
                                let kbd_rect = Rect::from_center_size(
                                    Pos2::new(sbox_rect.right() - 29.0, sbox_rect.center().y),
                                    Vec2::new(46.0, 20.0),
                                );
                                let kbd_resp = ui
                                    .interact(kbd_rect, kbd_id, egui::Sense::click())
                                    .on_hover_text("Open Command Palette (Ctrl+K)");
                                let k_hov = animate_exp_bool(ctx, kbd_id.with("h"), kbd_resp.hovered(), 18.0, 14.0, dt);
                                ui.painter().rect_filled(
                                    kbd_rect,
                                    CornerRadius::same(4),
                                    lerp_color(
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                                        k_hov,
                                    ),
                                );
                                ui.painter().rect_stroke(
                                    kbd_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(
                                        1.0_f32,
                                        lerp_color(Palette::BORDER, Palette::BORDER_HOVER, k_hov),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                let k_galley = ui.painter().layout_no_wrap(
                                    "Ctrl+K".to_owned(),
                                    font_bold(10.5),
                                    lerp_color(Palette::INK_MUTED, Palette::INK, k_hov),
                                );
                                ui.painter().galley(
                                    kbd_rect.center() - k_galley.size() * 0.5,
                                    k_galley,
                                    Palette::INK_MUTED,
                                );
                                if kbd_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if kbd_resp.clicked() {
                                    app.hover_preview.clear();
                                    app.stop_hover_preview_trailer();
                                    app.command_palette.open();
                                }
                            }
                        });
                    });
                },
            );

            // Spring-sliding #E50914 2.5px underline under active nav tab (critically damped ζ = 1.0)
            if let Some(trect) = active_tab_rect {
                if !app.nav_indicator_init {
                    app.nav_indicator_x.value = trect.left();
                    app.nav_indicator_x.target = trect.left();
                    app.nav_indicator_w.value = trect.width();
                    app.nav_indicator_w.target = trect.width();
                    app.nav_indicator_init = true;
                } else {
                    app.nav_indicator_x.target = trect.left();
                    app.nav_indicator_w.target = trect.width();
                    let reduced = is_reduced_motion(ctx);
                    let m1 = app.nav_indicator_x.step_with_motion(dt, reduced);
                    let m2 = app.nav_indicator_w.step_with_motion(dt, reduced);
                    if m1 || m2 {
                        ctx.request_repaint();
                    }
                }
                let ind_rect = Rect::from_min_size(
                    Pos2::new(app.nav_indicator_x.value, nav_rect.bottom() - 4.0),
                    Vec2::new(app.nav_indicator_w.value.max(12.0), 2.5),
                );
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(2), app.accent_color());
            }
        });
}

fn is_hidden(hidden_keys: &HashSet<(String, u64)>, item: &MediaItem) -> bool {
    !hidden_keys.is_empty()
        && hidden_keys
            .iter()
            .any(|(mt, id)| *id == item.id && mt == &item.media_type)
}

#[allow(dead_code)]
fn filter_hidden(items: &[MediaItem], hidden_keys: &HashSet<(String, u64)>) -> Vec<MediaItem> {
    dedup_filter_hidden(items, hidden_keys)
}

fn dedup_filter_hidden(
    items: &[MediaItem],
    hidden_keys: &HashSet<(String, u64)>,
) -> Vec<MediaItem> {
    let mut seen: HashSet<(String, u64)> = HashSet::with_capacity(items.len());
    let mut out: Vec<MediaItem> = Vec::with_capacity(items.len());
    for item in items {
        if is_hidden(hidden_keys, item) {
            continue;
        }
        if seen.insert((item.media_type.clone(), item.id)) {
            out.push(item.clone());
        }
    }
    out
}

fn merge_dedup_filter_hidden(
    lists: &[&[MediaItem]],
    hidden_keys: &HashSet<(String, u64)>,
) -> Vec<MediaItem> {
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    let mut out: Vec<MediaItem> = Vec::new();
    let max_len = lists.iter().map(|l| l.len()).max().unwrap_or(0);
    for idx in 0..max_len {
        for list in lists {
            if let Some(item) = list.get(idx) {
                if is_hidden(hidden_keys, item) {
                    continue;
                }
                if seen.insert((item.media_type.clone(), item.id)) {
                    out.push(item.clone());
                }
            }
        }
    }
    out
}

/// Moves items already featured in the leading `window` of earlier rows to the back,
/// then records this row's leading `window` items so adjacent rows never start with the same posters.
fn demote_seen_leading(
    items: Vec<MediaItem>,
    seen_leading: &mut HashSet<(String, u64)>,
    window: usize,
) -> Vec<MediaItem> {
    let mut fresh = Vec::with_capacity(items.len());
    let mut seen = Vec::new();
    for item in items {
        let key = (item.media_type.clone(), item.id);
        if seen_leading.contains(&key) {
            seen.push(item);
        } else {
            fresh.push(item);
        }
    }
    fresh.extend(seen);
    for item in fresh.iter().take(window) {
        seen_leading.insert((item.media_type.clone(), item.id));
    }
    fresh
}

fn collect_personalized_hero_pool(
    pfeed: &PersonalizedHomeFeed,
    base_feed: &HomeFeed,
    hidden_keys: &HashSet<(String, u64)>,
) -> Vec<MediaItem> {
    let mut out: Vec<MediaItem> = Vec::new();
    let mut push_if_valid = |item: &MediaItem| {
        if out.len() >= 12 {
            return;
        }
        if !is_hidden(hidden_keys, item)
            && item.backdrop_url.is_some()
            && !item.overview.trim().is_empty()
            && !out
                .iter()
                .any(|x| x.id == item.id && x.media_type == item.media_type)
        {
            out.push(item.clone());
        }
    };
    if let Some(ref hero) = pfeed.hero {
        push_if_valid(hero);
    }
    for item in &pfeed.featured {
        push_if_valid(item);
    }
    if out.is_empty()
        && let Some(ref hero) = pfeed.hero
            && !is_hidden(hidden_keys, hero)
        {
            out.push(hero.clone());
        }
    if out.is_empty() {
        return filter_hidden(&collect_hero_pool(base_feed, NavTab::Home), hidden_keys);
    }
    out
}

fn localized_genre_name(lang: &str, genre_id: u32) -> Option<&'static str> {
    let key = match genre_id {
        28 => "genre.action",
        12 => "genre.adventure",
        16 => "genre.animation",
        35 => "genre.comedy",
        80 => "genre.crime",
        99 => "genre.documentary",
        18 => "genre.drama",
        10751 => "genre.family",
        14 => "genre.fantasy",
        36 => "genre.history",
        27 => "genre.horror",
        10402 => "genre.music",
        9648 => "genre.mystery",
        10749 => "genre.romance",
        878 => "genre.scifi",
        53 => "genre.thriller",
        10752 => "genre.war",
        37 => "genre.western",
        10759 => "genre.action_adventure",
        10765 => "genre.scifi_fantasy",
        _ => return None,
    };
    Some(crate::i18n::tr(lang, key))
}

/// Renders the personalized Home assembly + expanded live-action & anime browse rows.
fn render_personalized_home_rows(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    pfeed: &PersonalizedHomeFeed,
    base_feed: &HomeFeed,
    dt: f32,
) {
    let lang = app.app_language().to_owned();
    let mut first_rail = true;
    let mut row_gap = |ui: &mut egui::Ui| {
        if !first_rail {
            ui.add_space(28.0);
        }
        first_rail = false;
    };
    let mut seen_leading: HashSet<(String, u64)> = HashSet::new();

    // 1. Continue Watching
    let cw_entries: Vec<HistoryEntry> = app
        .store
        .history
        .iter()
        .filter(|h| !is_hidden(&app.hidden_keys, &h.item))
        .cloned()
        .collect();
    if !cw_entries.is_empty() {
        row_gap(ui);
        render_continue_watching_rail(app, ui, &cw_entries, dt);
    }

    // 2. Top Picks for {name}
    for row in pfeed.rows.iter().filter(|r| r.kind == HomeRowKind::TopPicks) {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let title = if lang == "en" {
                row.title.as_str()
            } else {
                crate::i18n::tr(&lang, "home.top_picks")
            };
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                title,
                row.subtitle.as_deref(),
                &items,
                RowSource::TrendingAll,
                dt,
            );
        }
    }

    // 3. Because you watched X (up to 3, with muted subtitle)
    for row in pfeed
        .rows
        .iter()
        .filter(|r| r.kind == HomeRowKind::BecauseYouWatched)
        .take(3)
    {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let localized_title = if let Some(rest) = row
                .title
                .strip_prefix("Because you watched ")
                .or_else(|| row.title.strip_prefix("Because You Watched "))
            {
                format!("{} {rest}", crate::i18n::tr(&lang, "home.because_you_watched"))
            } else {
                row.title.clone()
            };
            let localized_sub = match row.subtitle.as_deref() {
                Some("Similar cast, themes & tone") => {
                    Some(crate::i18n::tr(&lang, "home.similar_cast_themes"))
                }
                other => other,
            };
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                &localized_title,
                localized_sub,
                &items,
                RowSource::Static,
                dt,
            );
        }
    }

    // 4. Top 10 Today
    if app.settings_page.harbor.show_top10_row {
        for row in pfeed.rows.iter().filter(|r| r.kind == HomeRowKind::Top10Today) {
            let items = demote_seen_leading(
                dedup_filter_hidden(&row.items, &app.hidden_keys),
                &mut seen_leading,
                6,
            );
            if !items.is_empty() {
                row_gap(ui);
                let title = if lang == "en" {
                    row.title.as_str()
                } else {
                    crate::i18n::tr(&lang, "home.trending_now")
                };
                render_top10_rail(app, ui, title, &items, dt);
            }
        }
    }

    // 5. Live-action Genre affinity rows
    for row in pfeed
        .rows
        .iter()
        .filter(|r| r.kind == HomeRowKind::GenreAffinity)
    {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let genre_id = row
                .id
                .rsplit('_')
                .next()
                .and_then(|s| s.parse::<u32>().ok());
            let title = genre_id
                .and_then(|gid| localized_genre_name(&lang, gid))
                .unwrap_or(row.title.as_str());
            let source = genre_id
                .map(|genre_id| RowSource::DiscoverMovie { genre_id })
                .unwrap_or(RowSource::PopularMovies);
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                title,
                row.subtitle.as_deref(),
                &items,
                source,
                dt,
            );
        }
    }

    // 6. Dedicated Anime & Animation row (fallback to merged base_feed anime_tv + anime_movies)
    let anime_source = RowSource::AnimePopular {
        kind: AnimeKind::Seasons,
        year: None,
        season: AnimeSeason::All,
    };
    let mut rendered_anime = false;
    for row in pfeed.rows.iter().filter(|r| r.kind == HomeRowKind::Anime) {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let localized_sub = match row.subtitle.as_deref() {
                Some("Handpicked animated films & series") => {
                    Some(crate::i18n::tr(&lang, "home.anime_subtitle"))
                }
                other => other,
            };
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                crate::i18n::tr(&lang, "home.anime_animation"),
                localized_sub,
                &items,
                anime_source.clone(),
                dt,
            );
            rendered_anime = true;
        }
    }
    if !rendered_anime {
        let anime_fallback = demote_seen_leading(
            merge_dedup_filter_hidden(
                &[&base_feed.anime_tv, &base_feed.anime_movies],
                &app.hidden_keys,
            ),
            &mut seen_leading,
            6,
        );
        if !anime_fallback.is_empty() {
            row_gap(ui);
            render_paginated_media_rail(
                app,
                ui,
                "home_anime_animation",
                crate::i18n::tr(&lang, "home.anime_animation"),
                None,
                &anime_fallback,
                anime_source,
                dt,
            );
        }
    }

    // 7. New for you
    for row in pfeed.rows.iter().filter(|r| r.kind == HomeRowKind::NewForYou) {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let title = if lang == "en" {
                row.title.as_str()
            } else {
                crate::i18n::tr(&lang, "home.latest_releases")
            };
            let localized_sub = match row.subtitle.as_deref() {
                Some("Recent releases matched to your taste") => {
                    Some(crate::i18n::tr(&lang, "home.new_for_you_subtitle"))
                }
                other => other,
            };
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                title,
                localized_sub,
                &items,
                RowSource::NowPlayingMovies,
                dt,
            );
        }
    }

    // 8. My List
    let my_list = dedup_filter_hidden(&app.store.watchlist, &app.hidden_keys);
    if !my_list.is_empty() {
        row_gap(ui);
        render_paginated_media_rail(
            app,
            ui,
            "home_my_list",
            crate::i18n::tr(&lang, "home.my_list"),
            None,
            &my_list,
            RowSource::Static,
            dt,
        );
    }

    // 9. Hidden Gems
    for row in pfeed.rows.iter().filter(|r| r.kind == HomeRowKind::HiddenGems) {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            row_gap(ui);
            let localized_sub = match row.subtitle.as_deref() {
                Some("Critically acclaimed picks off the beaten path") => {
                    Some(crate::i18n::tr(&lang, "home.hidden_gems_subtitle"))
                }
                other => other,
            };
            render_paginated_media_rail(
                app,
                ui,
                &row.id,
                crate::i18n::tr(&lang, "home.hidden_gems"),
                localized_sub,
                &items,
                RowSource::TopRatedMovies,
                dt,
            );
        }
    }

    // 10. Rich live-action discovery rows below
    let action_movies = demote_seen_leading(
        merge_dedup_filter_hidden(
            &[&base_feed.action_movies, &base_feed.thriller_movies],
            &app.hidden_keys,
        ),
        &mut seen_leading,
        6,
    );
    let scifi_fantasy = demote_seen_leading(
        merge_dedup_filter_hidden(
            &[
                &base_feed.scifi_movies,
                &base_feed.fantasy_adventure_movies,
                &base_feed.scifi_fantasy_tv,
            ],
            &app.hidden_keys,
        ),
        &mut seen_leading,
        6,
    );
    let medieval_fantasy = demote_seen_leading(
        merge_dedup_filter_hidden(
            &[
                &base_feed.medieval_fantasy_movies,
                &base_feed.medieval_fantasy_tv,
            ],
            &app.hidden_keys,
        ),
        &mut seen_leading,
        6,
    );
    let crime_drama_tv = demote_seen_leading(
        dedup_filter_hidden(&base_feed.crime_drama_tv, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let kdrama_intl = demote_seen_leading(
        dedup_filter_hidden(&base_feed.kdrama_intl_tv, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let comedy = demote_seen_leading(
        merge_dedup_filter_hidden(
            &[&base_feed.comedy_movies, &base_feed.comedy_tv],
            &app.hidden_keys,
        ),
        &mut seen_leading,
        6,
    );
    let classics = demote_seen_leading(
        dedup_filter_hidden(&base_feed.classics_movies, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let intl_cinema = demote_seen_leading(
        dedup_filter_hidden(&base_feed.international_movies, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let acclaimed_cinema = demote_seen_leading(
        dedup_filter_hidden(&base_feed.top_rated_movies, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let miniseries = demote_seen_leading(
        dedup_filter_hidden(&base_feed.miniseries_tv, &app.hidden_keys),
        &mut seen_leading,
        6,
    );
    let docs = demote_seen_leading(
        merge_dedup_filter_hidden(
            &[&base_feed.documentary_movies, &base_feed.docuseries_tv],
            &app.hidden_keys,
        ),
        &mut seen_leading,
        6,
    );

    for (rail_id, title, items, source) in [
        (
            "browse_action_movies",
            crate::i18n::tr(&lang, "home.action_thriller"),
            &action_movies,
            RowSource::DiscoverMovie { genre_id: 28 },
        ),
        (
            "browse_scifi_fantasy",
            crate::i18n::tr(&lang, "home.scifi_fantasy"),
            &scifi_fantasy,
            RowSource::DiscoverMovie { genre_id: 878 },
        ),
        (
            "browse_medieval_fantasy",
            crate::i18n::tr(&lang, "home.medieval_fantasy"),
            &medieval_fantasy,
            RowSource::MedievalFantasyMovies,
        ),
        (
            "browse_crime_drama_tv",
            crate::i18n::tr(&lang, "home.crime_drama"),
            &crime_drama_tv,
            RowSource::DiscoverTv { genre_id: 80 },
        ),
        (
            "browse_kdrama_intl_tv",
            crate::i18n::tr(&lang, "home.kdrama_intl"),
            &kdrama_intl,
            RowSource::KdramaIntlTv,
        ),
        (
            "browse_comedy",
            crate::i18n::tr(&lang, "home.comedy"),
            &comedy,
            RowSource::DiscoverMovie { genre_id: 35 },
        ),
        (
            "browse_classics",
            crate::i18n::tr(&lang, "home.classics"),
            &classics,
            RowSource::ClassicsMovies,
        ),
        (
            "browse_intl_cinema",
            crate::i18n::tr(&lang, "home.intl_cinema"),
            &intl_cinema,
            RowSource::InternationalMovies,
        ),
        (
            "browse_acclaimed_cinema",
            crate::i18n::tr(&lang, "home.top_rated"),
            &acclaimed_cinema,
            RowSource::TopRatedMovies,
        ),
        (
            "browse_miniseries",
            crate::i18n::tr(&lang, "home.miniseries"),
            &miniseries,
            RowSource::MiniseriesTv,
        ),
        (
            "browse_documentaries",
            crate::i18n::tr(&lang, "home.documentaries"),
            &docs,
            RowSource::DiscoverMovie { genre_id: 99 },
        ),
    ] {
        if !items.is_empty() {
            row_gap(ui);
            render_paginated_media_rail(app, ui, rail_id, title, None, items, source, dt);
        }
    }
}

fn collect_hero_pool(feed: &HomeFeed, tab: NavTab) -> Vec<MediaItem> {
    let mut out: Vec<MediaItem> = Vec::new();
    let lists: Vec<&[MediaItem]> = match tab {
        NavTab::Movies => vec![
            &feed.trending_movies,
            &feed.popular_movies,
            &feed.now_playing,
            &feed.action_movies,
            &feed.scifi_movies,
            &feed.top_rated_movies,
        ],
        NavTab::Tv => vec![
            &feed.trending_tv,
            &feed.popular_tv,
            &feed.crime_drama_tv,
            &feed.scifi_fantasy_tv,
            &feed.top_rated_tv,
        ],
        NavTab::Anime => vec![&feed.anime_tv, &feed.anime_movies],
        _ => vec![
            &feed.featured,
            &feed.trending_all,
            &feed.trending_movies,
            &feed.trending_tv,
            &feed.popular_movies,
            &feed.popular_tv,
            &feed.now_playing,
        ],
    };
    for list in lists {
        for item in list {
            if out.len() >= 12 {
                return out;
            }
            if item.backdrop_url.is_some()
                && !item.overview.trim().is_empty()
                && !out
                    .iter()
                    .any(|x| x.id == item.id && x.media_type == item.media_type)
            {
                out.push(item.clone());
            }
        }
    }
    if out.is_empty()
        && let Some(h) = feed.hero.clone() {
            out.push(h);
        }
    out
}

fn render_hero_banner(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    pool: &[MediaItem],
    width: f32,
    dt: f32,
) {
    let ctx = ui.ctx().clone();
    let count = pool.len();
    if count == 0 {
        return;
    }
    let idx = app.hero_idx % count;
    app.hero_idx = idx;
    let hero = &pool[idx];

    let hero_h = (ctx.screen_rect().height() * 0.72).clamp(520.0, 780.0);
    let (rect, hero_resp) = ui.allocate_exact_size(Vec2::new(width, hero_h), egui::Sense::hover());
    let art_rect = crate::theme::hero_stage_art_rect(rect);
    let hero_hovered = hero_resp.hovered()
        || ctx
            .input(|i| i.pointer.hover_pos())
            .map(|p| rect.contains(p))
            .unwrap_or(false);

    // Pre-warm next slide backdrop so stepping forward is instant
    if count > 1 {
        let next_idx = (idx + 1) % count;
        if let Some(next_url) = pool[next_idx].backdrop_url.as_deref() {
            let _ = app.images.get_or_load(&ctx, next_url);
        }
    }

    // Smooth auto-rotation every 8 seconds when not hovered & near top of page
    // Schedule a single wake-up at the exact 8.0s mark instead of 4 Hz polling (keeps idle CPU < 2%).
    let mut jump_to: Option<usize> = None;
    if count > 1 && !hero_hovered && app.home_scroll_y < 120.0 {
        let elapsed = app.hero_last_auto_at.elapsed().as_secs_f32();
        if elapsed >= 8.0 {
            jump_to = Some((idx + 1) % count);
        } else {
            let remaining = (8.0 - elapsed).max(0.05);
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(remaining));
        }
    }

    // Crossfade transition factor (0.45s ease-out, capped <= 150ms under reduced motion)
    let hero_fade_dur = fade_duration(0.28, is_reduced_motion(&ctx));
    let trans_t = (app.hero_switched_at.elapsed().as_secs_f32() / hero_fade_dur).clamp(0.0, 1.0);
    let trans_e = ease_out_quint(trans_t);
    if trans_t < 1.0 {
        ctx.request_repaint();
    }

    let canvas_bg = crate::theme::surface_canvas_color(&app.settings_page.harbor.surface_theme);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, canvas_bg);

    // Paint previous slide underneath during crossfade (top-weighted 8% framing preserves heads/faces)
    if trans_t < 1.0
        && let Some(prev_i) = app.hero_prev_idx.filter(|&p| p < count && p != idx)
            && let Some(prev_url) = pool[prev_i].backdrop_url.as_deref()
                && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, prev_url) {
                    let uv = cover_uv_biased(size, art_rect.size(), 0.08);
                    painter.image(tex, art_rect, uv, with_alpha(Color32::WHITE, alpha));
                }

    if let Some(url) = hero.backdrop_url.as_deref()
        && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let uv = cover_uv_biased(size, art_rect.size(), 0.08);
            painter.image(tex, art_rect, uv, with_alpha(Color32::WHITE, alpha * trans_e));
        }

    crate::theme::paint_hero_stage_scrims(&painter, rect, art_rect, canvas_bg, 1.0, 96.0);

    // Generous non-clipping content rect clamped safely below navbar & clear of left carousel arrow.
    // Measure the vertical stack before painting so 3-line titles & long overviews expand upward
    // while Play / More Info stay locked above Continue Watching.
    let content_left = rect.left() + GUTTER_X + if count > 1 { 20.0 } else { 0.0 };
    let content_right = (content_left + 620.0).min(rect.right() - GUTTER_X - 48.0);
    let content_w = (content_right - content_left).max(160.0);
    let content_bottom = rect.bottom() - 28.0;

    let kind = if hero.media_type == "tv" { "V  SERIES" } else { "V  FILM" };
    let mut tag_job = egui::text::LayoutJob::default();
    tag_job.append(
        kind,
        0.0,
        egui::TextFormat {
            font_id: font_bold(12.0),
            color: app.accent_color(),
            extra_letter_spacing: 2.8,
            ..Default::default()
        },
    );
    let tag_galley = ui.painter().layout_job(tag_job);

    let mut title_job = egui::text::LayoutJob::default();
    title_job.wrap.max_width = content_w;
    title_job.wrap.max_rows = 3;
    title_job.wrap.overflow_character = Some('…');
    title_job.append(
        &hero.title,
        0.0,
        egui::TextFormat {
            font_id: font_bold(44.0),
            color: Color32::PLACEHOLDER,
            extra_letter_spacing: -0.8,
            ..Default::default()
        },
    );
    let title_galley = ui.painter().layout_job(title_job);

    let meta_h = measure_badge(ui.painter(), "4K HDR").y.max(24.0);

    let mut overview_job = egui::text::LayoutJob::default();
    overview_job.wrap.max_width = content_w;
    overview_job.wrap.max_rows = 4;
    overview_job.wrap.overflow_character = Some('…');
    overview_job.append(
        hero.overview.trim(),
        0.0,
        egui::TextFormat {
            font_id: font_regular(15.0),
            color: Color32::from_rgb(220, 220, 228),
            ..Default::default()
        },
    );
    let overview_galley = ui.painter().layout_job(overview_job);

    let total_h = tag_galley.size().y
        + 4.0
        + title_galley.size().y
        + 8.0
        + meta_h
        + 10.0
        + overview_galley.size().y
        + 20.0
        + 46.0;
    let content_top = (content_bottom - total_h).max(rect.top() + 84.0) + (1.0 - trans_e) * 6.0;
    let content_rect = Rect::from_min_max(
        Pos2::new(content_left, content_top),
        Pos2::new(content_right, content_bottom),
    );

    let mut open_play = false;
    let mut open_info = false;

    {
        let mut hero_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
        hero_ui.set_opacity(trans_e);
        hero_ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let (tag_rect, _) = ui.allocate_exact_size(tag_galley.size(), egui::Sense::hover());
            ui.painter().galley(tag_rect.min, tag_galley, app.accent_color());
            ui.add_space(4.0);

            let (trect, _) = ui.allocate_exact_size(title_galley.size(), egui::Sense::hover());
            ui.painter().galley(
                trect.min + Vec2::new(0.0, 2.0),
                title_galley.clone(),
                Color32::from_rgba_unmultiplied(0, 0, 0, 175),
            );
            ui.painter().galley(trect.min, title_galley, Palette::INK);
            ui.add_space(8.0);
            let hero_lang = app.app_language().to_owned();

            ui.allocate_ui_with_layout(
                Vec2::new(content_w, meta_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 175);
                    let match_pct = ((hero.rating * 10.0).round() as u32).clamp(60, 99);
                    let show_tmdb = app.settings_page.harbor.show_tmdb_badge;
                    let show_imdb = app.settings_page.harbor.show_imdb_badge;
                    if show_tmdb {
                        let match_galley = ui.painter().layout_no_wrap(
                            format!("{match_pct}% Match"),
                            font_bold(14.0),
                            Color32::PLACEHOLDER,
                        );
                        let (mrect, _) = ui.allocate_exact_size(match_galley.size(), egui::Sense::hover());
                        ui.painter().galley(mrect.min + Vec2::new(0.0, 1.0), match_galley.clone(), shadow);
                        ui.painter().galley(mrect.min, match_galley, Palette::EMERALD);
                    }
                    if show_imdb && let Some(imdb) = hero.imdb_rating {
                        let imdb_sz = measure_badge(ui.painter(), "IMDb");
                        let score_txt = velvet_core::imdb::format_imdb_badge(imdb, hero.imdb_votes);
                        let score_galley = ui.painter().layout_no_wrap(
                            score_txt,
                            font_bold(13.5),
                            Color32::PLACEHOLDER,
                        );
                        let total_w = imdb_sz.x + 6.0 + score_galley.size().x;
                        let total_h = imdb_sz.y.max(score_galley.size().y);
                        let (imdb_rect, _) = ui.allocate_exact_size(
                            Vec2::new(total_w, total_h),
                            egui::Sense::hover(),
                        );
                        paint_badge(
                            ui.painter(),
                            Pos2::new(imdb_rect.left(), imdb_rect.center().y - imdb_sz.y * 0.5),
                            "IMDb",
                            Color32::from_rgb(12, 12, 14),
                            Palette::GOLD,
                            None,
                        );
                        let score_pos = Pos2::new(
                            imdb_rect.left() + imdb_sz.x + 6.0,
                            imdb_rect.center().y - score_galley.size().y * 0.5,
                        );
                        ui.painter().galley(score_pos + Vec2::new(0.0, 1.0), score_galley.clone(), shadow);
                        ui.painter().galley(score_pos, score_galley, Palette::INK);
                    }
                    if let Some(year) = hero.year.as_deref() {
                        let y_galley = ui.painter().layout_no_wrap(
                            year.to_owned(),
                            font_regular(14.0),
                            Color32::PLACEHOLDER,
                        );
                        let (yrect, _) = ui.allocate_exact_size(y_galley.size(), egui::Sense::hover());
                        ui.painter().galley(yrect.min + Vec2::new(0.0, 1.0), y_galley.clone(), shadow);
                        ui.painter().galley(yrect.min, y_galley, Color32::from_rgb(220, 220, 228));
                    }
                    let b_sz = measure_badge(ui.painter(), "4K HDR");
                    let (brect, _) = ui.allocate_exact_size(b_sz, egui::Sense::hover());
                    paint_badge(
                        ui.painter(),
                        Pos2::new(brect.left(), brect.center().y - b_sz.y * 0.5),
                        "4K HDR",
                        Palette::INK,
                        Color32::from_rgba_unmultiplied(12, 12, 16, 155),
                        Some(Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
                    );
                },
            );

            ui.add_space(10.0);
            let (orect, _) = ui.allocate_exact_size(overview_galley.size(), egui::Sense::hover());
            ui.painter().galley(orect.min, overview_galley, Color32::from_rgb(220, 220, 228));

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if cinema_button(
                    ui,
                    "hero_play",
                    Some(Icon::Play),
                    crate::i18n::tr(&hero_lang, "detail.play"),
                    true,
                    Vec2::new(140.0, 46.0),
                )
                .clicked()
                {
                    open_play = true;
                }
                if cinema_button(
                    ui,
                    "hero_info",
                    Some(Icon::Info),
                    crate::i18n::tr(&hero_lang, "detail.more_info"),
                    false,
                    Vec2::new(158.0, 46.0),
                )
                .clicked()
                {
                    open_info = true;
                }
            });
        });
    }

    // Carousel Controls: Left / Right glass chevron buttons + clickable pill indicators
    if count > 1 {
        let arrow_y = rect.center().y + 18.0;
        let btn_size = Vec2::splat(40.0);
        let prev_rect = Rect::from_center_size(Pos2::new(rect.left() + 28.0, arrow_y), btn_size);
        let next_rect = Rect::from_center_size(Pos2::new(rect.right() - 28.0, arrow_y), btn_size);

        for (btn_rect, id_str, icon, target_idx) in [
            (prev_rect, "hero_prev_btn", Icon::ChevronLeft, (idx + count - 1) % count),
            (next_rect, "hero_next_btn", Icon::ChevronRight, (idx + 1) % count),
        ] {
            let bid = ui.make_persistent_id(id_str);
            let resp = ui.interact(btn_rect, bid, egui::Sense::click());
            let hov = animate_exp_bool(&ctx, bid.with("h"), resp.hovered(), 18.0, 14.0, dt);
            let prs = animate_exp_bool(&ctx, bid.with("p"), resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
            let scale = 1.0 - 0.05 * prs;
            let r = 20.0 * scale;
            let base_alpha = if hero_hovered { 0.85 } else { 0.45 };
            let bg_a = (base_alpha + 0.15 * hov).clamp(0.0, 1.0);
            painter.circle_filled(
                btn_rect.center(),
                r,
                Color32::from_rgba_unmultiplied(18, 18, 24, (195.0 * bg_a) as u8),
            );
            painter.circle_stroke(
                btn_rect.center(),
                r,
                Stroke::new(
                    1.0_f32,
                    with_alpha(
                        lerp_color(Palette::BORDER, Color32::from_rgba_unmultiplied(255, 255, 255, 160), hov),
                        bg_a,
                    ),
                ),
            );
            paint_icon(
                &painter,
                Rect::from_center_size(btn_rect.center(), Vec2::splat(16.0 * scale)),
                icon,
                with_alpha(Palette::INK, (0.72 + 0.28 * hov) * (0.65 + 0.35 * base_alpha)),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                jump_to = Some(target_idx);
            }
        }

        // Bottom-right clickable pill/dot indicators
        let active_w = 22.0_f32;
        let dot_w = 7.0_f32;
        let dot_h = 5.0_f32;
        let dot_gap = 6.0_f32;
        let total_dots_w = active_w + ((count.saturating_sub(1)) as f32) * (dot_w + dot_gap);
        let mut dx = rect.right() - GUTTER_X - total_dots_w;
        let dy = rect.bottom() - 34.0;
        for i in 0..count {
            let is_active = i == idx;
            let w = if is_active { active_w } else { dot_w };
            let pill_rect = Rect::from_min_size(Pos2::new(dx, dy), Vec2::new(w, dot_h));
            let hit_rect = pill_rect.expand2(Vec2::new(2.0, 8.0));
            let did = ui.make_persistent_id(("hero_dot", i));
            let dresp = ui.interact(hit_rect, did, egui::Sense::click());
            let fill = if is_active {
                Palette::INK
            } else if dresp.hovered() {
                Color32::from_rgba_unmultiplied(255, 255, 255, 190)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 76)
            };
            painter.rect_filled(pill_rect, CornerRadius::same(3), fill);
            if dresp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if dresp.clicked() && i != idx {
                jump_to = Some(i);
            }
            dx += w + dot_gap;
        }
    }

    if let Some(next_i) = jump_to {
        app.hero_prev_idx = Some(idx);
        app.hero_idx = next_i % count;
        app.hero_switched_at = Instant::now();
        app.hero_last_auto_at = Instant::now();
        ctx.request_repaint();
    } else if open_play {
        app.open_detail(hero.clone(), true, &ctx);
    } else if open_info {
        app.open_detail(hero.clone(), false, &ctx);
    }
}

#[derive(Clone, Copy, Default)]
struct RailDragState {
    pressed_in_rail: bool,
    drag_origin_x: f32,
    drag_origin_scroll_x: f32,
    last_x: f32,
    dragging: bool,
    total_drag_px: f32,
}

#[derive(Clone, Copy, Default)]
struct RailInteraction {
    suppress_click: bool,
    want_load_more: bool,
}

/// Wraps a horizontal `ScrollArea` (hidden scrollbar) and overlays sleek Netflix-style
/// `<` and `>` dark-glass scroll paddles vertically centered on the poster cards, plus
/// stepped trackpad horizontal swipe / `Shift + scroll` paging and touch-style click-and-drag
/// horizontal panning.
fn render_horizontal_rail_with_paddles(
    ui: &mut egui::Ui,
    rail_id: &str,
    card_height: f32,
    can_load_more: bool,
    dt: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> RailInteraction {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let target_id = egui::Id::new(("rail_scroll_target", rail_id));
    let last_x_id = egui::Id::new(("rail_scroll_last_x", rail_id));
    let cd_id = egui::Id::new(("rail_scroll_cd", rail_id));
    let drag_id = egui::Id::new(("rail_drag_state", rail_id));
    let rect_id = egui::Id::new(("rail_last_rect", rail_id));
    let max_scroll_id = egui::Id::new(("rail_last_max_scroll", rail_id));
    let pending_adv_id = egui::Id::new(("rail_pending_advance", rail_id));
    let base_id = ui.make_persistent_id(("rail_paddles", rail_id));

    let mut target_opt = ctx.data(|d| d.get_temp::<f32>(target_id));
    let prev_x = ctx.data(|d| d.get_temp::<f32>(last_x_id).unwrap_or(0.0));
    let prev_rect = ctx.data(|d| d.get_temp::<Rect>(rect_id));
    let prev_max_scroll = ctx.data(|d| d.get_temp::<f32>(max_scroll_id).unwrap_or(0.0));
    let mut drag_state = ctx.data(|d| d.get_temp::<RailDragState>(drag_id).unwrap_or_default());

    let (primary_pressed, primary_down, primary_released, interact_pos, latest_pos) =
        ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
                i.pointer.latest_pos(),
            )
        });

    let mut suppress_click = false;
    let mut dragged_this_frame = false;
    let mut drag_release: Option<(f32, f32)> = None;
    let mut display_x = if let Some(target) = target_opt {
        if reduced {
            target
        } else {
            exp_decay(prev_x, target, 14.0, dt)
        }
    } else {
        prev_x
    };

    if primary_pressed
        && let Some(r) = prev_rect
        && let Some(pos) = interact_pos
        && r.contains(pos)
    {
        let on_left_paddle = prev_x > 4.0 && pos.x <= r.left() + 58.0;
        let on_right_paddle =
            (prev_x < prev_max_scroll - 4.0 || can_load_more) && pos.x >= r.right() - 58.0;
        if !on_left_paddle && !on_right_paddle {
            drag_state = RailDragState {
                pressed_in_rail: true,
                drag_origin_x: pos.x,
                drag_origin_scroll_x: prev_x,
                last_x: pos.x,
                dragging: false,
                total_drag_px: 0.0,
            };
        }
    }

    if drag_state.pressed_in_rail && primary_down {
        if let Some(pos) = latest_pos {
            let delta_x = pos.x - drag_state.last_x;
            drag_state.last_x = pos.x;
            drag_state.total_drag_px += delta_x.abs();
            if !drag_state.dragging && drag_state.total_drag_px > 6.0 {
                drag_state.dragging = true;
                target_opt = None;
                ctx.data_mut(|d| {
                    d.remove_temp::<f32>(target_id);
                    d.remove_temp::<f32>(pending_adv_id);
                });
            }
            if drag_state.dragging {
                display_x = (drag_state.drag_origin_scroll_x
                    - (pos.x - drag_state.drag_origin_x) * 0.55)
                    .clamp(0.0, prev_max_scroll.max(0.0));
                dragged_this_frame = true;
                suppress_click = true;
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                ctx.request_repaint();
            }
        }
    } else if primary_released || !primary_down {
        if drag_state.dragging {
            let release_x = latest_pos
                .or(interact_pos)
                .map(|p| p.x)
                .unwrap_or(drag_state.last_x);
            drag_release = Some((
                drag_state.drag_origin_scroll_x,
                release_x - drag_state.drag_origin_x,
            ));
            display_x = prev_x;
            suppress_click = true;
        }
        drag_state = RailDragState::default();
    }
    ctx.data_mut(|d| d.insert_temp(drag_id, drag_state));

    let scroll_out = egui::ScrollArea::horizontal()
        .id_salt(format!("rail_{rail_id}"))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .enable_scrolling(false)
        .horizontal_scroll_offset(display_x)
        .show(ui, add_contents);

    let rail_top = scroll_out.inner_rect.top();
    let viewport_w = scroll_out.inner_rect.width();
    let content_w = scroll_out.content_size.x;
    let max_scroll = (content_w - viewport_w).max(0.0);
    let rail_h = (card_height + 12.0).max(scroll_out.content_size.y);
    let rail_rect = Rect::from_min_size(
        Pos2::new(scroll_out.inner_rect.left(), rail_top),
        Vec2::new(viewport_w, rail_h),
    );
    ctx.data_mut(|d| {
        d.insert_temp(rect_id, rail_rect);
        d.insert_temp(max_scroll_id, max_scroll);
    });
    let current_x = display_x.clamp(0.0, max_scroll);

    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    let row_hovered = pointer_pos
        .map(|p| rail_rect.contains(p))
        .unwrap_or(false);
    let step = (viewport_w * 0.78).max(320.0);

    // If user clicked `>` at the right edge while waiting for a new page, smoothly advance once new items arrive.
    if let Some(prev_max_at_click) = ctx.data(|d| d.get_temp::<f32>(pending_adv_id))
        && max_scroll > prev_max_at_click + 24.0
    {
        let new_target = (current_x + step).min(max_scroll);
        target_opt = Some(new_target);
        ctx.data_mut(|d| {
            d.insert_temp(target_id, new_target);
            d.remove_temp::<f32>(pending_adv_id);
        });
        ctx.request_repaint();
    }

    let mut want_load_more_from_drag = false;
    let mut triggered_scroll_step = false;
    if let Some((origin_scroll_x, net_dx)) = drag_release {
        let base_x = origin_scroll_x.clamp(0.0, max_scroll);
        let new_target = if net_dx <= -24.0 {
            let t = (base_x + step).min(max_scroll);
            if can_load_more && t + viewport_w >= content_w - 420.0 {
                want_load_more_from_drag = true;
                if base_x + viewport_w >= content_w - 24.0 {
                    ctx.data_mut(|d| d.insert_temp(pending_adv_id, max_scroll));
                }
            }
            t
        } else if net_dx >= 24.0 {
            (base_x - step).max(0.0)
        } else {
            base_x
        };
        target_opt = Some(new_target);
        ctx.data_mut(|d| {
            d.insert_temp(target_id, new_target);
            d.insert_temp(last_x_id, current_x);
        });
        ctx.request_repaint();
    }

    if !dragged_this_frame && drag_release.is_none() && row_hovered && max_scroll > 4.0 {
        let (raw, smooth, shift) =
            ctx.input(|i| (i.raw_scroll_delta, i.smooth_scroll_delta, i.modifiers.shift));
        let horiz_delta = if raw.x.abs() > 1.5 {
            raw.x
        } else if smooth.x.abs() > 1.5 {
            smooth.x
        } else if shift && raw.y.abs() > 1.5 {
            raw.y
        } else if shift && smooth.y.abs() > 1.5 {
            smooth.y
        } else {
            0.0
        };

        if horiz_delta.abs() > 1.5 {
            let now = Instant::now();
            let ready = ctx
                .data(|d| d.get_temp::<Instant>(cd_id))
                .map(|last| now.duration_since(last) >= Duration::from_millis(220))
                .unwrap_or(true);
            if ready {
                let base_x = target_opt.unwrap_or(current_x).clamp(0.0, max_scroll);
                let new_target = if horiz_delta < 0.0 {
                    (base_x + step).min(max_scroll)
                } else {
                    (base_x - step).max(0.0)
                };
                if (new_target - base_x).abs() > 0.5 || (new_target - current_x).abs() > 0.5 {
                    target_opt = Some(new_target);
                    ctx.data_mut(|d| {
                        d.insert_temp(target_id, new_target);
                        d.insert_temp(cd_id, now);
                    });
                    ctx.request_repaint();
                    triggered_scroll_step = true;
                }
            }
        }
    }

    let mut stored_x = current_x;
    if !dragged_this_frame
        && !triggered_scroll_step
        && let Some(target) = target_opt
    {
        let clamped_target = target.clamp(0.0, max_scroll);
        if reduced || (clamped_target - current_x).abs() < 1.0 {
            ctx.data_mut(|d| d.remove_temp::<f32>(target_id));
            stored_x = clamped_target;
        } else {
            ctx.data_mut(|d| d.insert_temp(target_id, clamped_target));
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(last_x_id, stored_x));

    let mut want_load_more = want_load_more_from_drag;
    if can_load_more
        && content_w > 0.0
        && (current_x > 4.0 || target_opt.is_some() || dragged_this_frame)
    {
        let effective_x = target_opt.unwrap_or(current_x).max(current_x);
        if effective_x + viewport_w >= content_w - 420.0 {
            want_load_more = true;
        }
    }

    let can_scroll_left = current_x > 4.0;
    let can_scroll_right = current_x + viewport_w < content_w - 4.0 || can_load_more;

    if !can_scroll_left && !can_scroll_right {
        return RailInteraction {
            suppress_click,
            want_load_more,
        };
    }

    let row_vis = animate_exp_bool(&ctx, base_id.with("row_vis"), row_hovered, 18.0, 12.0, dt);
    let btn_size = Vec2::splat(40.0);
    let center_y = rail_top + 8.0 + card_height * 0.5;
    let mut paddle_clicked = false;

    for (visible, is_left, icon) in [
        (can_scroll_left, true, Icon::ChevronLeft),
        (can_scroll_right, false, Icon::ChevronRight),
    ] {
        if !visible {
            continue;
        }
        let btn_id = base_id.with(if is_left { "prev" } else { "next" });
        let btn_center = Pos2::new(
            if is_left {
                rail_rect.left() + 14.0 + btn_size.x * 0.5
            } else {
                rail_rect.right() - 14.0 - btn_size.x * 0.5
            },
            center_y,
        );
        let btn_rect = Rect::from_center_size(btn_center, btn_size);
        let resp = ui.interact(btn_rect, btn_id, egui::Sense::click());
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();

        let hov_e = animate_exp_bool(&ctx, btn_id.with("h"), hovered, 18.0, 14.0, dt);
        let prs_e = if reduced {
            0.0
        } else {
            animate_exp_bool(&ctx, btn_id.with("p"), pressed, 28.0, 22.0, dt)
        };

        let opacity = (0.35 + 0.65 * row_vis.max(hov_e)).clamp(0.0, 1.0);
        let scrim_rect = if is_left {
            Rect::from_min_max(
                Pos2::new(rail_rect.left(), rail_top),
                Pos2::new(
                    (rail_rect.left() + 44.0).min(rail_rect.right()),
                    rail_top + rail_h,
                ),
            )
        } else {
            Rect::from_min_max(
                Pos2::new(
                    (rail_rect.right() - 44.0).max(rail_rect.left()),
                    rail_top,
                ),
                Pos2::new(rail_rect.right(), rail_top + rail_h),
            )
        };

        let painter = ui.painter();
        let scrim_edge = with_alpha(Palette::CANVAS, 0.85 * opacity);
        let scrim_clear = with_alpha(Palette::CANVAS, 0.0);
        if is_left {
            paint_horizontal_gradient(painter, scrim_rect, scrim_edge, scrim_clear, 12);
        } else {
            paint_horizontal_gradient(painter, scrim_rect, scrim_clear, scrim_edge, 12);
        }

        let scale = if reduced { 1.0 } else { 1.0 - 0.03 * prs_e };
        let radius = 20.0 * scale;
        let fill = with_alpha(lerp_color(Palette::GLASS_BG, Palette::ELEVATED_HOVER, hov_e), opacity);
        let border = with_alpha(lerp_color(Palette::BORDER_HOVER, Palette::INK, hov_e), opacity);

        painter.circle_filled(btn_center, radius, fill);
        painter.circle_stroke(btn_center, radius, Stroke::new(1.0_f32, border));
        paint_icon(
            painter,
            Rect::from_center_size(btn_center, Vec2::splat(16.0 * scale)),
            icon,
            with_alpha(Palette::INK, opacity),
        );

        if hovered && !drag_state.dragging {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            let base_x = target_opt.unwrap_or(current_x).clamp(0.0, max_scroll);
            let new_target = if is_left {
                (base_x - step).max(0.0)
            } else {
                (base_x + step).min(max_scroll)
            };
            if !is_left && can_load_more && new_target + viewport_w >= content_w - 420.0 {
                want_load_more = true;
                if base_x + viewport_w >= content_w - 24.0 {
                    ctx.data_mut(|d| d.insert_temp(pending_adv_id, max_scroll));
                }
            }
            ctx.data_mut(|d| {
                d.insert_temp(target_id, new_target);
                d.insert_temp(last_x_id, current_x);
            });
            ctx.request_repaint();
            paddle_clicked = true;
        }
    }

    RailInteraction {
        suppress_click: suppress_click || paddle_clicked,
        want_load_more,
    }
}

/// Netflix 16:9 Continue Watching rail with red progress bar along the bottom edge.
fn render_continue_watching_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    entries: &[HistoryEntry],
    dt: f32,
) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;
    let mut removed: Option<(String, u64)> = None;

    let cw_heading = crate::i18n::tr(app.app_language(), "home.continue_watching");
    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new(cw_heading)
                .font(font_bold(19.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(14.0);

    let cw_card_h = 154.0;
    let rail =
        render_horizontal_rail_with_paddles(ui, "continue_watching", cw_card_h, false, dt, |ui| {
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(GUTTER_X);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for entry in entries.iter().take(12) {
                        let id = ui.make_persistent_id(("cw_card", entry.item.id));
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(264.0, 154.0), egui::Sense::click());
                        let x_id = id.with("cw_remove");
                        let approx_x_rect = Rect::from_center_size(
                            Pos2::new(rect.right() - 18.0, rect.top() + 18.0),
                            Vec2::splat(24.0),
                        );
                        let x_resp_pre = ui.interact(approx_x_rect, x_id, egui::Sense::click());
                        let x_hovered = x_resp_pre.hovered();
                        let hovered = resp.hovered() || x_hovered || ui.rect_contains_pointer(rect);
                        let pressed = resp.is_pointer_button_down_on() && !x_hovered;
                        let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt);
                        let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
                        let x_hover_e =
                            animate_exp_bool(&ctx, x_id.with("h"), x_hovered, 18.0, 14.0, dt);

                        let scale = 1.0 + 0.02 * hover_e - 0.03 * press_e;
                        let draw_rect = Rect::from_center_size(
                            rect.center() + Vec2::new(0.0, -2.0 * hover_e),
                            rect.size() * scale,
                        );

                        if hover_e > 0.02 {
                            paint_elevation_shadow(ui.painter(), draw_rect, Radius::CARD, hover_e * 0.65);
                        }
                        ui.painter().rect_filled(
                            draw_rect,
                            CornerRadius::same(Radius::CARD),
                            Palette::ELEVATED,
                        );
                        let img_url = entry
                            .item
                            .backdrop_url
                            .as_deref()
                            .or(entry.item.poster_url.as_deref());
                        if let Some(url) = img_url
                            && let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url)
                        {
                            let base_uv = cover_uv(img_size, draw_rect.size());
                            let zoom = 0.02 * hover_e;
                            let uv = Rect::from_min_max(
                                Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
                                Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
                            );
                            paint_rounded_image(
                                ui,
                                draw_rect,
                                tex,
                                uv,
                                CornerRadius::same(Radius::CARD),
                                with_alpha(Color32::WHITE, alpha),
                            );
                        }

                        let painter = ui.painter();
                        let grad = Rect::from_min_max(
                            Pos2::new(draw_rect.left(), draw_rect.bottom() - 68.0),
                            draw_rect.max,
                        );
                        paint_vertical_gradient_rounded(
                            painter,
                            grad,
                            Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                            Color32::from_rgba_unmultiplied(10, 10, 13, 232),
                            12,
                            Radius::CARD,
                        );

                        let subtitle = match (entry.season, entry.episode) {
                            (Some(s), Some(e)) => format!("{}  ·  S{s}:E{e}", entry.item.title),
                            _ => entry.item.title.clone(),
                        };
                        let tg = painter.layout(
                            truncate_chars(&subtitle, 36),
                            font_bold(13.0),
                            Palette::INK,
                            draw_rect.width() - 20.0,
                        );
                        painter.galley(
                            Pos2::new(draw_rect.left() + 10.0, draw_rect.bottom() - 16.0 - tg.size().y),
                            tg,
                            Palette::INK,
                        );

                        // Netflix Red Progress Bar
                        let bar_bg = Rect::from_min_max(
                            Pos2::new(draw_rect.left() + 10.0, draw_rect.bottom() - 8.0),
                            Pos2::new(draw_rect.right() - 10.0, draw_rect.bottom() - 4.0),
                        );
                        painter.rect_filled(
                            bar_bg,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 55),
                        );
                        let frac = if entry.duration_secs > 10.0 {
                            (entry.position_secs / entry.duration_secs).clamp(0.05, 0.98) as f32
                        } else {
                            0.12
                        };
                        let bar_fg = Rect::from_min_max(
                            bar_bg.min,
                            Pos2::new(bar_bg.left() + bar_bg.width() * frac, bar_bg.bottom()),
                        );
                        painter.rect_filled(bar_fg, CornerRadius::same(2), app.accent_color());

                        painter.rect_stroke(
                            draw_rect,
                            CornerRadius::same(Radius::CARD),
                            Stroke::new(
                                1.0_f32,
                                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
                            ),
                            egui::StrokeKind::Inside,
                        );

                        if hover_e > 0.02 {
                            let x_center = Pos2::new(draw_rect.right() - 18.0, draw_rect.top() + 18.0);
                            let x_btn_rect = Rect::from_center_size(x_center, Vec2::splat(22.0));
                            let fill_alpha = ((132.0 + 56.0 * x_hover_e) * hover_e).round() as u8;
                            let stroke_alpha = ((38.0 + 78.0 * x_hover_e) * hover_e).round() as u8;
                            let glyph_alpha = (0.74 + 0.26 * x_hover_e) * hover_e;
                            painter.circle_filled(
                                x_btn_rect.center(),
                                11.0,
                                Color32::from_rgba_unmultiplied(12, 12, 16, fill_alpha),
                            );
                            painter.circle_stroke(
                                x_btn_rect.center(),
                                11.0,
                                Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, stroke_alpha),
                                ),
                            );
                            let half = 3.8_f32;
                            let c = x_btn_rect.center();
                            let glyph_stroke = Stroke::new(
                                1.5_f32,
                                with_alpha(Color32::WHITE, glyph_alpha),
                            );
                            painter.line_segment(
                                [Pos2::new(c.x - half, c.y - half), Pos2::new(c.x + half, c.y + half)],
                                glyph_stroke,
                            );
                            painter.line_segment(
                                [Pos2::new(c.x + half, c.y - half), Pos2::new(c.x - half, c.y + half)],
                                glyph_stroke,
                            );
                        }

                        if hovered {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if x_resp_pre.clicked() {
                            removed = Some((entry.item.media_type.clone(), entry.item.id));
                        } else if resp.clicked() && !x_hovered {
                            clicked = Some(entry.item.clone());
                        }
                    }
                });
                ui.add_space(GUTTER_X);
            });
            ui.add_space(4.0);
        });
    });

    if !rail.suppress_click {
        if let Some((media_type, media_id)) = removed {
            app.store.remove_history_item(&media_type, media_id);
        } else if let Some(item) = clicked {
            app.open_detail(item, false, &ctx);
        }
    }
}

/// Netflix Top 10 numbered rail (`218×230` slot, outlined big rank numbers with zero clipping).
fn render_top10_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    title: &str,
    items: &[MediaItem],
    dt: f32,
) {
    if items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(19.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(14.0);

    let rail_key = format!("top10_{title}");
    let top10_card_h = 230.0;
    let rail =
        render_horizontal_rail_with_paddles(ui, &rail_key, top10_card_h, false, dt, |ui| {
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(GUTTER_X);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for (idx, item) in items.iter().take(10).enumerate() {
                        let rank = idx + 1;
                        let (slot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(218.0, 230.0), egui::Sense::hover());

                        // Outlined big rank numeral (subtle crisp outline + deep obsidian interior, no clipping)
                        let num_text = format!("{rank}");
                        let font_sz = if rank == 10 { 74.0 } else { 96.0 };
                        let outline_col = Color32::from_rgb(84, 84, 96);
                        let fill_col = Color32::from_rgb(18, 18, 22);
                        let num_g_measure = ui.painter().layout_no_wrap(
                            num_text.clone(),
                            font_bold(font_sz),
                            outline_col,
                        );
                        let num_pos = Pos2::new(
                            slot_rect.left() + if rank == 10 { 0.0 } else { 8.0 },
                            slot_rect.bottom() - num_g_measure.size().y + 4.0,
                        );
                        for (ox, oy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
                            let g = ui.painter().layout_no_wrap(
                                num_text.clone(),
                                font_bold(font_sz),
                                outline_col,
                            );
                            ui.painter().galley(num_pos + Vec2::new(ox, oy), g, outline_col);
                        }
                        let fill_g = ui.painter().layout_no_wrap(num_text, font_bold(font_sz), fill_col);
                        ui.painter().galley(num_pos, fill_g, fill_col);

                        let poster_rect = Rect::from_min_size(
                            Pos2::new(slot_rect.left() + 68.0, slot_rect.top() + 4.0),
                            Vec2::new(148.0, 222.0),
                        );
                        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(poster_rect));
                        if poster_card_with_rect_ex(
                            app,
                            &mut child_ui,
                            item,
                            &format!("top10_{title}_{}", item.id),
                            poster_rect.size(),
                            idx,
                            dt,
                            true,
                        )
                        .is_some()
                        {
                            clicked = Some(item.clone());
                        }
                    }
                });
                ui.add_space(GUTTER_X);
            });
            ui.add_space(4.0);
        });
    });

    if !rail.suppress_click
        && let Some(item) = clicked
    {
        app.open_detail(item, false, &ctx);
    }
}

#[allow(dead_code)]
fn render_media_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    title: &str,
    items: &[MediaItem],
    dt: f32,
) {
    render_media_rail_with_subtitle(app, ui, title, title, None, items, dt);
}

pub(crate) fn render_media_rail_with_subtitle(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    rail_id: &str,
    title: &str,
    subtitle: Option<&str>,
    items: &[MediaItem],
    dt: f32,
) {
    render_paginated_media_rail(app, ui, rail_id, title, subtitle, items, RowSource::Static, dt);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_paginated_media_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    rail_id: &str,
    title: &str,
    subtitle: Option<&str>,
    items: &[MediaItem],
    source: RowSource,
    dt: f32,
) {
    if items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let layout = LayoutScale::for_viewport(ctx.screen_rect().width());
    let mut clicked_item: Option<(MediaItem, Rect)> = None;

    // Combine base items + horizontally paginated extra items (deduplicated, excluding hidden items)
    let mut combined: Vec<MediaItem> = Vec::with_capacity(
        items.len()
            + app
                .row_extra_items
                .get(rail_id)
                .map_or(0, |extra| extra.len()),
    );
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    for item in items {
        let key = (item.media_type.clone(), item.id);
        if !app.hidden_keys.contains(&key) && seen.insert(key) {
            combined.push(item.clone());
        }
    }
    if let Some(extra) = app.row_extra_items.get(rail_id) {
        for item in extra {
            let key = (item.media_type.clone(), item.id);
            if !app.hidden_keys.contains(&key) && seen.insert(key) {
                combined.push(item.clone());
            }
        }
    }
    if combined.is_empty() {
        return;
    }

    let is_loading = app.row_loading.contains(rail_id);
    let can_load_more = source != RowSource::Static && !app.row_exhausted.contains(rail_id);
    let live_accent = app.accent_color();

    padded_section(ui, layout.gutter_x, |ui, _| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                egui::RichText::new(title)
                    .font(font_bold(layout.section_title_size))
                    .color(Palette::INK),
            );
            if let Some(sub) = subtitle.filter(|s| !s.trim().is_empty()) {
                ui.label(
                    egui::RichText::new(sub)
                        .font(font_regular(13.0))
                        .color(Palette::INK_SECONDARY),
                );
            }
        });
    });
    ui.add_space(16.0);

    let rail = render_horizontal_rail_with_paddles(
        ui,
        rail_id,
        layout.poster_size.y,
        can_load_more,
        dt,
        |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(layout.gutter_x);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = layout.rail_gap;
                        for (idx, item) in combined.iter().enumerate() {
                            if let Some(card_rect) = poster_card_with_rect_ex(
                                app,
                                ui,
                                item,
                                &format!("{rail_id}_{}", item.id),
                                layout.poster_size,
                                idx,
                                dt,
                                true,
                            ) {
                                clicked_item = Some((item.clone(), card_rect));
                            }
                        }
                        if is_loading {
                            let spinner_w = (layout.poster_size.x * 0.62).clamp(96.0, 128.0);
                            let (spin_card_rect, _) = ui.allocate_exact_size(
                                Vec2::new(spinner_w, layout.poster_size.y),
                                egui::Sense::hover(),
                            );
                            let painter = ui.painter();
                            painter.rect_filled(
                                spin_card_rect,
                                CornerRadius::same(Radius::CARD),
                                Color32::from_rgba_unmultiplied(22, 22, 30, 195),
                            );
                            painter.rect_stroke(
                                spin_card_rect,
                                CornerRadius::same(Radius::CARD),
                                Stroke::new(1.0_f32, Palette::BORDER),
                                egui::StrokeKind::Inside,
                            );
                            let t = ctx.input(|i| i.time);
                            paint_spinner(
                                painter,
                                spin_card_rect.center(),
                                12.0,
                                2.4,
                                with_alpha(live_accent, 0.9),
                                t,
                            );
                            ctx.request_repaint();
                        }
                    });
                    ui.add_space(layout.gutter_x);
                });
                ui.add_space(4.0);
            });
        },
    );

    if rail.want_load_more && can_load_more {
        app.load_more_row_items(rail_id, source, &ctx);
    }

    if !rail.suppress_click
        && let Some((item, rect)) = clicked_item
    {
        app.open_detail_from_rect(item, false, Some(rect), &ctx);
    }
}

fn render_search_results(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(
                egui::RichText::new(format!("Results for \"{}\"", app.search_query.trim()))
                    .font(font_bold(22.0))
                    .color(Palette::INK),
            );
            if app.searching {
                let (srect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                paint_spinner(
                    ui.painter(),
                    srect.center(),
                    8.5,
                    2.2_f32,
                    app.accent_color(),
                    ctx.input(|i| i.time),
                );
                ctx.request_repaint();
            }
        });
    });
    ui.add_space(18.0);

    let results = app.search_results.clone();
    if results.is_empty() && !app.searching {
        padded_section(ui, GUTTER_X, |ui, _| {
            ui.label(
                egui::RichText::new("No matching titles found.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "search", &results, &mut clicked, dt);
    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

fn render_my_list_grid(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new(crate::i18n::tr(app.app_language(), "home.my_list"))
                .font(font_bold(24.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(18.0);

    let list = app.store.watchlist.clone();
    if list.is_empty() {
        padded_section(ui, GUTTER_X, |ui, _| {
            ui.label(
                egui::RichText::new("Titles you add to My List will appear here.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "mylist", &list, &mut clicked, dt);
    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

pub fn render_poster_grid(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    salt: &str,
    items: &[MediaItem],
    clicked: &mut Option<MediaItem>,
    dt: f32,
) {
    padded_section(ui, GUTTER_X, |ui, avail_w| {
        let min_card_w = 172.0_f32;
        let gap = 16.0_f32;
        let cols = ((avail_w + gap) / (min_card_w + gap)).floor().max(2.0) as usize;
        let card_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;

        for (row_idx, chunk) in items.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col_idx, item) in chunk.iter().enumerate() {
                    if poster_card(
                        app,
                        ui,
                        item,
                        &format!("{salt}_{row_idx}_{}", item.id),
                        Vec2::new(card_w, card_w * 1.5),
                        row_idx * cols + col_idx,
                        dt,
                    ) {
                        *clicked = Some(item.clone());
                    }
                }
            });
            ui.add_space(18.0);
        }
    });
}

pub fn poster_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
    stagger_idx: usize,
    dt: f32,
) -> bool {
    poster_card_with_rect(app, ui, item, id_salt, size, stagger_idx, dt).is_some()
}

pub fn poster_card_with_rect(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
    stagger_idx: usize,
    dt: f32,
) -> Option<Rect> {
    poster_card_with_rect_ex(app, ui, item, id_salt, size, stagger_idx, dt, false)
}

#[allow(clippy::too_many_arguments)]
fn poster_card_with_rect_ex(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
    stagger_idx: usize,
    dt: f32,
    allow_hide: bool,
) -> Option<Rect> {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(id_salt);
    let hide_id = id.with("not_interested");
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let prev_hide_hov = if allow_hide {
        ctx.data_mut(|d| d.get_temp::<bool>(hide_id.with("prev_hov")).unwrap_or(false))
    } else {
        false
    };
    let hovered = response.hovered() || prev_hide_hov;
    let pressed = response.is_pointer_button_down_on();

    // Staggered entrance on tab switch (35ms/item, capped at 8 items; pure <=150ms fade under reduced motion)
    let tab_elapsed = app.nav_tab_changed_at.elapsed().as_secs_f32();
    let enter_dur = fade_duration(0.24, reduced);
    let enter_p = if reduced {
        crate::motion::progress(tab_elapsed, enter_dur)
    } else {
        stagger_progress(tab_elapsed, stagger_idx, 0.035, enter_dur)
    };
    if enter_p < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = ease_out_quint(enter_p);
    let enter_y = if reduced { 0.0 } else { (1.0 - enter_e) * 10.0 };

    // Critically damped spring hover (spring-snappy ζ = 1.0) + exp_decay press
    let spring_id = id.with("hover_spring");
    let mut hover_sp = ctx.data_mut(|d| {
        d.get_temp::<Spring>(spring_id)
            .unwrap_or_else(|| Spring::snappy(0.0))
    });
    hover_sp.target = if hovered { 1.0 } else { 0.0 };
    if hover_sp.step_with_motion(dt, reduced) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(spring_id, hover_sp));
    let hover_v = hover_sp.value.clamp(0.0, 1.05);

    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

    let scale = if reduced {
        1.0
    } else {
        (1.0 + 0.03 * hover_v) * (1.0 - 0.03 * press_e)
    };
    let lift_y = if reduced { 0.0 } else { -3.0 * hover_v + enter_y };
    let draw_rect = Rect::from_center_size(
        rect.center() + Vec2::new(0.0, lift_y),
        rect.size() * scale,
    );

    let h_clamped = hover_v.clamp(0.0, 1.0);
    if h_clamped > 0.02 {
        paint_elevation_shadow(ui.painter(), draw_rect, Radius::CARD, h_clamped * enter_e * 0.65);
    }

    let poster_loaded = if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url) {
            if alpha < 0.99 {
                paint_skeleton_rect(ui, draw_rect, Radius::CARD);
            }
            let base_uv = cover_uv(img_size, draw_rect.size());
            let zoom = if reduced { 0.0 } else { 0.022 * h_clamped };
            let uv = Rect::from_min_max(
                Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
                Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
            );
            paint_rounded_image(
                ui,
                draw_rect,
                tex,
                uv,
                CornerRadius::same(Radius::CARD),
                with_alpha(Color32::WHITE, alpha * enter_e),
            );
            true
        } else {
            paint_skeleton_rect(ui, draw_rect, Radius::CARD);
            false
        }
    } else {
        ui.painter().rect_filled(
            draw_rect,
            CornerRadius::same(Radius::CARD),
            with_alpha(Palette::ELEVATED, enter_e),
        );
        false
    };
    let _ = poster_loaded;

    let painter = ui.painter();
    if h_clamped > 0.02 {
        let foot = Rect::from_min_max(
            Pos2::new(draw_rect.left(), draw_rect.bottom() - 74.0),
            draw_rect.max,
        );
        paint_vertical_gradient_rounded(
            painter,
            foot,
            Color32::from_rgba_unmultiplied(10, 10, 13, 0),
            Color32::from_rgba_unmultiplied(10, 10, 13, (232.0 * h_clamped * enter_e) as u8),
            12,
            Radius::CARD,
        );
        let title_galley = painter.layout(
            truncate_chars(&item.title, 34),
            font_bold(13.0),
            with_alpha(Palette::INK, h_clamped * enter_e),
            draw_rect.width() - 18.0,
        );
        painter.galley(
            Pos2::new(
                draw_rect.left() + 9.0,
                draw_rect.bottom() - 28.0 - title_galley.size().y * 0.5,
            ),
            title_galley,
            with_alpha(Palette::INK, h_clamped * enter_e),
        );
    }

    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(
            1.0_f32 + 0.5 * h_clamped,
            with_alpha(lerp_color(Palette::BORDER, Palette::BORDER_HOVER, h_clamped), enter_e),
        ),
        egui::StrokeKind::Inside,
    );

    let mut hide_clicked = false;
    if allow_hide && h_clamped > 0.15 {
        let hide_center = Pos2::new(draw_rect.right() - 18.0, draw_rect.top() + 18.0);
        let hide_hit_rect = Rect::from_center_size(hide_center, Vec2::splat(28.0));
        let hide_resp = ui
            .interact(hide_hit_rect, hide_id, egui::Sense::click())
            .on_hover_text("Not interested");
        let hide_hov_now = hide_resp.hovered();
        ctx.data_mut(|d| d.insert_temp(hide_id.with("prev_hov"), hide_hov_now));

        let h_hov = if reduced {
            if hide_hov_now { 1.0 } else { 0.0 }
        } else {
            animate_exp_bool(&ctx, hide_id.with("h"), hide_hov_now, 18.0, 14.0, dt)
        };
        let h_prs = if reduced {
            0.0
        } else {
            animate_exp_bool(&ctx, hide_id.with("p"), hide_resp.is_pointer_button_down_on(), 28.0, 22.0, dt)
        };
        let btn_scale = 1.0 - 0.03 * h_prs;
        let vis_r = 12.0 * btn_scale;
        let btn_alpha = (((h_clamped - 0.15) / 0.85).clamp(0.0, 1.0)) * enter_e;

        let hp = ui.painter();
        hp.circle_filled(
            hide_center,
            vis_r,
            with_alpha(lerp_color(Palette::GLASS_BG, Palette::ELEVATED_HOVER, h_hov), btn_alpha),
        );
        hp.circle_stroke(
            hide_center,
            vis_r,
            Stroke::new(
                1.0_f32,
                with_alpha(lerp_color(Palette::BORDER, Palette::BORDER_HOVER, h_hov), btn_alpha),
            ),
        );
        paint_icon(
            hp,
            Rect::from_center_size(hide_center, Vec2::splat(10.0 * btn_scale)),
            Icon::Close,
            with_alpha(lerp_color(Palette::INK_SECONDARY, Palette::INK, h_hov), btn_alpha),
        );

        if hide_hov_now {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hide_resp.clicked() {
            hide_clicked = true;
        }
    } else if allow_hide {
        ctx.data_mut(|d| d.insert_temp(hide_id.with("prev_hov"), false));
    }

    if hide_clicked {
        app.mark_not_interested(item);
        return None;
    }

    if hovered && !app.command_palette.open {
        let key = (item.media_type.clone(), item.id);
        let frame_nr = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_hover_preview_frame_hit"), frame_nr));

        let dwell_ms = u64::from(app.settings_page.harbor.hover_preview_dwell_ms.clamp(250, 2000));
        if app.hover_preview.hovered_key.as_ref() != Some(&key) {
            app.hover_preview.hovered_key = Some(key);
            app.hover_preview.hovered_since = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(dwell_ms));
        } else {
            let already_active = app
                .hover_preview
                .active_item
                .as_ref()
                .map(|a| a.media_type == item.media_type && a.id == item.id)
                .unwrap_or(false);
            if !already_active
                && let Some(since) = app.hover_preview.hovered_since
            {
                let dwell = Duration::from_millis(dwell_ms);
                let elapsed = since.elapsed();
                if elapsed >= dwell {
                    app.hover_preview.active_item = Some(item.clone());
                    app.hover_preview.active_rect = Some(rect);
                    app.hover_preview.open_anim = 0.0;
                    app.hover_preview.trailer_requested_for = None;
                    ctx.request_repaint();
                } else {
                    let rem = dwell.saturating_sub(elapsed);
                    ctx.request_repaint_after(rem.max(Duration::from_millis(16)));
                }
            }
        }
    }

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() {
        app.hover_preview.clear();
        app.stop_hover_preview_trailer();
        Some(draw_rect)
    } else {
        None
    }
}

fn render_hover_preview_card(app: &mut VelvetApp, ctx: &egui::Context, dt: f32) {
    let scrolled = ctx.input(|i| i.smooth_scroll_delta.length_sq() > 1.0);
    if scrolled || app.command_palette.open {
        if app.hover_preview.active_item.is_some()
            || app.hover_preview.hovered_key.is_some()
            || app.hover_preview.trailer_requested_for.is_some()
        {
            app.hover_preview.clear();
            app.stop_hover_preview_trailer();
        }
        return;
    }

    // If dwelling before activation and pointer moved off all cards, reset dwell timer.
    let frame_nr = ctx.cumulative_pass_nr();
    let hit_this_frame = ctx
        .data_mut(|d| d.get_temp::<u64>(egui::Id::new("velvet_hover_preview_frame_hit")))
        .map(|f| f == frame_nr)
        .unwrap_or(false);
    if app.hover_preview.active_item.is_none() {
        if !hit_this_frame && app.hover_preview.hovered_key.is_some() {
            app.hover_preview.hovered_key = None;
            app.hover_preview.hovered_since = None;
        }
        return;
    }

    let (Some(item), Some(active_rect)) = (
        app.hover_preview.active_item.clone(),
        app.hover_preview.active_rect,
    ) else {
        return;
    };

    let popup_w = 280.0_f32;
    let media_h = 158.0_f32; // 16:9
    let body_h = 116.0_f32;
    let popup_size = Vec2::new(popup_w, media_h + body_h);
    let viewport = ctx.screen_rect().shrink(16.0);
    let raw_min = active_rect.center() - popup_size * 0.5;
    let clamped_x = raw_min
        .x
        .clamp(viewport.left(), (viewport.right() - popup_size.x).max(viewport.left()));
    let clamped_y = raw_min
        .y
        .clamp(viewport.top(), (viewport.bottom() - popup_size.y).max(viewport.top()));
    let popup_rect = Rect::from_min_size(Pos2::new(clamped_x, clamped_y), popup_size);

    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    let still_inside = pointer_pos
        .map(|p| active_rect.expand(12.0).contains(p) || popup_rect.expand(6.0).contains(p))
        .unwrap_or(false);
    if !still_inside {
        app.hover_preview.clear();
        app.stop_hover_preview_trailer();
        return;
    }

    let reduced = is_reduced_motion(ctx);
    let anim_dur = if reduced { 0.15 } else { 0.22 };
    app.hover_preview.open_anim = (app.hover_preview.open_anim + dt / anim_dur).min(1.0);
    if app.hover_preview.open_anim < 1.0 {
        ctx.request_repaint();
    }
    let eased = if reduced {
        app.hover_preview.open_anim
    } else {
        ease_out_quint(app.hover_preview.open_anim)
    };
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * eased };
    let anim_rect = Rect::from_center_size(popup_rect.center(), popup_rect.size() * scale);

    // Start single pooled muted <=720p mpv preview once card is past halfway open.
    let key = (item.media_type.clone(), item.id);
    if app.hover_preview.open_anim > 0.5
        && app.hover_preview.trailer_requested_for.as_ref() != Some(&key)
    {
        app.hover_preview.trailer_requested_for = Some(key.clone());
        app.start_hover_preview_trailer(item.clone());
    }

    let live_tex = app.hover_preview_texture();
    if live_tex.is_some() {
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    let in_watchlist = app.store.is_in_watchlist(&item.media_type, item.id);
    let mut act_play = false;
    let mut act_toggle_list = false;
    let mut act_more_info = false;
    let mut act_not_interested = false;
    let mut act_open_card = false;

    egui::Area::new(egui::Id::new("velvet_hover_preview"))
        .order(egui::Order::Foreground)
        .fixed_pos(anim_rect.min)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(eased);
            let (card_rect, card_resp) =
                ui.allocate_exact_size(anim_rect.size(), egui::Sense::click());
            let painter = ui.painter();
            paint_elevation_shadow(painter, card_rect, Radius::POPOVER, 0.85 * eased);
            painter.rect_filled(card_rect, CornerRadius::same(Radius::POPOVER), Palette::SURFACE);

            // Top 16:9 media area (live muted mpv preview frame or backdrop/poster)
            let scaled_media_h = media_h * scale;
            let media_rect = Rect::from_min_size(
                card_rect.min,
                Vec2::new(card_rect.width(), scaled_media_h),
            );
            let top_round = CornerRadius {
                nw: Radius::POPOVER,
                ne: Radius::POPOVER,
                sw: 0,
                se: 0,
            };

            if let Some(tex_id) = live_tex {
                paint_rounded_image(
                    ui,
                    media_rect,
                    tex_id,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    top_round,
                    with_alpha(Color32::WHITE, eased),
                );
                let pill_sz = measure_badge(ui.painter(), "MUTED PREVIEW");
                paint_badge(
                    ui.painter(),
                    Pos2::new(
                        media_rect.right() - pill_sz.x - 8.0,
                        media_rect.bottom() - pill_sz.y - 8.0,
                    ),
                    "MUTED PREVIEW",
                    Palette::INK_SECONDARY,
                    Color32::from_rgba_unmultiplied(10, 10, 13, 210),
                    Some(Palette::BORDER),
                );
            } else {
                if let Some(url) = item.backdrop_url.as_deref().or(item.poster_url.as_deref()) {
                    if let Some((tex, size, alpha)) = app.images.get_or_load(ctx, url) {
                        let uv = cover_uv(size, media_rect.size());
                        paint_rounded_image(
                            ui,
                            media_rect,
                            tex,
                            uv,
                            top_round,
                            with_alpha(Color32::WHITE, alpha * eased),
                        );
                    } else {
                        ui.painter().rect_filled(media_rect, top_round, Palette::ELEVATED);
                    }
                } else {
                    ui.painter().rect_filled(media_rect, top_round, Palette::ELEVATED);
                }
                if app.hover_preview.trailer_requested_for.as_ref() == Some(&key) {
                    let pill_sz = measure_badge(ui.painter(), "LOADING PREVIEW");
                    paint_badge(
                        ui.painter(),
                        Pos2::new(
                            media_rect.right() - pill_sz.x - 8.0,
                            media_rect.top() + 8.0,
                        ),
                        "LOADING PREVIEW",
                        Palette::INK_SECONDARY,
                        Color32::from_rgba_unmultiplied(10, 10, 13, 210),
                        Some(Palette::BORDER),
                    );
                }
            }

            // Subtle bottom fade from media into card surface
            let fade_rect = Rect::from_min_max(
                Pos2::new(media_rect.left(), media_rect.bottom() - 36.0),
                media_rect.max,
            );
            paint_vertical_gradient(
                ui.painter(),
                fade_rect,
                Color32::from_rgba_unmultiplied(20, 20, 24, 0),
                Palette::SURFACE,
                10,
            );

            // Body area: Quick Actions row + compact metadata
            let body_rect = Rect::from_min_max(
                Pos2::new(card_rect.left() + 14.0, media_rect.bottom() + 8.0),
                Pos2::new(card_rect.right() - 14.0, card_rect.bottom() - 10.0),
            );
            let mut pointer_on_button = false;
            let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
            body_ui.style_mut().interaction.selectable_labels = false;
            body_ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    let hp_lang = app.app_language().to_owned();
                    let hp_accent = app.accent_color();
                    let play_resp = hover_preview_icon_btn(
                        ui,
                        ctx,
                        "hp_play",
                        Icon::Play,
                        crate::i18n::tr(&hp_lang, "detail.play"),
                        true,
                        hp_accent,
                        dt,
                    );
                    if play_resp.hovered()
                        || play_resp.is_pointer_button_down_on()
                        || pointer_pos.is_some_and(|p| play_resp.rect.contains(p))
                    {
                        pointer_on_button = true;
                    }
                    if play_resp.clicked() {
                        act_play = true;
                    }

                    let list_resp = hover_preview_icon_btn(
                        ui,
                        ctx,
                        "hp_list",
                        if in_watchlist { Icon::Check } else { Icon::Plus },
                        if in_watchlist { "Remove from My List" } else { "Add to My List" },
                        false,
                        hp_accent,
                        dt,
                    );
                    if list_resp.hovered()
                        || list_resp.is_pointer_button_down_on()
                        || pointer_pos.is_some_and(|p| list_resp.rect.contains(p))
                    {
                        pointer_on_button = true;
                    }
                    if list_resp.clicked() {
                        act_toggle_list = true;
                    }

                    let info_resp = hover_preview_icon_btn(
                        ui,
                        ctx,
                        "hp_info",
                        Icon::Info,
                        "More Info",
                        false,
                        hp_accent,
                        dt,
                    );
                    if info_resp.hovered()
                        || info_resp.is_pointer_button_down_on()
                        || pointer_pos.is_some_and(|p| info_resp.rect.contains(p))
                    {
                        pointer_on_button = true;
                    }
                    if info_resp.clicked() {
                        act_more_info = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let hide_resp = hover_preview_icon_btn(
                            ui,
                            ctx,
                            "hp_hide",
                            Icon::Close,
                            "Not interested",
                            false,
                            hp_accent,
                            dt,
                        );
                        if hide_resp.hovered()
                            || hide_resp.is_pointer_button_down_on()
                            || pointer_pos.is_some_and(|p| hide_resp.rect.contains(p))
                        {
                            pointer_on_button = true;
                        }
                        if hide_resp.clicked() {
                            act_not_interested = true;
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(truncate_chars(&item.title, 34))
                        .font(font_bold(14.0))
                        .color(Palette::INK),
                );
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let match_pct = ((item.rating * 10.0).round() as u32).clamp(60, 99);
                    if app.settings_page.harbor.show_tmdb_badge {
                        ui.label(
                            egui::RichText::new(format!("{match_pct}% Match"))
                                .font(font_bold(12.0))
                                .color(Palette::EMERALD),
                        );
                    }
                    if let Some(year) = item.year.as_deref() {
                        ui.label(
                            egui::RichText::new(year)
                                .font(font_regular(12.0))
                                .color(Palette::INK_SECONDARY),
                        );
                    }
                    if app.settings_page.harbor.show_imdb_badge
                        && let Some(imdb) = item.imdb_rating
                    {
                        let score_txt = velvet_core::imdb::format_imdb_badge(imdb, item.imdb_votes);
                        let label = format!("IMDb {score_txt}");
                        let b_sz = measure_badge(ui.painter(), &label);
                        let (brect, _) = ui.allocate_exact_size(b_sz, egui::Sense::empty());
                        paint_badge(
                            ui.painter(),
                            Pos2::new(brect.left(), brect.center().y - b_sz.y * 0.5),
                            &label,
                            Color32::from_rgb(12, 12, 14),
                            Palette::GOLD,
                            None,
                        );
                    }
                });
            });

            ui.painter().rect_stroke(
                card_rect,
                CornerRadius::same(Radius::POPOVER),
                Stroke::new(1.0_f32, Palette::BORDER_HOVER),
                egui::StrokeKind::Inside,
            );

            if card_resp.hovered()
                || (!pointer_on_button && pointer_pos.is_some_and(|p| card_rect.contains(p)))
            {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            let button_clicked =
                act_play || act_toggle_list || act_more_info || act_not_interested;
            if !button_clicked && !pointer_on_button && card_resp.clicked() {
                act_open_card = true;
            }
        });

    if act_play {
        app.hover_preview.clear();
        app.stop_hover_preview_trailer();
        app.open_detail_from_rect(item, true, Some(active_rect), ctx);
    } else if act_toggle_list {
        app.store.toggle_watchlist(item);
    } else if act_more_info || act_open_card {
        app.hover_preview.clear();
        app.stop_hover_preview_trailer();
        app.open_detail_from_rect(item, false, Some(active_rect), ctx);
    } else if act_not_interested {
        app.mark_not_interested(&item);
        app.hover_preview.clear();
        app.stop_hover_preview_trailer();
    }
}

fn contrast_on_accent(accent: Color32) -> Color32 {
    let lum = 0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
    if lum > 160.0 {
        Color32::from_rgb(13, 13, 16)
    } else {
        Color32::WHITE
    }
}

fn accent_hover_fill(accent: Color32) -> Color32 {
    let lum = 0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
    if lum > 160.0 {
        lerp_color(accent, Color32::from_rgb(13, 13, 16), 0.10)
    } else {
        lerp_color(accent, Color32::WHITE, 0.14)
    }
}

#[allow(clippy::too_many_arguments)]
fn hover_preview_icon_btn(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    salt: &str,
    icon: Icon,
    tooltip: &str,
    primary: bool,
    accent: Color32,
    dt: f32,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::click());
    let resp = resp.on_hover_text(tooltip);
    let hov = animate_exp_bool(ctx, id.with("h"), resp.hovered(), 18.0, 14.0, dt);
    let prs = animate_exp_bool(
        ctx,
        id.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(ui.ctx()) { 1.0 } else { 1.0 - 0.03 * prs };
    let r = 16.0 * scale;
    let center = rect.center();
    let painter = ui.painter();

    let (fill, stroke_col, icon_col) = if primary {
        let f = lerp_color(accent, accent_hover_fill(accent), hov);
        (f, Color32::TRANSPARENT, contrast_on_accent(f))
    } else {
        (
            lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hov),
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hov),
            lerp_color(Palette::INK_SECONDARY, Palette::INK, hov),
        )
    };

    painter.circle_filled(center, r, fill);
    if stroke_col != Color32::TRANSPARENT {
        painter.circle_stroke(center, r, Stroke::new(1.0_f32, stroke_col));
    }
    paint_icon(
        painter,
        Rect::from_center_size(
            center + if icon == Icon::Play { Vec2::new(1.0, 0.0) } else { Vec2::ZERO },
            Vec2::splat(13.0 * scale),
        ),
        icon,
        icon_col,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn collect_anime_hero_pool(
    anime_rows: &[CatalogRow],
    anime_grid: &[MediaItem],
    feed: &HomeFeed,
    hidden_keys: &HashSet<(String, u64)>,
) -> Vec<MediaItem> {
    let mut out: Vec<MediaItem> = Vec::new();
    let try_push = |out: &mut Vec<MediaItem>, item: &MediaItem| {
        if out.len() >= 12 {
            return;
        }
        if is_hidden(hidden_keys, item) {
            return;
        }
        if item.backdrop_url.is_some()
            && !item.overview.trim().is_empty()
            && !out
                .iter()
                .any(|x| x.id == item.id && x.media_type == item.media_type)
        {
            out.push(item.clone());
        }
    };

    for row in anime_rows {
        for item in &row.items {
            try_push(&mut out, item);
        }
    }
    for item in anime_grid {
        try_push(&mut out, item);
    }
    if out.is_empty() {
        for item in feed.anime_tv.iter().chain(feed.anime_movies.iter()) {
            try_push(&mut out, item);
        }
    }
    out
}

fn anime_season_label(lang: &str, season: AnimeSeason) -> &'static str {
    match season {
        AnimeSeason::All => crate::i18n::tr(lang, "anime.all_seasons"),
        AnimeSeason::Winter => crate::i18n::tr(lang, "anime.winter"),
        AnimeSeason::Spring => crate::i18n::tr(lang, "anime.spring"),
        AnimeSeason::Summer => crate::i18n::tr(lang, "anime.summer"),
        AnimeSeason::Fall => crate::i18n::tr(lang, "anime.fall"),
    }
}

fn render_anime_tab(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    let live_accent = app.accent_color();

    render_anime_filter_bar(app, ui, live_accent, dt);
    ui.add_space(24.0);

    let is_filtered = app.is_anime_filtered();

    if app.anime_loading && app.anime_rows.is_empty() && app.anime_grid_items.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            let (spin_rect, _) =
                ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
            let t = ctx.input(|i| i.time);
            paint_spinner(ui.painter(), spin_rect.center(), 11.0, 2.4, live_accent, t);
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Loading anime catalog...")
                    .font(font_regular(13.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        ctx.request_repaint();
        return;
    }

    let mut first_rail = true;
    let mut seen_leading: HashSet<(String, u64)> = HashSet::new();
    let rows = app.anime_rows.clone();
    for row in &rows {
        let items = demote_seen_leading(
            dedup_filter_hidden(&row.items, &app.hidden_keys),
            &mut seen_leading,
            6,
        );
        if !items.is_empty() {
            if !first_rail {
                ui.add_space(28.0);
            }
            first_rail = false;
            let rail_id = format!("anime_row_{}", row.id);
            render_paginated_media_rail(
                app,
                ui,
                &rail_id,
                &row.title,
                None,
                &items,
                row.source.clone(),
                dt,
            );
        }
    }

    if is_filtered {
        let grid_items = dedup_filter_hidden(&app.anime_grid_items, &app.hidden_keys);
        if !grid_items.is_empty() {
            if !first_rail {
                ui.add_space(32.0);
            }
            let heading = match (app.anime_kind, app.anime_season, app.anime_year) {
                (AnimeKind::Seasons, s, Some(y)) if s != AnimeSeason::All => {
                    format!("All {} {y} Anime", s.label())
                }
                (AnimeKind::Seasons, _, Some(y)) => format!("All {y} Anime Series"),
                (AnimeKind::Movies, _, Some(y)) => format!("All {y} Anime Movies"),
                (AnimeKind::Seasons, s, None) if s != AnimeSeason::All => {
                    format!("All {} Anime", s.label())
                }
                _ => "All Matching Anime".to_owned(),
            };
            padded_section(ui, GUTTER_X, |ui, _| {
                ui.label(
                    egui::RichText::new(heading)
                        .font(font_bold(19.0))
                        .color(Palette::INK),
                );
            });
            ui.add_space(16.0);
            let mut clicked: Option<MediaItem> = None;
            render_poster_grid(app, ui, "anime_filtered_grid", &grid_items, &mut clicked, dt);
            if let Some(item) = clicked {
                app.open_detail(item, false, &ctx);
            }
        } else if !app.anime_loading && rows.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("No anime found for this filter")
                        .font(font_bold(17.0))
                        .color(Palette::INK),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Try another year or season.")
                        .font(font_regular(13.0))
                        .color(Palette::INK_SECONDARY),
                );
            });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnimeDropdownKind {
    Year,
    Season,
}

#[derive(Clone, Copy, Default)]
struct AnimeDropdownState {
    open: Option<AnimeDropdownKind>,
    anim: f32,
}

#[derive(Clone, Copy)]
struct AnimeTabIndicatorState {
    kind: AnimeKind,
    start_x: f32,
    start_w: f32,
    target_x: f32,
    target_w: f32,
    cur_x: f32,
    cur_w: f32,
    t: f32,
}

fn lerp_premul(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |u: u8, v: u8| -> u8 {
        (u as f32 + (v as f32 - u as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn paint_glass_dropdown_trigger(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    width: f32,
    is_open: bool,
    dt: f32,
) -> egui::Response {
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
    let hov = animate_exp_bool(ctx, id.with("hov"), resp.hovered() || is_open, 18.0, 14.0, dt);
    let prs = animate_exp_bool(
        ctx,
        id.with("prs"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(ctx) {
        1.0
    } else {
        1.0 - 0.03 * prs
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let fill = lerp_premul(
        Color32::from_rgba_premultiplied(20, 20, 24, 24),
        Color32::from_rgba_premultiplied(36, 36, 42, 36),
        hov,
    );
    let rim = Color32::from_rgba_premultiplied(28, 28, 32, 28);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(10), fill);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, rim),
        egui::StrokeKind::Inside,
    );

    painter.text(
        Pos2::new(draw_rect.left() + 13.0, draw_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font_bold(13.0),
        Palette::INK,
    );

    let chevron_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 16.0, draw_rect.center().y),
        Vec2::splat(13.0 * scale),
    );
    let chevron_col = lerp_color(
        Color32::from_rgba_unmultiplied(255, 255, 255, 185),
        Palette::INK,
        hov,
    );
    paint_icon(painter, chevron_rect, Icon::ChevronDown, chevron_col);

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[allow(clippy::too_many_arguments)]
fn paint_glass_dropdown_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: (&str, usize),
    label: &str,
    selected: bool,
    live_accent: Color32,
    row_w: f32,
    dt: f32,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 32.0), egui::Sense::click());
    let hov = animate_exp_bool(ctx, id, resp.hovered(), 22.0, 16.0, dt);

    if hov > 0.005 {
        let pill_fill = lerp_premul(
            Color32::TRANSPARENT,
            Color32::from_rgba_premultiplied(30, 30, 36, 30),
            hov,
        );
        ui.painter()
            .rect_filled(rect, CornerRadius::same(10), pill_fill);
    }

    if selected {
        let check_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 15.0, rect.center().y),
            Vec2::splat(13.0),
        );
        paint_icon(ui.painter(), check_rect, Icon::Check, live_accent);
    }

    let text_col = if selected {
        Palette::INK
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, 195),
            Palette::INK,
            hov,
        )
    };
    ui.painter().text(
        Pos2::new(rect.left() + 31.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if selected {
            font_bold(13.0)
        } else {
            font_regular(13.0)
        },
        text_col,
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn render_anime_filter_bar(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    live_accent: Color32,
    dt: f32,
) {
    let ctx = ui.ctx().clone();
    let lang = app.app_language().to_owned();
    let mut changed = false;

    let dd_state_id = egui::Id::new("anime_glass_dropdown_state");
    let mut dd_state = ctx.data_mut(|d| {
        d.get_temp::<AnimeDropdownState>(dd_state_id)
            .unwrap_or_default()
    });
    if app.anime_kind != AnimeKind::Seasons && dd_state.open == Some(AnimeDropdownKind::Season) {
        dd_state.open = None;
        dd_state.anim = 0.0;
    }
    let prev_open = dd_state.open;

    let mut year_trigger_rect: Option<Rect> = None;
    let mut season_trigger_rect: Option<Rect> = None;

    padded_section(ui, GUTTER_X, |ui, content_w| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(content_w, 34.0), egui::Sense::hover());
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(bar_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.set_min_size(bar_rect.size());
                ui.set_max_size(bar_rect.size());
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);

                // 1. Left side: Seasons & Movies borderless text tabs with live-accent underline strip
                let mut active_tab_rect: Option<Rect> = None;
                for (idx, (kind, key, label)) in [
                    (
                        AnimeKind::Seasons,
                        "anime.seasons",
                        crate::i18n::tr(&lang, "anime.seasons"),
                    ),
                    (
                        AnimeKind::Movies,
                        "anime.movies",
                        crate::i18n::tr(&lang, "anime.movies"),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let active = app.anime_kind == kind;
                    let id = ui.make_persistent_id(("anime_kind_tab", key));
                    let bold_galley = ui.painter().layout_no_wrap(
                        label.to_owned(),
                        font_bold(14.5),
                        Palette::INK,
                    );
                    let tab_w = bold_galley.size().x.ceil();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(tab_w, 34.0), egui::Sense::click());
                    let hov = animate_exp_bool(&ctx, id, resp.hovered(), 18.0, 14.0, dt);
                    let text_col = if active {
                        Palette::INK
                    } else {
                        lerp_color(
                            Color32::from_rgba_unmultiplied(255, 255, 255, 155),
                            Palette::INK,
                            hov,
                        )
                    };
                    ui.painter().text(
                        Pos2::new(rect.center().x, bar_rect.center().y),
                        egui::Align2::CENTER_CENTER,
                    label,
                    if active {
                        font_bold(14.5)
                    } else {
                        font_regular(14.5)
                    },
                    text_col,
                );
                if active {
                    active_tab_rect = Some(rect);
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && app.anime_kind != kind {
                    app.anime_kind = kind;
                    dd_state.open = None;
                    dd_state.anim = 0.0;
                    changed = true;
                }
                if idx == 0 {
                    ui.add_space(22.0);
                }
            }

            if let Some(trect) = active_tab_rect {
                let ind_id = egui::Id::new("anime_kind_indicator_state");
                let reduced = is_reduced_motion(&ctx);
                let mut ind = ctx.data_mut(|d| {
                    d.get_temp::<AnimeTabIndicatorState>(ind_id).unwrap_or(
                        AnimeTabIndicatorState {
                            kind: app.anime_kind,
                            start_x: trect.left(),
                            start_w: trect.width(),
                            target_x: trect.left(),
                            target_w: trect.width(),
                            cur_x: trect.left(),
                            cur_w: trect.width(),
                            t: 1.0,
                        },
                    )
                });
                if ind.kind != app.anime_kind {
                    ind.kind = app.anime_kind;
                    ind.start_x = ind.cur_x;
                    ind.start_w = ind.cur_w;
                    ind.target_x = trect.left();
                    ind.target_w = trect.width();
                    ind.t = if reduced { 1.0 } else { 0.0 };
                } else if (ind.target_x - trect.left()).abs() > 0.5
                    || (ind.target_w - trect.width()).abs() > 0.5
                {
                    ind.target_x = trect.left();
                    ind.target_w = trect.width();
                    if ind.t >= 1.0 || reduced {
                        ind.cur_x = trect.left();
                        ind.cur_w = trect.width();
                    }
                }
                if ind.t < 1.0 {
                    ind.t = (ind.t + dt / 0.18).min(1.0);
                    let e = ease_out_quint(ind.t);
                    ind.cur_x = ind.start_x + (ind.target_x - ind.start_x) * e;
                    ind.cur_w = ind.start_w + (ind.target_w - ind.start_w) * e;
                    ctx.request_repaint();
                } else {
                    ind.cur_x = ind.target_x;
                    ind.cur_w = ind.target_w;
                }
                ctx.data_mut(|d| d.insert_temp(ind_id, ind));

                let ind_rect = Rect::from_min_size(
                    Pos2::new(ind.cur_x, bar_rect.bottom() - 2.5),
                    Vec2::new(ind.cur_w.max(16.0), 2.5),
                );
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(2), live_accent);
            }

            // 2. Far right side: Year dropdown at far right, Season dropdown to its left
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                // Far right: Year glass dropdown trigger
                let selected_year_text = match app.anime_year {
                    Some(y) => y.to_string(),
                    None => crate::i18n::tr(&lang, "anime.all_years").to_owned(),
                };
                let year_resp = paint_glass_dropdown_trigger(
                    ui,
                    &ctx,
                    "anime_year_glass_trigger",
                    &selected_year_text,
                    118.0,
                    dd_state.open == Some(AnimeDropdownKind::Year),
                    dt,
                );
                year_trigger_rect = Some(year_resp.rect);
                if year_resp.clicked() {
                    if dd_state.open == Some(AnimeDropdownKind::Year) {
                        dd_state.open = None;
                        dd_state.anim = 0.0;
                    } else {
                        dd_state.open = Some(AnimeDropdownKind::Year);
                        dd_state.anim = 0.0;
                    }
                }

                // To the left of Year: Season glass dropdown trigger (ONLY when Seasons is selected)
                if app.anime_kind == AnimeKind::Seasons {
                    let season_resp = paint_glass_dropdown_trigger(
                        ui,
                        &ctx,
                        "anime_season_glass_trigger",
                        anime_season_label(&lang, app.anime_season),
                        136.0,
                        dd_state.open == Some(AnimeDropdownKind::Season),
                        dt,
                    );
                    season_trigger_rect = Some(season_resp.rect);
                    if season_resp.clicked() {
                        if dd_state.open == Some(AnimeDropdownKind::Season) {
                            dd_state.open = None;
                            dd_state.anim = 0.0;
                        } else {
                            dd_state.open = Some(AnimeDropdownKind::Season);
                            dd_state.anim = 0.0;
                        }
                    }
                }
            });
            },
        );
    });

    // 3. Floating frosted-glass dropdown popover menu (only one open at a time)
    if let Some(active_dd) = dd_state.open {
        let just_opened = prev_open != dd_state.open;
        let trigger_rect = match active_dd {
            AnimeDropdownKind::Year => year_trigger_rect,
            AnimeDropdownKind::Season => season_trigger_rect,
        };

        if let Some(trect) = trigger_rect {
            let reduced = is_reduced_motion(&ctx);
            let (alpha, y_offset) = if reduced {
                dd_state.anim = 1.0;
                (1.0_f32, 0.0_f32)
            } else {
                dd_state.anim = (dd_state.anim + dt / 0.16).min(1.0);
                if dd_state.anim < 1.0 {
                    ctx.request_repaint();
                }
                let e = ease_out_quint(dd_state.anim);
                (e, -4.0 * (1.0 - e))
            };

            let row_w = match active_dd {
                AnimeDropdownKind::Year => 136.0,
                AnimeDropdownKind::Season => 148.0,
            };
            let menu_w = row_w + 16.0;
            let screen_rect = ctx.screen_rect();
            let menu_x = (trect.right() - menu_w).max(screen_rect.left() + 8.0);
            let menu_y = trect.bottom() + 6.0 + y_offset;

            let mut close_menu = false;
            let area_resp = egui::Area::new(egui::Id::new("anime_glass_dropdown_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(menu_x, menu_y))
                .fade_in(false)
                .interactable(true)
                .show(&ctx, |ui| {
                    ui.multiply_opacity(alpha);
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(18, 18, 24, 224))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_premultiplied(32, 32, 36, 32),
                        ))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(8))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 10],
                            blur: 28,
                            spread: 0,
                            color: Color32::from_black_alpha(145),
                        })
                        .show(ui, |ui| {
                            ui.set_width(row_w);
                            ui.spacing_mut().item_spacing.y = 2.0;

                            match active_dd {
                                AnimeDropdownKind::Year => {
                                    crate::theme::with_floating_cinema_scrollbar(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("anime_year_glass_scroll")
                                            .max_height(260.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                if paint_glass_dropdown_row(
                                                    ui,
                                                    &ctx,
                                                    ("anime_year_opt", 0),
                                                    crate::i18n::tr(&lang, "anime.all_years"),
                                                    app.anime_year.is_none(),
                                                    live_accent,
                                                    row_w,
                                                    dt,
                                                ) {
                                                    if app.anime_year.is_some() {
                                                        app.anime_year = None;
                                                        if app.anime_kind == AnimeKind::Seasons
                                                            && app.anime_season != AnimeSeason::All
                                                        {
                                                            app.anime_season = AnimeSeason::All;
                                                        }
                                                        changed = true;
                                                    }
                                                    close_menu = true;
                                                }
                                                for (idx, y) in
                                                    (2000u16..=2026u16).rev().enumerate()
                                                {
                                                    let y_str = y.to_string();
                                                    if paint_glass_dropdown_row(
                                                        ui,
                                                        &ctx,
                                                        ("anime_year_opt", idx + 1),
                                                        &y_str,
                                                        app.anime_year == Some(y),
                                                        live_accent,
                                                        row_w,
                                                        dt,
                                                    ) {
                                                        if app.anime_year != Some(y) {
                                                            app.anime_year = Some(y);
                                                            changed = true;
                                                        }
                                                        close_menu = true;
                                                    }
                                                }
                                            });
                                    });
                                }
                                AnimeDropdownKind::Season => {
                                    for (idx, season) in [
                                        AnimeSeason::All,
                                        AnimeSeason::Winter,
                                        AnimeSeason::Spring,
                                        AnimeSeason::Summer,
                                        AnimeSeason::Fall,
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if paint_glass_dropdown_row(
                                            ui,
                                            &ctx,
                                            ("anime_season_opt", idx),
                                            anime_season_label(&lang, season),
                                            app.anime_season == season,
                                            live_accent,
                                            row_w,
                                            dt,
                                        ) {
                                            if app.anime_season != season {
                                                app.anime_season = season;
                                                if season != AnimeSeason::All
                                                    && app.anime_year.is_none()
                                                {
                                                    app.anime_year = Some(2026);
                                                }
                                                changed = true;
                                            }
                                            close_menu = true;
                                        }
                                    }
                                }
                            }
                        });
                });

            let menu_rect = area_resp.response.rect;
            let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let clicked_outside = !just_opened
                && ctx.input(|i| i.pointer.any_pressed())
                && ctx
                    .input(|i| i.pointer.interact_pos())
                    .is_none_or(|p| !menu_rect.contains(p) && !trect.contains(p));

            if close_menu || esc_pressed || clicked_outside {
                dd_state.open = None;
                dd_state.anim = 0.0;
            }
        } else {
            dd_state.open = None;
            dd_state.anim = 0.0;
        }
    }

    ctx.data_mut(|d| d.insert_temp(dd_state_id, dd_state));

    if changed {
        app.hero_idx = 0;
        app.hero_prev_idx = None;
        app.hero_switched_at = Instant::now();
        app.hero_last_auto_at = Instant::now();
        app.refresh_anime_tab(&ctx);
    }
}