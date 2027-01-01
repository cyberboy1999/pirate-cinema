import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const smoke = readFileSync(new URL("../desktop-rust/src/bin/smoke_owned_playback.js", import.meta.url), "utf8");

async function navigationScenario({ mountLibrary = true } = {}) {
    let now = 0;
    let libraryClickedAt = null;
    let cardClickedAt = null;
    const clicks = [];
    const marks = [];
    const errors = [];
    const libraryReady = () => mountLibrary && libraryClickedAt !== null && now - libraryClickedAt >= 300;
    const detailReady = () => cardClickedAt !== null && now - cardClickedAt >= 300;
    const nav = { click() { clicks.push("library"); libraryClickedAt = now; } };
    const homeCard = { click() { clicks.push("stale-home-card"); } };
    const libraryCard = { click() { clicks.push("library-card"); cardClickedAt = now; } };
    const document = {
        querySelector(selector) {
            switch (selector) {
                case '.nav-item[title="Library"]': return nav;
                case '.nav-item.active[title="Library"][aria-current="page"]': return libraryReady() ? nav : null;
                case '.library-screen': return libraryReady() && !detailReady() ? {} : null;
                case '.media-card .media-open[title="Open Owned fixture"]': return libraryReady() ? libraryCard : homeCard;
                case '.library-screen .media-card .media-open[title="Open Owned fixture"]': return libraryReady() && !detailReady() ? libraryCard : null;
                case '.detail-screen': return detailReady() ? {} : null;
                default: return null;
            }
        },
        querySelectorAll() { return []; }
    };
    await runInNewContext(`(async () => { ${smoke} })()`, {
        document,
        dioxus: { send: marker => marks.push(marker) },
        resumeAt: 0,
        performance: { now: () => now },
        setTimeout: (callback, delay) => { now += delay; callback(); },
        console: { error: (...args) => errors.push(args) },
    });
    return { clicks, marks, errors };
}

test("owned smoke waits for library navigation rather than clicking a stale home card", async () => {
    const { clicks, marks } = await navigationScenario();
    assert.deepEqual(clicks, ["library", "library-card"]);
    assert.deepEqual(marks.slice(0, 4), ["library_clicked", "library_ready", "fixture_opened", "detail_ready"]);
    // No video row is supplied by the mock. The real smoke still fails closed.
    assert.ok(marks.includes("diag_files_missing"));
    assert.equal(marks.at(-1), "playback_failed");
    assert.ok(!marks.includes("playback_started"));
});

test("owned smoke fails closed when the library page never becomes active", async () => {
    const { clicks, marks } = await navigationScenario({ mountLibrary: false });
    assert.deepEqual(clicks, ["library"]);
    assert.deepEqual(marks, ["library_clicked", "diag_library_missing", "playback_failed"]);
});