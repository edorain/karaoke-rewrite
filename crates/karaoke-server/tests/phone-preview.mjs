import assert from "node:assert/strict";
import { checkLocalization } from "./localization.mjs";
import { checkUiMotion } from "./ui-motion.mjs";
import { checkUiPolish } from "./ui-polish.mjs";
import { checkQueueDrag } from "./queue-drag.mjs";
import { checkPitchTempo } from "./pitch-tempo.mjs";
import { checkSavedVideoTiming, checkVideoTiming } from "./video-timing.mjs";
import { execFileSync, spawn } from "node:child_process";
import { copyFile, mkdir, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { get as httpGet } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const binary = resolve(process.argv[2] ?? "target/debug/karaoke-server");
const workspace = await mkdtemp(join(tmpdir(), "karaoke-phone-preview-"));
const library = join(workspace, "library");
const stopped = [];
const errors = [];
const remoteRequests = [];
const closedSockets = new Set();
const names = ["First", "Second", "Third"];

function start(command, args, options) {
    const child = spawn(command, args, options);
    const done = new Promise((resolve, reject) => {
        child.once("error", reject);
        child.once("close", resolve);
    });
    // Report startup failures through the waits below and reap the process on exit.
    done.catch(() => {});
    const stop = async () => {
        if (child.exitCode === null && child.signalCode === null) child.kill();
        await done;
    };
    stopped.push(stop);
    return { child, stop };
}

async function reservePort() {
    const socket = createServer();
    await new Promise((resolve, reject) => {
        socket.once("error", reject);
        socket.listen(0, "127.0.0.1", resolve);
    });
    return socket;
}

async function until(payload, label) {
    const deadline = Date.now() + 5000;
    while (Date.now() < deadline) {
        if (await payload()) return;
        await delay(25);
    }
    assert.fail(label);
}

function browser(chrome) {
    let buffer = "";
    let id = 0;
    const pending = new Map();
    chrome.stdio[4].setEncoding("utf8");
    chrome.stdio[4].on("data", chunk => {
        buffer += chunk;
        let end;
        while ((end = buffer.indexOf("\0")) !== -1) {
            const message = JSON.parse(buffer.slice(0, end));
            buffer = buffer.slice(end + 1);
            pending.get(message.id)?.(message);
            if (message.method === "Runtime.exceptionThrown") errors.push(message.params);
            if (message.method === "Network.webSocketClosed") closedSockets.add(message.sessionId);
            if (message.method === "Network.requestWillBeSent" &&
                !message.params.request.url.startsWith("http://127.0.0.1:")) {
                remoteRequests.push(message.params.request.url);
            }
            if (message.method === "Network.webSocketCreated" &&
                !message.params.url.startsWith("ws://127.0.0.1:")) {
                remoteRequests.push(message.params.url);
            }
        }
    });

    function send(method, params = {}, sessionId) {
        return new Promise((resolve, reject) => {
            const requestId = ++id;
            const timer = setTimeout(() => {
                pending.delete(requestId);
                reject(Error(`Chromium did not respond to ${method}`));
            }, 5000);
            pending.set(requestId, message => {
                clearTimeout(timer);
                pending.delete(requestId);
                if (message.error) reject(Error(JSON.stringify(message.error)));
                else resolve(message.result);
            });
            chrome.stdio[3].write(JSON.stringify({ id: requestId, method, params, sessionId }) + "\0");
        });
    }

    return async function open(url, context) {
        const { browserContextId } = context ?? await send("Target.createBrowserContext");
        const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId });
        const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
        const call = (method, params) => send(method, params, sessionId);
        await call("Runtime.enable");
        await call("Network.enable");
        await call("Page.navigate", { url });

        async function js(expression) {
            const response = await call("Runtime.evaluate", { expression, returnByValue: true });
            assert.equal(response.exceptionDetails, undefined, JSON.stringify(response.exceptionDetails));
            return response.result.value;
        }

        return {
            call,
            js,
            openTab: url => open(url, { browserContextId }),
            sessionId,
            wait: (expression, label = expression) => until(async () => {
                assert.deepEqual(errors, []);
                return js(expression);
            }, `${url}: ${label}`),
            click: selector => js(`document.querySelector(${JSON.stringify(selector)}).click()`),
            fill: (selector, value) => js(`{
                const input = document.querySelector(${JSON.stringify(selector)});
                input.value = ${JSON.stringify(value)};
                input.dispatchEvent(new Event('input', { bubbles: true }));
            }`),
        };
    };
}

async function page(client, screen) {
    await client.click(`.bottom-nav a[href="#${screen}"]`);
    await client.wait(`!document.getElementById('${screen}').hidden &&
        document.querySelector('.bottom-nav [aria-current="page"]').hash === '#${screen}'`);
}

async function singer(client, name) {
    await page(client, "profile");
    await client.fill("#singer-name", name);
    await client.click("#save-name");
    await client.wait(`document.querySelector('#profile-name').textContent === '${name}'`);
}

