import assert from "node:assert/strict";
import test from "node:test";

import { applyRevision, createSessionClient, installSnapshot, TOKEN_KEY } from "./session.mjs";
import { barCount, resamplePeaks } from "./waveform.mjs";

const first = { entry_id: 1, song_id: "一.MP4", title: "一 🎤", singer_id: 9 };
const second = { entry_id: 2, song_id: "Café.mp4", title: "Café", singer_id: 9 };
const third = { entry_id: 3, song_id: "三.mp4", title: "三", singer_id: 4 };
const snapshot = (revision, pending = []) => ({
    type: "snapshot", protocol_version: 1, revision,
    state: { playback: { type: "idle" }, volume: 100, pending, singers: [] },
});
const batch = (revision, ...events) => ({ type: "event", protocol_version: 1, revision, events });

test("promotion applies in one batch and keeps the input snapshot intact", () => {
    const initial = installSnapshot(snapshot(2));
    const update = applyRevision(initial, batch(3,
        { type: "entry_added", entry: first },
        { type: "playback_loading", entry: first },
    ));
    assert.equal(update.status, "applied");
    assert.deepEqual(update.model.state.playback, { type: "loading", entry: first });
    assert.deepEqual(update.model.state.pending, []);
    assert.deepEqual(initial.state.playback, { type: "idle" });
    assert.equal(initial.revision, 2);
});

test("stable IDs reorder and remove, and singer changes survive across loads", () => {
    const initial = installSnapshot(snapshot(2, [first, second, third]));
    const update = applyRevision(initial, batch(3,
        { type: "entry_reordered", entry_id: 3, after: null },
        { type: "entry_removed", entry_id: 2 },
        { type: "singer_changed", singer: { client_id: 9, name: "Renée" } },
        { type: "catalog_replaced" },
    ));
    assert.equal(update.status, "applied");
    assert.deepEqual(update.model.state.pending, [third, first]);
    assert.deepEqual(update.model.state.singers, [{ client_id: 9, name: "Renée" }]);
    assert.equal(update.catalogChanged, true);
    assert.deepEqual(initial.state.pending, [first, second, third]);
});

test("a download becomes playable in place and can load in the same revision", () => {
    const downloading = { entry_id: 1, title: "YouTube video abcdefghij0", singer_id: 9, downloading: true };
    const initial = installSnapshot(snapshot(2, [second, downloading, third]));
    const events = [{ type: "catalog_replaced" }, { type: "entry_ready", entry: first }];
    const ready = applyRevision(initial, batch(3, ...events));
    assert.equal(ready.status, "applied");
    assert.deepEqual(ready.model.state.pending, [second, first, third]);
    assert.equal(ready.catalogChanged, true);
    assert.deepEqual(initial.state.pending, [second, downloading, third]);
    const loading = applyRevision(initial, batch(3, ...events, { type: "playback_loading", entry: first }));
    assert.deepEqual(loading.model.state.playback, { type: "loading", entry: first });
    assert.deepEqual(loading.model.state.pending, [second, third]);
    assert.equal(applyRevision(initial, batch(3, { type: "entry_ready", entry: second })).status, "resync");
});

test("stale revisions are ignored, while gaps and invalid batches request a snapshot", () => {
    const initial = installSnapshot(snapshot(4, [first]));
    assert.equal(applyRevision(initial, batch(4)).status, "ignored");
    assert.equal(applyRevision(initial, batch(6)).status, "resync");
    const invalid = applyRevision(initial, batch(5,
        { type: "entry_added", entry: second },
        { type: "entry_removed", entry_id: 88 },
    ));
    assert.equal(invalid.status, "resync");
    assert.deepEqual(initial.state.pending, [first]);
});

test("playback state follows ready, pause, position, resume and failure", () => {
    const initial = installSnapshot(snapshot(1));
    const started = applyRevision(initial, batch(2,
        { type: "entry_added", entry: first },
        { type: "playback_loading", entry: first },
        { type: "playback_started" },
    )).model;
    const paused = applyRevision(started, batch(3,
        { type: "playback_paused" },
        { type: "playback_position", position_ms: 3600 },
    )).model;
    assert.deepEqual(paused.state.playback, { type: "paused", entry: first, position_ms: 3600 });
    const resumed = applyRevision(paused, batch(4, { type: "playback_resumed" })).model;
    assert.equal(resumed.state.playback.type, "playing");
    assert.equal(resumed.state.playback.position_ms, 3600);
    const failed = applyRevision(resumed, batch(5,
        { type: "playback_failed", reason: "source_unavailable" },
        { type: "playback_idle" },
    ));
    assert.equal(failed.failure, "source_unavailable");
    assert.deepEqual(failed.model.state.playback, { type: "idle" });
});

