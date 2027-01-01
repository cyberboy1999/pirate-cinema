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
    let title_cache_dir = cache_dir.clone();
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
    // Keep an already painted label map during chip changes: a canceled or
    // pending resource must not briefly replace Russian cards with English.
    let mut known_titles = use_signal(metadata::GenreTitles::new);
    let _localized = use_resource(move || {
        let path = titles_dir.clone();
        async move {
            let choice = GenreRequest {
                genre: selection()?,
                generation: revision().0,
                force: revision().1,
            };
            // Only the settled list for this selection can launch localization.
            let ids = {
                let loaded = catalog.read();
                let (_, result) = loaded
                    .as_ref()
                    .and_then(Option::as_ref)
                    .filter(|(request, _)| *request == choice)?;
                result
                    .as_ref()
                    .ok()?
                    .items
                    .iter()
                    .map(|item| item.id.clone())
                    .collect::<Vec<_>>()
            };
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
                    Some(Ok(list)) => rsx! {
                        div { class: "shelf-rail posters popular-shelf",
                            for movie in &list.items {
                                {
                                    // Labels are keyed by IMDb identity, never card index or
                                    // selection; even a late previous result cannot rename
                                    // a different movie. English UI still uses Russian names
                                    // just like Popular. Keep the original in the tooltip.
                                    let display = title_result.get(&movie.id)
                                        .or_else(|| title_preview.as_ref().and_then(|labels| labels.get(&movie.id)))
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
                    },
                }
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