async function checkGuestBackgroundWidth(client) {
    for (const width of [320, 390, 1366]) {
        await client.call("Emulation.setDeviceMetricsOverride", { width, height: 568, deviceScaleFactor: 1, mobile: width < 500 });
        assert(await client.js(`{
            const bounds = selector => document.querySelector(selector).getBoundingClientRect();
            const viewportWidth = document.documentElement.clientWidth;
            const spansViewport = rect => Math.abs(rect.left) < 1 && Math.abs(rect.right - viewportWidth) < 1;
            const dockFade = getComputedStyle(document.querySelector('.dock'), '::before');
            spansViewport(bounds('.guest-masthead')) && spansViewport(bounds('.dock')) &&
                dockFade.left === '0px' && dockFade.right === '0px';
        }`), `guest header and dock backgrounds reach both edges at ${width}px`);
        assert(await client.js(`{
            const bounds = selector => document.querySelector(selector).getBoundingClientRect();
            const hero = bounds('.hero');
            const player = bounds('#guest-playback');
            const nav = bounds('.bottom-nav');
            hero.left > 0 && Math.abs(player.left - hero.left) < 1 && Math.abs(player.right - hero.right) < 1 &&
                nav.left >= hero.left - 1 && nav.right <= hero.right + 1;
        }`), `guest player and navigation stay within the content margins at ${width}px`);
    }
    await client.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });
}

async function add(client, title) {
    await page(client, "library");
    await client.fill("#search", title);
    const selector = `#songs button[aria-label="Add ${title}"]`;
    await client.wait(`Boolean(document.querySelector('${selector}'))`);
    await client.click(selector);
}

