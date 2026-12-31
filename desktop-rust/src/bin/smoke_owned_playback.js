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
try {
    const library = await wait("library", () => document.querySelector('.nav-item[title="Library"]'));
    library.click();
    mark("library_clicked");
    const card = await wait("owned fixture", () => document.querySelector('.media-card .media-open[title="Open Owned fixture"]'));
    card.click();
    mark("fixture_opened");
    const button = await wait("play button", () => [...document.querySelectorAll('.file-row-actions button')]
        .find(node => !node.disabled && node.textContent.trim() === (resumeAt > 0 ? 'Resume' : 'Play')));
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
    mark("playback_failed");
}

