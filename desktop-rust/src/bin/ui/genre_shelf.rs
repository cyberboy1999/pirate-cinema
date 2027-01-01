use super::{poster_art, Icon};
use dioxus::prelude::*;
use pirate_cinema_core::metadata::{self, CatalogKind, GenreSource};
use pirate_cinema_core::settings::Language;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
struct GenreRequest {
    genre: &'static str,
    generation: u64,
    force: bool,
}

// Canceling an async resource can't stop an HTTP worker that already started.
// Keep each permit in the blocking worker until it actually finishes, so rapid
// chip changes or leaving Home cannot create a flood of catalog requests.
static GENRE_WORKERS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
// Localization has its own single worker: a slow Wikidata response must never
// occupy either of the Cinemeta workers or delay the first paint.
static GENRE_TITLE_WORKER: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();

#[component]
pub fn GenreShelf(
    kind: CatalogKind,
    language: Language,
    mut selection: Signal<Option<&'static str>>,
    cache_dir: Option<PathBuf>,
    on_popular: EventHandler<String>,
) -> Element {
    let mut revision = use_signal(|| (0_u64, false));
    let selected = selection().map(|genre| GenreRequest {
        genre,
        generation: revision().0,
        force: revision().1,
    });
    let cache_for_preview = cache_dir.clone();
    let cached = use_resource(move || {
        let cache_dir = cache_for_preview.clone();
        async move {
            let genre = selection()?;
            tokio::task::spawn_blocking(move || {
                metadata::cached_genre_catalog(kind, genre, cache_dir.as_deref())
                    .map(|catalog| (genre, Ok::<_, String>(catalog)))
            })
            .await
            .ok()
            .flatten()
        }
    });
    let titles_dir = cache_dir.clone();
    let catalog = use_resource(move || {
        let cache_dir = cache_dir.clone();
        async move {
            let choice = GenreRequest {
                genre: selection()?,
                generation: revision().0,
                force: revision().1,
            };
            // A short debounce coalesces fast changes; both defaults load asynchronously.
            tokio::time::sleep(Duration::from_millis(180)).await;
            let slots = GENRE_WORKERS
                .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
                .clone();
            let permit = slots.acquire_owned().await.ok()?;
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                metadata::genre_catalog(kind, choice.genre, cache_dir.as_deref(), choice.force)
            })
            .await
            .unwrap_or_else(|error| {
                Err(if error.is_panic() {
                    "Cinemeta worker panic".into()
                } else {
                    "Cinemeta worker canceled".into()
                })
            });
            Some((choice, result))
        }
    });
    let (cached_titles, known_titles) = use_shelf_titles(titles_dir, move || {
        let choice = GenreRequest {
            genre: selection()?,
            generation: revision().0,
            force: revision().1,
        };
        let loaded = catalog.read();
        let (_, result) = loaded
            .as_ref()
            .and_then(Option::as_ref)
            .filter(|(request, _)| *request == choice)?;
        Some(
            result
                .as_ref()
                .ok()?
                .items
                .iter()
                .map(|item| item.id.clone())
                .collect(),
        )
    });
    let title_preview = cached_titles.read();
    let title_result = known_titles.read();
    let loaded = catalog.read();
    // use_resource can retain its previous value while a new future runs.
    // Never render another genre, even if an old blocked worker finishes late.
    let actual = loaded
        .as_ref()
        .and_then(Option::as_ref)
        .filter(|(choice, _)| Some(*choice) == selected)
        .map(|(_, result)| result);
    let preview = cached.read();
    let result = actual.or_else(|| {
        preview
            .as_ref()
            .and_then(Option::as_ref)
            .filter(|(genre, _)| selected.is_some_and(|choice| choice.genre == *genre))
            .map(|(_, result)| result)
    });
    let heading = match kind {
        CatalogKind::Movie => language.pick("Фильмы по жанрам", "Movies by genre"),
        CatalogKind::Series => language.pick("Сериалы по жанрам", "Series by genre"),
    };
    let badge = match result {
        Some(Ok(list)) => match list.source {
            GenreSource::Live => "Cinemeta",
            GenreSource::Cached => language.pick("Cinemeta · кеш", "Cinemeta · cache"),
            GenreSource::Stale if actual.is_none() => {
                language.pick("Cinemeta · обновление", "Cinemeta · updating")
            }
            GenreSource::Stale => language.pick("Офлайн-копия Cinemeta", "Offline Cinemeta copy"),
        },
        _ => "Cinemeta",
    };
    rsx! {
        section { class: "shelf genre-shelf",
            div { class: "shelf-head",
                h2 { "{heading}" }
                div { class: "genre-shelf-status",
                    span { class: "meta-pill", "{badge}" }
                    if selected.is_some() {
                        button {
                            class: "button secondary small",
                            disabled: actual.is_none(),
                            onclick: move |_| revision.set((revision().0.wrapping_add(1), true)),
                            Icon { name: "refresh", size: 15 }
                            {language.pick("Обновить", "Refresh")}
                        }
                    }
                }
            }
            div { class: "genre-options", role: "group", "aria-label": "{heading}",
                for option in metadata::genre_options(kind) {
                    button {
                        key: "{option.name}",
                        class: if selected.is_some_and(|choice| choice.genre == option.name) { "button primary small genre-option" } else { "button secondary small genre-option" },
                        "aria-pressed": if selected.is_some_and(|choice| choice.genre == option.name) { "true" } else { "false" },
                        onclick: move |_| {
                            if selection() != Some(option.name) {
                                revision.set((revision().0.wrapping_add(1), false));
                                selection.set(Some(option.name));
                            }
                        },
                        {language.pick(option.russian, option.name)}
                    }
                }
            }
            if selected.is_none() {
                p { class: "hint", {language.pick("Выберите жанр, чтобы открыть подборку.", "Choose a genre to open its collection.")} }
            } else {
                match result {
                    None => rsx! { p { class: "hint", "aria-live": "polite", {language.pick("Загрузка подборки…", "Loading collection…")} } },
                    Some(Err(reason)) => rsx! { p { class: "hint", "aria-live": "polite", {language.pick("Подборка недоступна. Нажмите «Обновить».", "Collection unavailable. Select Refresh.")} " ({reason})" } },
                    Some(Ok(list)) => shelf_rail(&list.items, 50, &title_result, title_preview.as_ref(), on_popular),

                }
            }
        }
    }
}