async function checkGuestPressFeedback(client) {
    await client.call("DOM.enable");
    await client.call("CSS.enable");
    const { root } = await client.call("DOM.getDocument");
    for (const selector of ["#songs button", '.bottom-nav a[href="#queue"]']) {
        const style = property => `getComputedStyle(document.querySelector(${JSON.stringify(selector)})).${property}`;
        assert.equal(await client.js(style("webkitTapHighlightColor")), "rgba(0, 0, 0, 0)",
            `${selector} suppresses the browser tap flash`);
        const restingStyle = await client.js(`[${style("backgroundColor")}, ${style("filter")}]`);
        const { nodeId } = await client.call("DOM.querySelector", { nodeId: root.nodeId, selector });
        await client.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: ["active"] });
        assert.notDeepEqual(await client.js(`[${style("backgroundColor")}, ${style("filter")}]`), restingStyle,
            `${selector} changes appearance while pressed`);
        assert.notEqual(await client.js(style("borderTopLeftRadius")), "0px", `${selector} stays rounded`);
        await client.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] });
    }
    await client.js("document.querySelector('.bottom-nav a').focus({ preventScroll: true })");
    for (const type of ["rawKeyDown", "keyUp"]) {
        await client.call("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    }
    assert(await client.js(`{
        const queue = document.querySelector('.bottom-nav a[href="#queue"]');
        const outline = getComputedStyle(queue);
        document.activeElement === queue && queue.matches(':focus-visible') &&
            outline.outlineStyle === 'solid' && outline.outlineWidth === '2px';
    }`), "keyboard navigation keeps a visible focus ring");
}

async function checkDownloads(open, guest, env) {
    const provider = join(workspace, "fixture-yt-dlp");
    await writeFile(provider, `#!/bin/sh
case "$*" in
    *--flat-playlist*"Failure fixtures"*)
        for n in 1 2 3 4 5 6 7 8 9; do printf 'scrolltest%s\\tResult %s\\n' "$n" "$n"; done
        printf 'failure0001\\tLast result\\n'
        exit 0 ;;
esac
case "$2" in
    --version) echo 2026.12.06; exit 0 ;;
    --flat-playlist) printf 'abcdefghij0\\tSearch result\\n'; exit 0 ;;
esac
case "$*" in
    *failure0001*)
        if [ ! -f "\${KARAOKE_LIBRARY_ROOT%/*}/retry-ready" ]; then
            touch "\${KARAOKE_LIBRARY_ROOT%/*}/retry-ready"
            printf 'private fixture diagnostic\\n' >&2
            head -c 65536 /dev/zero >&2
            printf 'diagnostic limit sentinel\\n' >&2
            exit 1
        fi ;;
    *failure0002*)
        while [ ! -f "\${KARAOKE_LIBRARY_ROOT%/*}/fail-host" ]; do sleep 0.05; done
        exit 1 ;;
esac
while [ "$#" -gt 1 ]; do
    case "$1" in
        --output) payload=$2; shift ;;
        --print-to-file) title=$3; shift 2 ;;
    esac
    shift
done
cp "$KARAOKE_LIBRARY_ROOT/First.mp4" "$payload" && printf 'Acquired song\\n' > "$title"
`, { mode: 0o700 });
    const diagnostics = [];
    const { child } = start(binary, [], {
        stdio: ["ignore", "ignore", "pipe"],
        env: { ...env, KARAOKE_YT_DLP_BIN: provider },
    });
    child.stderr.setEncoding("utf8").on("data", chunk => diagnostics.push(chunk));
    await until(async () => (await fetch(guest + "/health").catch(() => null))?.ok, "server with downloader is ready");
    const client = await open(guest + "/preview#youtube");
    await client.wait("document.querySelector('#connection')?.textContent === 'Live' && !document.querySelector('#download-form').hidden");
    assert.equal(await client.js("document.querySelector('#youtube-availability').hidden"), true);
    await client.fill("#download-quality", "up_to_360p");
    await client.click("#download-captions");
    await client.fill("#youtube-query", "Search result");
    await client.click("#youtube-search-form button");
    await client.wait("document.querySelector('#youtube-results button')?.textContent === 'Download'");
    await client.click("#youtube-results button");
    await client.wait("document.querySelector('#download-status').textContent === 'Download added to the song library.'");
    await client.fill("#download-quality", "up_to_720p");
    await client.click("#download-captions");
    await client.fill("#download-url", "https://youtu.be/abcdefghij1");
    await client.click("#download-submit");
    await client.wait("document.querySelector('#download-url').value === '' && !document.querySelector('#download-submit').disabled");
    await page(client, "library");
    await client.fill("#search", "Acquired song");
    await client.wait("document.querySelectorAll('#songs .row').length === 2");
    assert.deepEqual(await client.js("Array.from(document.querySelectorAll('#songs .row-text'), row => row.firstChild.textContent)"), ["Acquired song", "Acquired song"]);
    const copyIds = ["Acquired song [abcdefghij0 360p cc].mp4", "Acquired song [abcdefghij1 720p].mp4"];
    assert.deepEqual((await client.js("Array.from(document.querySelectorAll('#songs [data-instrumental-song]'), row => row.dataset.instrumentalSong)")).sort(), copyIds);
    const installed = await readdir(library);
    assert(copyIds.every(id => installed.includes(id)));
    await checkDownloadFeedback(open, guest, `http://${env.KARAOKE_HOST_BIND}`);
    await checkDownloadDismissal(open, guest, `http://${env.KARAOKE_HOST_BIND}`);
    assert.match(diagnostics.join(""), /private fixture diagnostic/);
    assert.doesNotMatch(diagnostics.join(""), /diagnostic limit sentinel/);
}

async function checkDownloadFeedback(open, guest, host) {
    const requester = await open(guest + "/#youtube");
    const observer = await open(guest);
    const hostRequester = await open(host + "/#youtube");
    for (const client of [requester, observer, hostRequester]) {
        await client.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });
        await client.wait("document.querySelector('#connection')?.textContent === 'Live' && !document.querySelector('#download-form').hidden");
    }
    await add(observer, "First");
    await requester.wait("!document.querySelector('#pause').disabled");
    await requester.fill("#download-quality", "up_to_360p");
    await requester.click("#download-captions");
    await requester.fill("#youtube-query", "Failure fixtures");
    await requester.click("#youtube-search-form button");
    await requester.wait("document.querySelectorAll('#youtube-results button').length === 10");
    await requester.js(`{
        const action = document.querySelector('#youtube-results li:last-child button');
        action.scrollIntoView({ block: 'center' });
        document.querySelector('.bottom-nav a[href="#youtube"]').focus({ preventScroll: true });
        action.click();
    }`);
    const visible = selector => `(() => {
        const element = document.querySelector('${selector}');
        const rect = element?.getBoundingClientRect();
        return rect?.height > 0 && rect.top >= 0 && rect.bottom <= innerHeight &&
            element.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
    })()`;
    const failed = "document.querySelector('#download-status')?.textContent.includes('Download failed')";
    await requester.wait(failed);
    assert(await requester.js(visible("#download-banner")), "last-result failure is visible without scrolling");
    assert(await requester.js(visible("#pause")), "guest can still reach Pause");
    assert(await requester.js("document.activeElement === document.querySelector('.bottom-nav a[href=\"#youtube\"]')"),
        "announcing the error leaves focus in place");
    assert(await requester.js("!document.body.textContent.includes('private fixture diagnostic')"),
        "tool diagnostics stay in server logs");
    assert(await observer.js("document.querySelector('#download-banner').hidden"), "failure stays private");
    await page(requester, "queue");
    await requester.call("Page.reload", {});
    await requester.wait(failed);
    await requester.click("#open-download-details");
    await requester.wait("document.querySelector('#download-details').open");
    assert.match(await requester.js("document.querySelector('#download-description').textContent"), /failure0001.*Up to 360p.*Creator captions/);
    await requester.click("#retry-download");
    await requester.wait("document.querySelector('#download-status').textContent === 'Download added to the song library.'");
    assert((await readdir(library)).includes("Acquired song [failure0001 360p cc].mp4"));

    await hostRequester.fill("#download-url", "https://youtu.be/failure0002");
    await hostRequester.click("#download-submit");
    await hostRequester.wait("document.querySelector('#download-status').textContent === 'Downloading…'");
    await hostRequester.click('.host-navigation a[href="#pending-queue"]');
    await writeFile(join(workspace, "fail-host"), "");
    await hostRequester.wait(failed);
    assert(await hostRequester.js(visible("#download-banner")), "host sees failure while viewing Queue");
    assert(await hostRequester.js(visible("#pause")), "host can still reach Pause from Queue");
    await hostRequester.click("#playback-settings > summary");
    assert(await hostRequester.js(visible("#download-banner")), "expanded settings preserve host download feedback");
    assert(await hostRequester.js(visible("#pause")), "expanded settings preserve host transport");
    await hostRequester.click("#playback-settings > summary");
    assert(await requester.js("!document.querySelector('#download-status').textContent.includes('failure0002')"),
        "another requester does not see the host's job");
    await hostRequester.fill("#download-url", "https://example.com/video");
    await hostRequester.click("#download-submit");
    await hostRequester.wait("document.querySelector('#download-status').textContent === 'Enter a valid YouTube video link.'");
    await hostRequester.click("#open-download-details");
    assert(await hostRequester.js("document.querySelector('#retry-download').hidden"),
        "invalid links need correction before resubmission");
}

