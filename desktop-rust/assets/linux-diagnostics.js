// Enabled only by the local Linux test harness. Retain one batch at a time.
let previousFrame;
let frames = [];
let timerDelays = [];
let scrolls = 0;
let ready = false;
let expectedTick = performance.now() + 50;

function frame(timestamp) {
    if (previousFrame !== undefined && !document.hidden) {
        frames.push(timestamp - previousFrame);
        if (!ready) {
            ready = true;
            dioxus.send({ kind: "first_frames", epoch_s: Date.now() / 1000 });
        }
    }
    previousFrame = document.hidden ? undefined : timestamp;
    requestAnimationFrame(frame);
}

document.addEventListener("scroll", () => { scrolls++; }, { capture: true, passive: true });
requestAnimationFrame(frame);
setInterval(() => {
    const now = performance.now();
    timerDelays.push(Math.max(0, now - expectedTick));
    expectedTick = now + 50;
}, 50);
if (autoScroll) {
    setTimeout(() => {
        document.querySelector('.nav-item[title="Library"], .nav-item[title="Медиатека"]')?.click();
        const started = performance.now() + 1500;
        function scroll(timestamp) {
            if (timestamp >= started) {
                const end = document.documentElement.scrollHeight - window.innerHeight;
                const phase = ((timestamp - started) % 4000) / 2000;
                window.scrollTo(0, Math.min(end, 5000) * (1 - Math.abs(phase - 1)));
            }
            if (timestamp - started < 8000) requestAnimationFrame(scroll);
        }
        requestAnimationFrame(scroll);
    }, 2000);
}

await new Promise(() => {
    setInterval(() => {
        dioxus.send({
            kind: "batch",
            epoch_s: Date.now() / 1000,
            frames_ms: frames,
            timer_delays_ms: timerDelays,
            scrolls,
        });
        frames = [];
        timerDelays = [];
        scrolls = 0;
    }, 1000);
});