class Socket extends EventTarget {
    sent = [];
    open() { this.dispatchEvent(new Event("open")); }
    send(frame) { this.sent.push(JSON.parse(frame)); }
    receive(frame) { this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(frame) })); }
    close() { this.dispatchEvent(new Event("close")); }
}

function testClient(token, options = {}) {
    const sockets = [];
    const scheduled = [];
    const states = [];
    const notices = [];
    const statuses = [];
    const values = new Map([[TOKEN_KEY, token]]);
    const storage = {
        getItem: key => values.get(key) ?? null,
        setItem: (key, value) => values.set(key, value),
        removeItem: key => values.delete(key),
    };
    const client = createSessionClient({
        makeSocket: () => {
            const socket = new Socket();
            sockets.push(socket);
            return socket;
        },
        schedule: callback => scheduled.push(callback),
        storage,
        onState: (model, identity) => states.push({ model, identity }),
        onNotice: notice => notices.push(notice),
        onStatus: status => statuses.push(status),
        ...options,
    });
    client.start();
    return { client, sockets, scheduled, states, values, notices, statuses };
}

const welcome = (role = "guest", token = null) => ({
    type: "welcome", protocol_version: 1, client_id: 9, role, token,
});

test("join QR preference is shared, restored on reconnect, and cleared by idle", () => {
    const { sockets, scheduled, states } = testClient("saved");
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    sockets[0].receive({ type: "join_qr", protocol_version: 1, visible: false });
    sockets[0].receive(batch(4, { type: "playback_loading", entry: first }, { type: "join_qr_changed", visible: true }));
    assert.equal(states.at(-1).model.state.join_qr, true);
    sockets[0].close();
    scheduled.shift()();
    sockets[1].open();
    sockets[1].receive(welcome());
    sockets[1].receive(snapshot(4));
    sockets[1].receive({ type: "join_qr", protocol_version: 1, visible: true });
    assert.equal(states.at(-1).model.state.join_qr, true);
    sockets[1].receive(batch(5, { type: "playback_idle" }));
    assert.equal(states.at(-1).model.state.join_qr, false);
});

test("reconnect sends the saved token and last revision, then replaces state after a gap", () => {
    const { sockets, scheduled, states } = testClient("saved");
    sockets[0].open();
    assert.equal(sockets[0].sent[0].token, "saved");
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    sockets[0].receive(batch(5));
    assert.equal(scheduled.length, 1);
    scheduled.shift()();
    sockets[1].open();
    assert.deepEqual(sockets[1].sent[0], {
        type: "hello", protocol_version: 1, token: "saved", last_revision: 3,
    });
    sockets[1].receive(welcome("host"));
    sockets[1].receive(snapshot(5, [second]));
    assert.deepEqual(states.at(-1).model.state.pending, [second]);
    assert.equal(states.at(-1).identity.role, "host");
});

test("invalid tokens are cleared and uncertain commands are not replayed", () => {
    const { client, sockets, scheduled, values, notices } = testClient("invalid");
    sockets[0].open();
    assert.equal(client.command({ type: "skip" }), false);
    sockets[0].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    assert.equal(values.has(TOKEN_KEY), false);
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, null);
    sockets[1].receive(welcome("guest", "fresh"));
    sockets[1].receive(snapshot(1));
    assert.equal(values.get(TOKEN_KEY), "fresh");
    assert.equal(client.command({ type: "skip" }), true);
    sockets[1].close();
    assert.ok(notices.some(notice => notice.includes("Check the queue")));
    scheduled.shift()();
    sockets[2].open();
    sockets[2].receive(welcome());
    sockets[2].receive(snapshot(2));
    assert.equal(sockets[2].sent.length, 1);
});