async function checkDownloadDismissal(open, guest, host) {
    const live = "document.querySelector('#connection')?.textContent === 'Live'";
    const enabled = "!document.querySelector('#download-submit').disabled";
    const hidden = "document.querySelector('#download-banner').hidden";
    const dismiss = "#dismiss-download";
    const buttonHidden = `document.querySelector('${dismiss}').hidden`;

    async function submit(client, video) {
        await client.wait(enabled);
        await client.fill("#download-url", `https://youtu.be/${video}`);
        await client.click("#download-submit");
    }

    async function success(client, video) {
        await client.wait(`!(${hidden}) &&
            document.querySelector('#download-status').textContent === 'Download added to the song library.'`);
        assert((await readdir(library)).includes(`Acquired song [${video}].mp4`));
        assert(await client.js(`Boolean(document.querySelector('${dismiss}'))`), "success has a dismiss button");
        assert.equal(await client.js(buttonHidden), false);
    }

    for (const [origin, first, second] of [
        [guest, "dismiss0001", "dismiss0002"],
        [host, "dismiss0003", "dismiss0004"],
    ]) {
        const client = await open(origin + "/#youtube");
        await client.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });
        await client.wait(live);
        await submit(client, first);
        await success(client, first);
        await client.js(`document.querySelector('${dismiss}').focus()`);
        await client.click(dismiss);
        assert.equal(await client.js(hidden), true);
        assert(await client.js("document.activeElement.matches('nav a')"), "dismissal returns keyboard focus to navigation");
        assert.equal(await client.js("document.querySelector('#download-announcement').textContent"), "");
        if (origin === guest) {
            const otherTab = await client.openTab(origin + "/");
            await otherTab.wait(live);
            await success(otherTab, first);
            await page(client, "queue");
        } else {
            await client.click('.host-navigation a[href="#pending-queue"]');
            await client.wait("location.hash === '#pending-queue'");
        }
        assert.equal(await client.js(hidden), true);
        await client.fill("#download-url", "https://youtu.be/reconnect00");
        closedSockets.delete(client.sessionId);
        await client.js("window.dispatchEvent(new Event('online'))");
        await until(() => closedSockets.has(client.sessionId), "download requester reconnects");
        // Replayed success clears the URL field, even when the banner stays dismissed.
        await client.wait(`${live} && ${enabled} && document.querySelector('#download-url').value === ''`);
        assert.equal(await client.js(hidden), true);
        await client.call("Page.reload", {});
        // The replayed outcome still updates the status inside the hidden banner.
        await client.wait(`${live} && document.querySelector('#download-status').textContent === 'Download added to the song library.'`);
        assert.equal(await client.js(hidden), true);
        if (origin === guest) await page(client, "youtube");
        await submit(client, second);
        await success(client, second);
        await client.click(dismiss);
        await submit(client, "failure0002");
        await client.wait(`!(${hidden}) && document.querySelector('#download-status').textContent === 'Download failed.'`);
        assert.equal(await client.js(buttonHidden), true);
        await client.click("#open-download-details");
        await client.wait("document.querySelector('#download-details').open && !document.querySelector('#retry-download').hidden");
    }
    console.log("PASS guest and host download success dismissal, reconnect, reload and subsequent outcomes");
}

async function checkQueueClear(guest, host) {
    const entryCount = count => `document.querySelectorAll('#queue li').length === ${count}`;
    await host.wait(`${entryCount(0)} && document.querySelector('#clear-queue')?.disabled`);
    assert.equal(await guest.js("document.querySelector('#clear-queue')"), null);

    await guest.click("#pause");
    await guest.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
    await add(guest, "First");
    await host.wait(`${entryCount(1)} && !document.querySelector('#clear-queue').disabled`);
    await host.click("#clear-queue");
    await host.wait("document.querySelector('#clear-queue-dialog').open");
    assert.equal(await host.js("document.activeElement.id"), "cancel-clear-queue");
    await host.click("#cancel-clear-queue");
    await host.wait(`${entryCount(1)} && !document.querySelector('#clear-queue-dialog').open`);

    await host.click("#clear-queue");
    await host.wait("document.querySelector('#clear-queue-dialog').open");
    await add(guest, "Third");
    await host.wait(`${entryCount(2)} && !document.querySelector('#clear-queue-dialog').open`);
    await host.click("#clear-queue");
    await host.wait("document.querySelector('#clear-queue-dialog').open");
    await host.click("#confirm-clear-queue");
    await host.wait(`${entryCount(0)} && document.querySelector('#clear-queue').disabled`);
    await page(guest, "queue");
    await guest.wait("document.querySelectorAll('#queue-entries li').length === 0 && " +
        "document.querySelector('#next-title').textContent === 'No songs waiting'");
    assert.equal(await guest.js("document.querySelector('#current-title').textContent"), "Second");
    assert.equal(await guest.js("document.querySelector('#pause').getAttribute('aria-label')"), "Resume");
    console.log("PASS confirmed host queue clear, cancellation, queue changes during confirmation and preserved playback");
}