// All four Home shelves use one label worker and the same disk cache. A
// canceled resource keeps its permit inside the blocking HTTP worker.
fn use_shelf_titles(
    path: Option<PathBuf>,
    ids: impl Fn() -> Option<Vec<String>> + Copy + 'static,
) -> (
    Resource<metadata::GenreTitles>,
    Signal<metadata::GenreTitles>,
) {
    let title_cache_dir = path.clone();
    let cached_titles = use_resource(move || {
        let path = title_cache_dir.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                metadata::cached_genre_russian_titles(path.as_deref())
            })
            .await
            .unwrap_or_default()
        }
    });
    let mut known_titles = use_signal(metadata::GenreTitles::new);
    let _localized = use_resource(move || {
        let path = path.clone();
        async move {
            let ids = ids()?;
            let permit = GENRE_TITLE_WORKER
                .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(1)))
                .clone()
                .acquire_owned()
                .await
                .ok()?;
            let labels = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                metadata::genre_russian_titles(&ids, path.as_deref())
            })
            .await
            .unwrap_or_default();
            known_titles.set(labels);
            Some(())
        }
    });
    (cached_titles, known_titles)
}

fn shelf_rail(
    items: &[metadata::Movie],
    limit: usize,
    labels: &metadata::GenreTitles,
    preview: Option<&metadata::GenreTitles>,
    on_popular: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "shelf-rail posters popular-shelf",
            for movie in items.iter().take(limit) {
                {
                    // Russian display matches Popular regardless of UI language;
                    // retain original identity/title in the underlying metadata and tooltip.
                    let display = labels.get(&movie.id)
                        .or_else(|| preview.and_then(|labels| labels.get(&movie.id)))
                        .cloned().unwrap_or_else(|| movie.title.clone());
                    rsx! {
                        article { class: "media-card", key: "{movie.id}",
                            button { class: "popular-poster", title: "{movie.original_title}", "aria-label": "{display}",
                                onclick: { let title = display.clone(); move |_| on_popular.call(title.clone()) },
                                span { class: "media-poster popular-artwork",
                                    {poster_art(movie.poster_url.as_deref(), &display, 30)}
                                }
                                div { class: "media-copy",
                                    span { class: "media-title", "{display}" }
                                    if let Some(year) = movie.year { small { class: "media-subtitle", "{year}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn PopularShelf(
    kind: CatalogKind,
    language: Language,
    cache_dir: Option<PathBuf>,
    on_popular: EventHandler<String>,
) -> Element {
    const VISIBLE: usize = 18;
    let mut revision = use_signal(|| 0_u64);
    let preview_dir = cache_dir.clone();
    let cached = use_resource(move || {
        let path = preview_dir.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                metadata::cached_popular_shelf_catalog(kind, path.as_deref())
            })
            .await
            .ok()
            .flatten()
        }
    });
    let titles_dir = cache_dir.clone();
    let catalog = use_resource(move || {
        let path = cache_dir.clone();
        async move {
            let generation = revision();
            let permit = GENRE_WORKERS
                .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
                .clone()
                .acquire_owned()
                .await
                .ok()?;
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                metadata::popular_shelf_catalog(kind, path.as_deref(), generation != 0)
            })
            .await
            .unwrap_or_else(|_| Err("Cinemeta worker interrupted".into()));
            Some((generation, result))
        }
    });
    let (cached_titles, known_titles) = use_shelf_titles(titles_dir, move || {
        let loaded = catalog.read();
        let (_, result) = loaded
            .as_ref()
            .and_then(Option::as_ref)
            .filter(|(generation, _)| *generation == revision())?;
        // Never translate the invisible tail of Popular or request one label per card.
        Some(
            result
                .as_ref()
                .ok()?
                .items
                .iter()
                .take(VISIBLE)
                .map(|item| item.id.clone())
                .collect(),
        )
    });
    let loaded = catalog.read();
    let actual = loaded
        .as_ref()
        .and_then(Option::as_ref)
        .filter(|(generation, _)| *generation == revision())
        .map(|(_, result)| result);
    let cached_list = cached.read();
    let labels = known_titles.read();
    let preview_labels = cached_titles.read();
    let result = actual
        .and_then(|result| result.as_ref().ok())
        .or_else(|| cached_list.as_ref().and_then(Option::as_ref));
    let heading = match kind {
        CatalogKind::Movie => language.pick("Популярные фильмы", "Popular movies"),
        CatalogKind::Series => language.pick("Популярные сериалы", "Popular series"),
    };
    let badge = match result.map(|list| list.source) {
        Some(GenreSource::Cached) => language.pick("Cinemeta · кеш", "Cinemeta · cache"),
        Some(GenreSource::Stale) if actual.is_none() => {
            language.pick("Cinemeta · обновление", "Cinemeta · updating")
        }
        Some(GenreSource::Stale) => language.pick("Офлайн-копия Cinemeta", "Offline Cinemeta copy"),
        _ => "Cinemeta",
    };
    rsx! {
        section { class: "shelf popular-home-shelf",
            div { class: "shelf-head",
                h2 { "{heading}" }
                span { class: "meta-pill", "{badge}" }
            }
            if let Some(list) = result {
                {shelf_rail(&list.items, VISIBLE, &labels, preview_labels.as_ref(), on_popular)}
            } else if let Some(Err(_)) = actual {
                button { class: "button secondary", onclick: move |_| revision.set(revision().wrapping_add(1)),
                    {language.pick("Повторить загрузку", "Retry loading")}
                }
            } else {
                p { class: "hint", {language.pick("Загрузка…", "Loading…")} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus::core::{ElementId, Mutation};
    use dioxus::html::{
        set_event_converter, PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData,
    };
    use std::{any::Any, rc::Rc};

    #[component]
    fn GenreTestHome(cache_dir: PathBuf) -> Element {
        let movie = use_signal(|| Some("Action"));
        let series = use_signal(|| Some("Drama"));
        rsx! {
            GenreShelf { kind: CatalogKind::Movie, language: Language::English, selection: movie, cache_dir: Some(cache_dir.clone()), on_popular: move |_: String| {} }
            GenreShelf { kind: CatalogKind::Series, language: Language::English, selection: series, cache_dir: Some(cache_dir), on_popular: move |_: String| {} }
        }
    }

    fn write_cached(cache: &std::path::Path, key: &str, title: &str, id: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let value = serde_json::json!({"fetched_at":now,"items":[{
            "id":id,"title":title,"original_title":title,"year":2025,
            "rating":null,"poster_url":null,"overview":null,"genres":[]
        }]});
        std::fs::write(cache.join(format!("{key}.json")), value.to_string()).unwrap();
    }

    fn click(dom: &VirtualDom, id: ElementId) {
        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::<SerializedMouseData>::default())) as Rc<dyn Any>,
            true,
        );
        dom.runtime().handle_event("click", event, id);
    }

    fn contains_text(edits: &[Mutation], expected: &str) -> bool {
        edits.iter().any(|edit| {
            matches!(edit, Mutation::CreateTextNode { value, .. } | Mutation::SetText { value, .. } if value == expected)
        })
    }

    async fn wait_titles(dom: &mut VirtualDom, wanted: &[&str]) -> Vec<Mutation> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut observed = Vec::new();
            loop {
                observed.extend(dom.render_immediate_to_vec().edits);
                if wanted.iter().all(|title| contains_text(&observed, title)) {
                    return observed;
                }
                dom.wait_for_work().await;
            }
        })
        .await
        .expect("selected cached genre title should render without network")
    }

    #[component]
    fn PopularTestHome(cache_dir: PathBuf) -> Element {
        rsx! {
            PopularShelf { kind: CatalogKind::Movie, language: Language::English, cache_dir: Some(cache_dir.clone()), on_popular: move |_: String| {} }
            PopularShelf { kind: CatalogKind::Series, language: Language::English, cache_dir: Some(cache_dir), on_popular: move |_: String| {} }
        }
    }

    #[test]
    fn popular_movies_and_series_paint_cached_russian_labels_and_original_fallback() {
        let cache = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let mut labels = serde_json::Map::new();
        for (kind, group) in [("movie", 1), ("series", 2)] {
            let cards = (1..=20)
                .map(|index| {
                    let id = format!("tt{group}{index:02}");
                    let title = format!("Popular {kind} {index}");
                    let localized = (index == 1).then_some({
                        if group == 1 {
                            "Русский фильм"
                        } else {
                            "Русский сериал"
                        }
                    });
                    if index <= 18 {
                        labels.insert(
                            id.clone(),
                            serde_json::json!({"checked_at":now,"title":localized}),
                        );
                    }
                    serde_json::json!({"id":id,"title":title,"original_title":title,
                    "year":2025,"rating":null,"poster_url":null,"overview":null,"genres":[]})
                })
                .collect::<Vec<_>>();
            std::fs::write(
                cache.path().join(format!("popular-{kind}.json")),
                serde_json::json!({"fetched_at":now,"items":cards}).to_string(),
            )
            .unwrap();
        }
        std::fs::write(
            cache.path().join("russian-titles-v1.json"),
            serde_json::Value::Object(labels).to_string(),
        )
        .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut dom = VirtualDom::new_with_props(
                PopularTestHome,
                PopularTestHomeProps {
                    cache_dir: cache.path().to_owned(),
                },
            );
            let initial = dom.rebuild_to_vec().edits;
            assert!(contains_text(&initial, "Popular movies"));
            assert!(contains_text(&initial, "Popular series"));
            let observed = wait_titles(
                &mut dom,
                &[
                    "Русский фильм",
                    "Русский сериал",
                    "Popular movie 18",
                    "Popular series 18",
                ],
            )
            .await;
            assert!(!contains_text(&observed, "Popular movie 19"));
            assert!(!contains_text(&observed, "Popular series 19"));
        });
    }

    #[test]
    fn home_genre_chips_load_selected_kind_and_suppress_unselected_results() {
        let cache = tempfile::tempdir().unwrap();
        write_cached(cache.path(), "movie-Action", "Action fixture", "tt101");
        write_cached(cache.path(), "movie-Comedy", "Comedy fixture", "tt102");
        write_cached(cache.path(), "series-Drama", "Drama fixture", "tt104");
        write_cached(
            cache.path(),
            "series-Reality-TV",
            "Reality fixture",
            "tt103",
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        std::fs::write(
            cache.path().join("russian-titles-v1.json"),
            serde_json::json!({
                "tt101":{"checked_at":now,"title":null},
                "tt102":{"checked_at":now,"title":"Русская комедия"},
                "tt103":{"checked_at":now,"title":"Русское реалити"},
                "tt104":{"checked_at":now,"title":null}
            })
            .to_string(),
        )
        .unwrap();
        set_event_converter(Box::new(SerializedHtmlEventConverter));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut dom = VirtualDom::new_with_props(
                GenreTestHome,
                GenreTestHomeProps {
                    cache_dir: cache.path().to_owned(),
                },
            );
            let initial = dom.rebuild_to_vec().edits;
            assert!(contains_text(&initial, "Movies by genre"));
            assert!(contains_text(&initial, "Series by genre"));
            assert!(!contains_text(&initial, "Action fixture"));
            assert!(!contains_text(&initial, "Comedy fixture"));
            assert!(!contains_text(&initial, "Reality fixture"));
            let chips: Vec<_> = initial
                .iter()
                .filter_map(|edit| match edit {
                    Mutation::NewEventListener { name, id } if name == "click" => Some(*id),
                    _ => None,
                })
                .collect();
            let movie = metadata::genre_options(CatalogKind::Movie);
            let series = metadata::genre_options(CatalogKind::Series);
            assert_eq!(chips.len(), movie.len() + series.len() + 2);
            let action = chips[movie
                .iter()
                .position(|genre| genre.name == "Action")
                .unwrap()];
            let comedy = chips[movie
                .iter()
                .position(|genre| genre.name == "Comedy")
                .unwrap()];
            // Static chip listeners precede each shelf's dynamic Refresh listener.
            let reality = chips[1
                + movie.len()
                + series
                    .iter()
                    .position(|genre| genre.name == "Reality-TV")
                    .unwrap()];
            // Both selected defaults load in the background without any network.
            wait_titles(&mut dom, &["Action fixture", "Drama fixture"]).await;
            // Switch independently, retaining the already rendered other shelf.
            click(&dom, comedy);
            click(&dom, reality);
            let loaded = wait_titles(&mut dom, &["Русская комедия", "Русское реалити"]).await;
            assert!(!contains_text(&loaded, "Action fixture"));
            // Switching back reuses the already persisted fixture cache.
            click(&dom, action);
            let loaded = wait_titles(&mut dom, &["Action fixture"]).await;
            assert!(!contains_text(&loaded, "Русская комедия"));
        });
    }
}
