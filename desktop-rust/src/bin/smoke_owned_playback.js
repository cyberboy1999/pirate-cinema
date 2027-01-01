/* global dioxus:readonly, resumeAt:readonly */
// Runs only in the disposable package smoke profile; exercise the same DOM actions as a user.
const wait = async (label, check, ms = 40000) => {
    const end = performance.now() + ms;
    while (performance.now() < end) {
        const value = check();
        if (value) return value;
        await new Promise(resolve => setTimeout(resolve, 100));
    }
    throw new Error(label);
};
const mark = name => dioxus.send(name);
let stage = "library";
const libraryReady = () => document.querySelector('.library-screen')
    && document.querySelector('.nav-item.active[title="Library"][aria-current="page"]');
const fixtureCard = () => libraryReady()
    && document.querySelector('.library-screen .media-card .media-open[title="Open Owned fixture"]');
const fixtureRow = () => [...document.querySelectorAll('.file-row')]
    .find(row => row.querySelector('.file-copy strong')?.textContent.trim() === 'owned-fixture.mp4');
const expectedAction = resumeAt > 0 ? 'Resume' : 'Play';
const fixtureButton = () => [...(fixtureRow()?.querySelectorAll('.file-row-actions button') || [])]
    .find(node => node.textContent.trim() === expectedAction);
const diagnose = () => {
    // Enumerated states only, no raw page text, personal paths, URLs or content.
    if (stage === 'library') mark('diag_library_missing');
    else if (stage === 'card') mark('diag_library_card_missing');
    else if (!document.querySelector('.detail-screen')) mark('diag_detail_missing');
    else if (!document.querySelector('.file-row')) {
        const heading = document.querySelector('.detail-section .empty-state h2')?.textContent.trim();
        if (heading === 'Video files are not available yet') mark('diag_files_unavailable');
        else if (heading === 'No files match') mark('diag_files_filtered');
        else mark('diag_files_missing');
    } else if (!fixtureRow()) mark('diag_fixture_row_mismatch');
    else if (!fixtureButton()) mark('diag_button_label_mismatch');
    else if (fixtureButton().disabled) mark('diag_button_disabled');
    else mark('diag_button_available');
    if (document.querySelector('.app-notice.error')) mark('diag_app_error_visible');
};
try {
    const library = await wait("library", () => document.querySelector('.nav-item[title="Library"]'));
    library.click();
    mark("library_clicked");
    await wait("library rendered", libraryReady);
    mark("library_ready");
    stage = "card";
    const card = await wait("owned fixture in library", fixtureCard);
    card.click();
    stage = "detail";
    mark("fixture_opened");
    await wait("detail rendered", () => document.querySelector('.detail-screen'));
    mark("detail_ready");
    await wait("fixture file row", fixtureRow);
    mark("fixture_row_found");
    const button = await wait("play button", () => {
        const node = fixtureButton();
        return node && !node.disabled && node;
    });
    button.click();
    mark("play_clicked");
    const art = await wait("ArtPlayer", () => window.__pirateCinemaArt?.template?.$video && window.__pirateCinemaArt);
    const video = art.template.$video;
    const playing = () => !video.paused && !video.seeking && video.readyState >= 2 && video.videoWidth > 0 && video.videoHeight > 0;
    await wait("decoded playback", () => playing() && video.currentTime >= (resumeAt > 0 ? resumeAt - 1 : 1), 70000);
    if (video.duration < 30) throw new Error("short fixture");
    const start = video.currentTime;
    if (resumeAt > 0 && Math.abs(start - resumeAt) > 3) throw new Error("resume position");
    let presented = 0;
    const count = () => Math.max(video.getVideoPlaybackQuality?.().totalVideoFrames || 0, video.webkitDecodedFrameCount || 0, presented);
    const before = count();
    let callback;
    const onFrame = () => { presented++; callback = video.requestVideoFrameCallback(onFrame); };
    if (video.requestVideoFrameCallback) callback = video.requestVideoFrameCallback(onFrame);
    await wait("advancing video frames", () => playing() && video.currentTime >= start + 1 && count() > before, 15000);
    if (callback != null) video.cancelVideoFrameCallback(callback);
    mark(resumeAt > 0 ? "resume_verified" : "playback_started");
    if (resumeAt === 0) {
        await wait("before seek", () => playing() && video.currentTime >= 9, 20000);
        const beforeSeek = video.currentTime;
        let seeked = false;
        video.addEventListener('seeked', () => { seeked = true; }, {once:true});
        art.currentTime = 3;
        await wait("backwards seek", () => seeked && !video.seeking && video.currentTime < beforeSeek - 3 && video.currentTime >= 2, 20000);
        mark("backward_seeked");
        await wait("playing after seek", () => playing() && video.currentTime >= 5 && video.currentTime < beforeSeek, 15000);
        mark("playback_resumed");
    }
    art.pause();
    await wait("paused", () => video.paused, 3000);
    mark("playback_paused");
} catch (error) {
    // A fixed failure marker prevents success even when the WebView script fails.
    console.error("Owned media smoke", String(error));
    diagnose();
    mark("playback_failed");
}