async function checkLibraryRename(guest, host) {
    const third = '#songs button[aria-label="Rename Third"]';
    await host.wait(`Boolean(document.querySelector(${JSON.stringify(third)}))`);
    await page(guest, "library");
    await guest.fill("#search", "");
    await guest.wait("document.querySelectorAll('#songs li').length === 3");
    assert.equal(await guest.js("document.querySelector('#rename-song-dialog, #songs button[aria-label^=Rename]')"), null);
    await writeFile(join(library, "Third.en-US.srt"), "captions");

    const rename = async (song, title) => {
        await host.click(`#songs button[aria-label="Rename ${song}"]`);
        await host.wait("document.querySelector('#rename-song-dialog').open");
        await host.fill("#rename-song-title", title);
        await host.click("#save-song-title");
    };
    await rename("Second", "Currently paused");
    await host.wait("document.querySelector('#notice').textContent.includes('playing or queued')");
    await rename("Third", "First");
    await host.wait("document.querySelector('#notice').textContent.includes('already in use')");
    assert.equal(await readFile(join(library, "Third.en-US.srt"), "utf8"), "captions");

    await rename("Third", "新しい歌");
    for (const client of [host, guest]) {
        await client.wait(`document.querySelector('#songs button[aria-label="Add 新しい歌"]') &&
            !document.querySelector('#songs button[aria-label="Add Third"]')`);
    }
    assert.equal(await readFile(join(library, "新しい歌.en-US.srt"), "utf8"), "captions");
    assert(!(await readdir(library)).includes("Third.mp4"));
    assert(!(await readdir(library)).includes("Third.en-US.srt"));
    await add(guest, "新しい歌");
    await guest.wait("document.querySelector('#next-title').textContent === '新しい歌'");
    assert.equal(await guest.js("document.querySelector('#current-title').textContent"), "Second");
    console.log("PASS host library rename, active and collision rejections, subtitle rename and guest catalog refresh");
}

async function checkLibraryDelete(guest, host) {
    await page(guest, "library");
    assert.equal(await guest.js("document.querySelector('#delete-song-dialog, #songs button[aria-label^=Delete]')"), null);
    await guest.fill("#search", "");
    await copyFile(join(library, "First.mp4"), join(library, "Delete me.mp4"));
    await writeFile(join(library, "Delete me.en.srt"), "captions");
    await host.click("#rescan");
    await guest.wait(`document.querySelector('#songs button[aria-label="Add Delete me"]')`);
    await host.wait(`document.querySelector('#songs button[aria-label="Delete Delete me"]')`);
    async function openDelete(title) {
        await host.click(`#songs button[aria-label="Delete ${title}"]`);
        await host.wait("document.querySelector('#delete-song-dialog').open");
        assert.equal(await host.js("document.activeElement.id"), "cancel-delete-song");
    }

    await openDelete("Delete me");
    assert.equal(await host.js("document.querySelector('#delete-song-target').textContent"), "Delete me.mp4");
    await host.click("#cancel-delete-song");
    await host.wait("!document.querySelector('#delete-song-dialog').open");
    assert.equal(await readFile(join(library, "Delete me.en.srt"), "utf8"), "captions");

    for (const title of ["Second", "新しい歌"]) {
        await openDelete(title);
        await host.click("#confirm-delete-song");
        await host.wait("document.querySelector('#notice').textContent.includes('playing or queued')");
    }

    await openDelete("Delete me");
    await host.click("#confirm-delete-song");
    for (const client of [host, guest]) {
        await client.wait(`!document.querySelector('#songs button[aria-label="Add Delete me"]') &&
            document.querySelector('#songs button[aria-label="Add Second"]') &&
            document.querySelector('#next-title').textContent === '新しい歌' &&
            document.querySelector('#current-title').textContent === 'Second'`);
    }
    const files = await readdir(library);
    assert(!files.includes("Delete me.mp4") && !files.includes("Delete me.en.srt"));
    assert(!files.some(name => name.startsWith(".karaoke-delete-")));
    console.log("PASS host library deletion, confirmation, queued song protection and guest catalog refresh");
}

async function checkHostLibraryLayout(host) {
    const title = "長い曲名".repeat(16);
    await copyFile(join(library, "First.mp4"), join(library, title + ".mp4"));
    await host.click("#rescan");
    const addSong = `#songs button[aria-label="Add ${title}"]`;
    await host.wait(`Boolean(document.querySelector('${addSong}'))`);

    for (const width of [240, 280, 320, 430, 1366]) {
        await host.call("Emulation.setDeviceMetricsOverride", {
            width, height: 844, deviceScaleFactor: 1, mobile: width < 500,
        });
        const layout = await host.js(`(() => {
            const row = document.querySelector('${addSong}').closest('li');
            const bounds = row.getBoundingClientRect();
            const title = row.querySelector('.row-text').getBoundingClientRect();
            const buttons = [...row.querySelectorAll('button')];
            return {
                labels: buttons.map(button => button.textContent).sort(),
                titleWidth: title.width,
                stacked: buttons.every(button => button.getBoundingClientRect().top >= title.bottom),
                fits: buttons.every(button => {
                    const rect = button.getBoundingClientRect();
                    return rect.left >= bounds.left && rect.right <= bounds.right && rect.height >= 44;
                }),
            };
        })()`);
        assert.deepEqual(layout.labels, ["Add", "Delete", "Rename"]);
        assert(layout.titleWidth >= 160, `host Library title has room at ${width}px`);
        assert.equal(layout.stacked, width < 500, `host Library actions placement at ${width}px`);
        assert(layout.fits, `host Library actions fit at ${width}px`);
    }
    console.log("PASS host Library titles and actions at narrow and desktop widths");
}