test("an accepted receipt reports the intent it confirmed, once", () => {
    const accepted = [];
    const { client, sockets } = testClient("saved", { onAccepted: intent => accepted.push(intent) });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(1));
    assert.equal(client.command({ type: "add_to_queue", song_id: "一.MP4" }), true);
    const { command_id } = sockets[0].sent.at(-1);
    sockets[0].receive({ type: "accepted", protocol_version: 1, command_id, revision: 1 });
    sockets[0].receive({ type: "accepted", protocol_version: 1, command_id, revision: 1 });
    assert.deepEqual(accepted, [{ type: "add_to_queue", song_id: "一.MP4" }]);
});

test("invitation is required to start a guest session and removed after admission", () => {
    const missing = testClient(null, { requiresInvitation: true });
    assert.equal(missing.sockets.length, 0);
    assert.equal(missing.statuses.at(-1), "Join required");
    let admitted = 0;
    const { client, sockets, scheduled, statuses } = testClient(null, {
        requiresInvitation: true, invitation: "invitation", onAdmitted: () => admitted++,
    });
    sockets[0].open();
    assert.equal(sockets[0].sent[0].invitation, "invitation");
    sockets[0].receive(welcome("guest", "fresh"));
    sockets[0].receive(snapshot(1));
    assert.equal(admitted, 1);
    assert.deepEqual(client.authorizationHeaders(), { Authorization: "Bearer fresh" });
    sockets[0].close();
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, "fresh");
    assert.equal(sockets[1].sent[0].invitation, undefined);
    sockets[1].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    assert.equal(sockets.length, 2);
    assert.equal(statuses.at(-1), "Join required");
});

test("a current invitation recovers an expired saved identity and a rejected invitation stops joining", () => {
    const { sockets, scheduled, statuses } = testClient("expired", {
        requiresInvitation: true, invitation: "current",
    });
    sockets[0].open();
    assert.equal(sockets[0].sent[0].token, "expired");
    sockets[0].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    sockets[1].open();
    assert.equal(sockets[1].sent[0].token, null);
    assert.equal(sockets[1].sent[0].invitation, "current");
    sockets[1].receive({ type: "error", protocol_version: 1, code: "invalid_session" });
    scheduled.shift()();
    assert.equal(sockets.length, 2);
    assert.equal(statuses.at(-1), "Join required");
});

test("phone locale prefers a saved supported language and otherwise detects Chinese", async () => {
    const { resolveLocale, createTranslator } = await import("./localization.mjs");
    assert.equal(resolveLocale("en", ["zh-CN"]), "en");
    assert.equal(resolveLocale("zh-CN", ["en-US"]), "zh-CN");
    assert.equal(resolveLocale(null, ["zh-TW"]), "zh-CN");
    assert.equal(resolveLocale("fr", ["fr-FR", "en-US"]), "en");
    assert.equal(resolveLocale(null, ["fr-FR", "zh-HK"]), "zh-CN");
    const chinese = createTranslator("zh-CN");
    const english = createTranslator("en");
    assert.equal(chinese("Queue"), "队列");
    assert.equal(english("Queue"), "Queue");
    assert.equal(chinese("Add {title}", { title: "Queue" }), "添加 Queue");
    assert.equal(chinese("Unknown message"), "Unknown message");
});

test("waveform outlines reach the seek handler without closing the connection", () => {
    const outlines = [];
    const { sockets, scheduled } = testClient("saved", { onSeek: frame => outlines.push(frame) });
    sockets[0].open();
    sockets[0].receive(welcome());
    sockets[0].receive(snapshot(3, [first]));
    const outline = { type: "waveform", protocol_version: 1, play_token: 7, mode: "original", peaks: [0, 50, 100] };
    sockets[0].receive(outline);
    assert.deepEqual(outlines, [outline]);
    assert.equal(scheduled.length, 0);
});

test("seek bars keep the loudest point they cover and repeat a short outline", () => {
    assert.deepEqual(resamplePeaks([0, 40, 10, 90, 30, 20], 3), [40, 90, 30]);
    assert.deepEqual(resamplePeaks([10, 80], 4), [10, 10, 80, 80]);
    assert.deepEqual(resamplePeaks([], 4), []);
    assert.equal(barCount(330), 66);
    assert.equal(barCount(40), 24);
});
