/* global dioxus:readonly */
// Fixed hosted-only test script. Exercise actual WebView elements, not a mock view.
const wait = async (label, check, ms = 15000) => {
    const end = performance.now() + ms;
    while (performance.now() < end) {
        const value = check();
        if (value) return value;
        await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error(label);
};
const mark = name => dioxus.send(name);
const shelf = heading => [...document.querySelectorAll('.home-screen .genre-shelf')]
    .find(node => node.querySelector('h2')?.textContent.trim() === heading);
const movies = () => shelf("Movies by genre");
const series = () => shelf("Series by genre");
const popularShelf = heading => [...document.querySelectorAll('.home-screen .popular-home-shelf')]
    .find(node => node.querySelector('h2')?.textContent.trim() === heading);
const popularMovies = () => popularShelf("Popular movies");
const popularSeries = () => popularShelf("Popular series");
const popularLocalized = (which, genre) =>
    which()?.querySelectorAll('.shelf-rail .media-card').length === 18
    && which()?.querySelector('button[title="QA ' + genre + ' 01"] .media-title')?.textContent.trim() === 'Проверка ' + genre + ' 01'
    && which()?.querySelector('button[title="QA ' + genre + ' 18"] .media-title')?.textContent.trim() === 'Проверка ' + genre + ' 18';
const chip = (which, name) => [...(which()?.querySelectorAll('button.genre-option') || [])]
    .find(node => node.textContent.trim() === name);
const has = (which, name) => !!which()?.querySelector('.media-card button[title="' + name + '"]');
const selected = (which, name) => chip(which, name)?.getAttribute('aria-pressed') === 'true';
const results = (which, genre) => selected(which, genre)
    && which()?.querySelectorAll('.shelf-rail .media-card').length === 20
    && has(which, 'QA ' + genre + ' 01') && has(which, 'QA ' + genre + ' 20');
const localized = (which, genre) => results(which, genre)
    && which()?.querySelector('button[title="QA ' + genre + ' 01"] .media-title')?.textContent.trim() === 'Проверка ' + genre + ' 01'
    && which()?.querySelector('button[title="QA ' + genre + ' 20"] .media-title')?.textContent.trim() === 'QA ' + genre + ' 20';
let stage = "home";
try {
    await wait("Home and two default shelves", () =>
        !document.hidden && document.querySelector('.nav-item.active[title="Home"]')
        && movies() && series() && popularMovies() && popularSeries() && selected(movies, "Action") && selected(series, "Drama"));
    mark("genres_home_visible");
    stage = "defaults";
    await wait("expired cache displayed before update", () => has(movies, "QA stale Action")
        && movies().querySelector('.genre-shelf-status .meta-pill')?.textContent.includes("updating"), 10000);
    mark("genres_stale_preview");
    await wait("default movie and series", () => results(movies, "Action") && results(series, "Drama"));
    mark("genres_defaults_loaded");
    stage = "titles";
    await wait("Russian defaults and untranslated fallback in English UI", () => localized(movies, "Action") && localized(series, "Drama"));
    await wait("both Popular shelves localized and exactly 18 visible", () => popularLocalized(popularMovies, "Action") && popularLocalized(popularSeries, "Drama"));
    mark("genres_popular_titles_localized");

    stage = "movie";
    chip(movies, "Sci-Fi").click();
    await wait("movie collection", () => results(movies, "Sci-Fi") && results(series, "Drama"));
    mark("genres_movie_loaded");
    stage = "series";
    chip(series, "Reality-TV").click();
    await wait("series collection", () => results(series, "Reality-TV") && results(movies, "Sci-Fi"));
    mark("genres_series_loaded");
    stage = "titles";
    await wait("Russian selected genre titles and original fallback", () => localized(movies, "Sci-Fi") && localized(series, "Reality-TV"));
    mark("genres_titles_localized");

    stage = "scroll";
    for (const which of [movies, series]) {
        const rail = which().querySelector('.shelf-rail');
        rail.scrollIntoView({block: "nearest"});
        if (rail.clientWidth < 100 || rail.scrollWidth <= rail.clientWidth + 100
            || getComputedStyle(rail).overflowX !== "auto") throw new Error("no usable horizontal rail");
        rail.scrollLeft = rail.scrollWidth - rail.clientWidth;
        await wait("horizontal scroll", () => rail.scrollLeft > 50);
        const first = rail.querySelector('.media-card');
        const last = rail.querySelector('.media-card:last-child');
        if (last.getBoundingClientRect().right > rail.getBoundingClientRect().right + 10
            || first.getBoundingClientRect().right > rail.getBoundingClientRect().left) {
            throw new Error("last card not reachable");
        }
    }
    mark("genres_scroll_verified");

    stage = "switch";
    chip(movies, "Comedy").click();
    await wait("new selection clears old results", () => selected(movies, "Comedy") && !has(movies, "QA Sci-Fi 01"));
    // The test server deliberately delays this response, then the selection
    // returns to already cached Sci-Fi while the old worker is in flight.
    await new Promise(resolve => setTimeout(resolve, 500));
    chip(movies, "Sci-Fi").click();
    await wait("return cached selection", () => results(movies, "Sci-Fi"));
    await new Promise(resolve => setTimeout(resolve, 1700));
    if (!localized(movies, "Sci-Fi") || has(movies, "QA Comedy 01")
        || !localized(series, "Reality-TV")) throw new Error("stale worker replaced selection");
    mark("genres_switch_verified");

    stage = "return";
    document.querySelector('.nav-item[title="Library"]').click();
    await wait("Library", () => document.querySelector('.library-screen') && !document.querySelector('.home-screen'));
    document.querySelector('.nav-item[title="Home"]').click();
    await wait("Home selection and cached Russian labels restored", () => localized(movies, "Sci-Fi") && localized(series, "Reality-TV")
        && popularLocalized(popularMovies, "Action") && popularLocalized(popularSeries, "Drama"));
    mark("genres_return_verified");
    mark("genres_passed");
} catch (error) {
    console.error("Hosted genre smoke", stage, String(error));
    mark("genres_failed_" + stage);
}