async function checkGuestPlaybackSummary(guest) {
    const longTitle = "長い曲名".repeat(16);
    const viewport = { width: 320, height: 568, deviceScaleFactor: 1, mobile: true };
    const reducedMotion = value => guest.call("Emulation.setEmulatedMedia", {
        features: [{ name: "prefers-reduced-motion", value }],
    });
    await guest.call("Emulation.setDeviceMetricsOverride", viewport);
    await reducedMotion("no-preference");
    await guest.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
    await guest.wait(`document.querySelector('#next-title').textContent === '新しい歌'`);
    assert(await guest.js(`{
        const selector = id => document.getElementById(id);
        getComputedStyle(selector('guest-playback')).borderBottomWidth === '0px' &&
            !selector('connection').getClientRects().length && document.querySelector('.brand').hidden &&
            selector('now-playing-label').textContent === 'Paused' &&
            selector('next-title').getAnimations().length === 0 &&
            selector('position').closest('#queue') !== null;
    }`), "the compact header displays playback status and keeps elapsed time in Queue");
    await add(guest, longTitle);
    await guest.click("#skip");
    await guest.wait(`document.querySelector('#next-title').textContent === '${longTitle}'`);
    await guest.wait("document.querySelector('#next-title').getAnimations().length === 1", "long Up Next title scrolls");
    assert.equal(await guest.js("document.querySelector('#current-title').getAnimations().length"), 0);
    await reducedMotion("reduce");
    await guest.wait("document.querySelector('#next-title').getAnimations().length === 0");
    await reducedMotion("no-preference");
    await guest.call("Emulation.setDeviceMetricsOverride", { ...viewport, width: 1366, mobile: false });
    await guest.wait("document.querySelector('#next-title').getAnimations().length === 0", "fitting Up Next title stays still");
    await guest.call("Emulation.setDeviceMetricsOverride", viewport);
    await guest.wait("document.querySelector('#next-title').getAnimations().length === 1", "Up Next scrolls again at phone width");
    await guest.click("#skip");
    await guest.wait(`document.querySelector('#current-title').textContent === '${longTitle}'`);
    assert(await guest.js(`{
        const title = document.querySelector('#current-title');
        title.scrollWidth > title.clientWidth && title.getAnimations().length === 0 &&
            document.querySelector('#next-title').getClientRects().length === 0;
    }`), "a long current title stays still and an empty Up Next row disappears");
    await guest.click(".playback a[href='#queue']");
    await guest.wait(`document.querySelector('#queue-current-title').textContent === '${longTitle}' &&
        document.querySelector('#queue-current-title').getClientRects().length > 0`);
    console.log("PASS compact guest playback summary, Queue details and overflow-only motion with reduced motion");
}

let sockets;
try {
    await mkdir(library);
    execFileSync("ffmpeg", ["-v", "error", "-f", "lavfi", "-i", "color=size=96x64:rate=10",
        "-f", "lavfi", "-i", "anullsrc", "-t", "60", "-c:v", "mpeg4", "-c:a", "aac", join(library, "First.mp4")]);
    await writeFile(join(library, "First.srt"), "1\n00:00:00,000 --> 00:00:30,000\nFixture lyrics\n");
    await Promise.all(names.slice(1).map(name => copyFile(join(library, "First.mp4"), join(library, name + ".mp4"))));
    const blocked = join(workspace, "block-load");
    const player = join(workspace, "fixture-mpv");
    execFileSync("mkfifo", [join(workspace, "load-gate")]);
    await writeFile(player, `#!/bin/sh
if [ -f "$KARAOKE_BROWSER_FIXTURE/block-load" ]; then
    rm "$KARAOKE_BROWSER_FIXTURE/block-load"
    exec cat "$KARAOKE_BROWSER_FIXTURE/load-gate"
fi
exec mpv "$@"
`, { mode: 0o700 });
    sockets = await Promise.all([reservePort(), reservePort()]);
    const [guestBind, hostBind] = sockets.map(socket => `http://${socket.address().address}:${socket.address().port}`);
    await Promise.all(sockets.map(socket => new Promise(resolve => socket.close(resolve))));
    sockets = null;
    const env = {
        ...process.env,
        KARAOKE_GUEST_BIND: new URL(guestBind).host,
        KARAOKE_HOST_BIND: new URL(hostBind).host,
        KARAOKE_GUEST_ORIGIN: guestBind,
        KARAOKE_HOST_ORIGIN: hostBind,
        KARAOKE_LIBRARY_ROOT: library,
        KARAOKE_BROWSER_FIXTURE: workspace,
        KARAOKE_MPV_BIN: player,
        KARAOKE_MPV_HEADLESS: "true",
    };
    delete env.KARAOKE_YT_DLP_BIN;
    delete env.KARAOKE_CONFIG;
    let server = start(binary, [], { stdio: ["ignore", "ignore", "inherit"], env });
    await until(async () => (await fetch(guestBind + "/health").catch(() => null))?.ok, "server becomes ready");
    const preview = await fetch(guestBind + "/preview");
    assert.equal(preview.status, 200, "the former preview URL still serves the guest layout");
    const artwork = await fetch(guestBind + "/assets/library-hero.webp");
    assert.equal(artwork.headers.get("content-type"), "image/webp");
    assert((await artwork.arrayBuffer()).byteLength > 0, "artwork is served locally");
    assert.equal((await fetch(hostBind + "/preview")).status, 404, "preview is guest-only");
    const guest = await fetch(guestBind);
    assert.equal(guest.status, 200);
    const guestPage = await guest.text();
    assert.match(guestPage, /class="bottom-nav"/, "the QR destination serves the redesigned guest page");
    assert.equal(guestPage, await preview.text(), "the root and preview URL serve the same guest layout");

    const openPage = browser(start("chromium", [
        "--headless", "--disable-gpu", "--disable-dev-shm-usage", "--disable-background-networking",
        "--remote-debugging-pipe", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        "--user-data-dir=" + join(workspace, "chromium"), "about:blank",
    ], { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] }).child);

    async function invitationUrl(url) {
        const target = new URL(url);
        const tv = await fetch(hostBind + "/tv");
        assert.equal(tv.status, 200);
        const link = (await tv.text()).match(/id="join-link" href="([^"]+)"/)?.[1];
        assert(link, "the local TV provides the current private link");
        target.hash = new URL(link).hash;
        return target.href;
    }
    async function open(url) {
        if (new URL(url).origin !== guestBind) return openPage(url);
        const client = await openPage(await invitationUrl(url));
        await client.wait("document.querySelector('#connection')?.textContent === 'Live'");
        assert.equal(await client.js("location.hash"), "", "admission removes the invitation");
        const hash = new URL(url).hash;
        if (hash) await client.js(`location.hash = ${JSON.stringify(hash)}`);
        return client;
    }
    const initialInvitation = await invitationUrl(guestBind);
    await checkLocalization(openPage, guestBind, hostBind, initialInvitation);
    const uninvited = await openPage(guestBind);
    await uninvited.wait("document.querySelector('#join-prompt')?.open");
    assert.equal((await fetch(guestBind + "/library")).status, 401);
    assert.equal((await fetch(guestBind + "/tv")).status, 404);
    const forgedHostStatus = await new Promise((resolve, reject) => {
        httpGet(hostBind + "/tv", { headers: { Host: "wrong.invalid" } }, response => {
            response.resume();
            resolve(response.statusCode);
        }).on("error", reject);
    });
    assert.equal(forgedHostStatus, 403);
    const [alex, maya, host] = await Promise.all([open(guestBind), open(guestBind + "/preview"), open(hostBind)]);
    for (const client of [alex, maya, host]) await client.wait("document.querySelector('#connection')?.textContent === 'Live'");
    assert(await host.js("document.documentElement.classList.contains('host-workspace')"), "the host root opens the redesigned controls");
    const bookmark = await open(hostBind + "/admin-preview#pending-queue");
    await bookmark.wait("document.querySelector('#connection')?.textContent === 'Live'");
    assert.equal(await bookmark.js("location.pathname + location.hash"), "/#pending-queue");
    assert.equal(await host.js("document.querySelector('.tv-link').getAttribute('href')"), "/tv");
    assert.equal(await host.js("document.querySelector('#rescan').hidden"), false);
    assert.equal(await alex.js("document.querySelectorAll('#rescan, .tv-link').length"), 0);

    for (const [width, height] of [[320, 568], [390, 844], [1366, 900]]) {
        await alex.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: width < 500 });
        for (const screen of ["queue", "youtube", "profile", "library"]) {
            await page(alex, screen);
            assert(await alex.js(`document.documentElement.scrollWidth <= innerWidth &&
                ['.brand', '#connection', '.bottom-nav'].every(selector => {
                    const rect = document.querySelector(selector).getBoundingClientRect();
                    return rect.width > 0 && rect.top >= 0 && rect.bottom <= innerHeight;
                })`), `${screen} fits a ${width}px viewport`);
            assert(await alex.js("document.querySelector('.playback').getClientRects().length === 0"),
                "the idle header has no player");
        }
    }
    await alex.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });
    await alex.wait("document.querySelectorAll('#songs .row').length === 3");
    await checkGuestPressFeedback(alex);
    assert(await alex.js(`{
        window.scrollTo(0, document.body.scrollHeight);
        document.querySelector('#songs .row:last-child').getBoundingClientRect().bottom <=
            document.querySelector('.dock').getBoundingClientRect().top;
    }`), "last result clears the dock");
    await alex.js("document.querySelector('#search').focus()");
    assert.equal(await alex.js("getComputedStyle(document.querySelector('.searchbox')).outlineStyle"), "solid");
    await alex.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 360, deviceScaleFactor: 1, mobile: true });
    assert(await alex.js(`document.activeElement.id === 'search' &&
        document.querySelector('.dock').getBoundingClientRect().bottom <= innerHeight`),
    "search keeps focus with a shorter viewport");
    await alex.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });

    await singer(alex, "Alex");
    await singer(maya, "Maya");
    await page(alex, "profile");
    await alex.click('.picture-choice[data-picture="2"]');
    await alex.wait("document.querySelector('#profile-picture').dataset.picture === '2'");
    assert.equal(await alex.js("document.querySelector('.picture-choice[aria-pressed=true]').dataset.picture"), "2");
    assert.equal(await maya.js("document.querySelector('#profile-picture').dataset.picture"), "0");
    const pictureTab = await alex.openTab(await alex.js("location.origin + '/#profile'"));
    await pictureTab.wait("document.querySelector('#profile-picture')?.dataset.picture === '2'");
    await pictureTab.click('.picture-choice[data-picture="4"]');
    await alex.wait("document.querySelector('#profile-picture').dataset.picture === '4'");
    await pictureTab.call("Page.reload");
    await pictureTab.wait("document.querySelector('#profile-picture')?.dataset.picture === '4'");
    await pictureTab.click('.picture-choice[data-picture="0"]');
    await alex.wait("document.querySelector('#profile-picture').dataset.picture === '0'");
    await add(alex, "First");
    await alex.wait("!document.querySelector('#pause').disabled");
    await add(maya, "Second");
    await maya.wait("document.querySelector('#next-title').textContent === 'Second'");
    await add(alex, "Third");
    await alex.fill("#search", "");
    await alex.wait("document.querySelectorAll('#songs .row').length === 3");
    await alex.wait("document.querySelector('#next-title').textContent === 'Second'");
    await checkGuestBackgroundWidth(alex);
    assert(await alex.js(`{
        window.scrollTo(0, document.body.scrollHeight);
        const header = document.querySelector('.masthead');
        scrollY > 0 && header.getBoundingClientRect().top === 0 &&
            document.querySelector('.brand').hidden && !document.querySelector('.dock .playback') &&
            ['#current-title', '#next-title', '#pause', '#skip', '.bottom-nav'].every(selector => {
                const rect = document.querySelector(selector).getBoundingClientRect();
                return rect.width > 0 && rect.top >= 0 && rect.bottom <= innerHeight;
            });
    }`), "the player replaces the brand and stays visible while scrolling");
    await alex.click(".playback a[href='#queue']");
    await alex.wait(`!document.querySelector('#queue').hidden &&
        document.querySelector('.bottom-nav [aria-current="page"]').hash === '#queue' &&
        document.activeElement.id === 'queue-heading' && scrollY === 0`);
    await page(alex, "queue");
    await page(maya, "queue");
    await checkUiMotion(alex, host);
    await checkUiPolish(alex, maya, host);
    await checkPitchTempo(alex, maya, host);
    await checkVideoTiming(alex, maya, host);
    await alex.wait("document.querySelectorAll('#queue-entries li').length === 2");
    await maya.wait("document.querySelectorAll('#queue-entries li').length === 2");
    assert.equal(await alex.js("document.querySelector('#queue-entries button').getAttribute('aria-label')"), "Remove Third");
    assert.equal(await maya.js("document.querySelector('#queue-entries button').getAttribute('aria-label')"), "Remove Second");
    await host.wait("document.querySelector('#queue button[aria-label=\"Move Second down\"]') !== null");
    await checkQueueDrag(host, alex, maya);
    await page(alex, "youtube");
    assert.equal(await alex.js("document.querySelector('#youtube-search-form').hidden"), true);
    assert.equal(await alex.js("document.querySelector('#youtube-availability').hidden"), false);
    await alex.click("#pause");
    assert.equal(await alex.js("location.hash"), "#youtube", "pausing does not open Queue");
    await maya.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
    await page(alex, "profile");
    await alex.click("#skip");
    for (const client of [alex, maya]) {
        await client.wait("document.querySelector('#current-title').textContent === 'Second' && document.querySelector('#next-title').textContent === 'Third'");
    }
    await alex.js("window.dispatchEvent(new Event('online'))");
    await until(() => closedSockets.has(alex.sessionId), "the preview reconnects its WebSocket");
    await alex.wait("document.querySelector('#connection')?.textContent === 'Live' && document.querySelector('#profile-name').textContent === 'Alex'");
    assert.equal(await alex.js("document.querySelector('#current-title').textContent"), "Second");
    assert.equal(await alex.js("document.querySelector('#next-title').textContent"), "Third");
    await alex.click("#skip");
    await maya.wait("document.querySelector('#current-title').textContent === 'Third'");
    await alex.wait("document.querySelector('#current-title').textContent === 'Third'");
    await alex.click("#skip");
    await maya.wait("document.querySelector('#skip').disabled && document.querySelector('#pause').disabled");
    await maya.wait("!document.querySelector('.brand').hidden && document.querySelector('.playback').hidden");

    await writeFile(blocked, "");
    await add(alex, "First");
    await until(async () => !(await readdir(workspace)).includes("block-load"), "fixture player holds the first load");
    await alex.wait("document.querySelector('#position').textContent === 'Loading' && !document.querySelector('#skip').disabled");
    assert(await alex.js("!document.querySelector('.playback').hidden"), "the sticky player is available during loading");
    assert.equal(await alex.js("document.querySelector('#pause').disabled"), true);
    await add(alex, "Second");
    await alex.wait("document.querySelector('#next-title').textContent === 'Second'");
    await alex.click("#skip");
    await maya.wait("document.querySelector('#current-title').textContent === 'Second' && !document.querySelector('#pause').disabled");
    await checkQueueClear(maya, host);
    await checkLibraryRename(maya, host);
    await checkLibraryDelete(maya, host);
    await checkHostLibraryLayout(host);
    await checkGuestPlaybackSummary(maya);
    const savedSong = await maya.js("document.querySelector('#queue-current-title').textContent");
    await checkSavedVideoTiming(maya, async () => {
        await server.stop();
        server = start(binary, [], { stdio: ["ignore", "ignore", "inherit"], env });
        await until(async () => (await fetch(guestBind + "/health").catch(() => null))?.ok, "restarted server becomes ready");
        await maya.call("Page.reload");
        await maya.wait("document.querySelector('#join-prompt')?.open");
        const newInvitation = await invitationUrl(guestBind);
        assert(newInvitation !== initialInvitation, "restart rotates the invitation");
        const obsolete = await openPage(initialInvitation);
        await obsolete.wait("document.querySelector('#join-prompt')?.open");
        await maya.call("Page.navigate", { url: newInvitation });
        await maya.wait("document.querySelector('#connection')?.textContent === 'Live'");
        await add(maya, savedSong);
        await page(maya, "queue");
        await maya.wait("!document.querySelector('#playback-settings').hidden");
        await maya.click("#playback-settings > summary");
    });
    await server.stop();
    await checkDownloads(open, guestBind, env);
    assert.deepEqual(errors, []);
    assert.deepEqual(remoteRequests, []);
    console.log("PASS guest preview in Chromium · sticky player, Queue navigation, dock, two guests, queue ownership, pause, skip, reconnect, offline assets and both download paths");
} finally {
    sockets?.forEach(socket => socket.close());
    for (const stop of stopped.reverse()) await stop();
    await rm(workspace, { force: true, recursive: true, maxRetries: 3, retryDelay: 50 });
}
