// The layered guest and host page in a real Chromium, against the real server and headless mpv.
// Usage: node phone-preview.mjs [path/to/karaoke-server]. Needs chromium, mpv and ffmpeg.
// KARAOKE_CHROMIUM names another browser binary.
import assert from "node:assert/strict";
import { checkCard, checkNativeScrolling } from "./card.mjs";
import {
    add, closeSheet, live, openSession, paused, removeEntry, rename, resumed, search, showCard,
    showControls, skip, waitQueue,
} from "./guest-page.mjs";
import {
    browser, closedSockets, errors, remoteRequests, start, stopAll, until,
} from "./harness.mjs";
import { checkLocalization } from "./localization.mjs";
import { checkPitchTempo } from "./pitch-tempo.mjs";
import { checkQueueDrag } from "./queue-drag.mjs";
import { checkSeekAndLoop } from "./seek-loop.mjs";
import { checkToast } from "./toast.mjs";
import { checkUiMotion } from "./ui-motion.mjs";
import { checkUiPolish } from "./ui-polish.mjs";
import { checkSavedVideoTiming, checkVideoTiming } from "./video-timing.mjs";
import { execFileSync } from "node:child_process";
import { copyFile, mkdir, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { get as httpGet } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const binary = resolve(process.argv[2] ?? "target/debug/karaoke-server");
const chromium = process.env.KARAOKE_CHROMIUM ?? "chromium";
const workspace = await mkdtemp(join(tmpdir(), "karaoke-phone-preview-"));
const library = join(workspace, "library");
const names = ["First", "Second", "Third"];

async function reservePort() {
    const socket = createServer();
    await new Promise((resolve, reject) => {
        socket.once("error", reject);
        socket.listen(0, "127.0.0.1", resolve);
    });
    return socket;
}

async function checkPressFeedback(client) {
    await client.call("DOM.enable");
    await client.call("CSS.enable");
    const { root } = await client.call("DOM.getDocument");
    for (const selector of ["#songs button.add", 'nav [data-go="line"]']) {
        const style = property => `getComputedStyle(document.querySelector(${JSON.stringify(selector)})).${property}`;
        assert.equal(await client.js(style("webkitTapHighlightColor")), "rgba(0, 0, 0, 0)",
            `${selector} suppresses the browser tap flash`);
        assert.equal(await client.js(style("transform")), "none");
        const { nodeId } = await client.call("DOM.querySelector", { nodeId: root.nodeId, selector });
        await client.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: ["active"] });
        assert.notEqual(await client.js(style("transform")), "none", `${selector} changes appearance while pressed`);
        assert.notEqual(await client.js(style("borderTopLeftRadius")), "0px", `${selector} stays rounded`);
        await client.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] });
    }
    await client.js("document.querySelector('nav button').focus({ preventScroll: true })");
    await client.press("Tab");
    assert(await client.js(`(() => {
        const queue = document.querySelector('nav [data-go="line"]');
        const outline = getComputedStyle(queue);
        return document.activeElement === queue && queue.matches(':focus-visible') &&
            outline.outlineStyle === 'solid' && outline.outlineWidth === '3px';
    })()`), "keyboard navigation keeps a visible focus ring");
}

async function checkPictures(alex, maya) {
    const picture = "document.querySelector('#profile-picture')?.dataset.picture";
    await openSession(alex);
    await alex.tap('.picture-choice[data-picture="2"]');
    await alex.wait(`${picture} === '2'`);
    assert.equal(await alex.js("document.querySelector('.picture-choice[aria-pressed=true]').dataset.picture"), "2");
    assert.equal(await maya.js(picture), "0");
    const tab = await alex.openTab(await alex.js("location.origin + '/'"));
    await tab.wait(`${picture} === '2'`);
    await openSession(tab);
    await tab.tap('.picture-choice[data-picture="4"]');
    await alex.wait(`${picture} === '4'`);
    await tab.call("Page.reload");
    await tab.wait(`${picture} === '4' && ${live}`);
    await openSession(tab);
    await tab.tap('.picture-choice[data-picture="0"]');
    await alex.wait(`${picture} === '0'`);
    await closeSheet(alex, "session-sheet");
    console.log("PASS profile pictures are private, shared across tabs and restored");
}

// UNDO01: one press skips, and the singer who skipped can take it back from the toast.
async function checkUndoSkip(alex, maya) {
    const current = title => `document.querySelector('#current-title').textContent === '${title}'`;
    await alex.tap("#pause");
    await maya.wait(resumed);
    await skip(alex);
    await alex.wait(`document.querySelector('#notice-text').textContent === 'Skipped · First' &&
        document.querySelector('#notice-action').textContent === 'Undo' &&
        !document.querySelector('#notice').classList.contains('error')`);
    assert.equal(await alex.js("document.querySelector('dialog[open]')"), null, "Skip asks nothing first");
    assert(await maya.js("!document.querySelector('#notice-text').textContent.startsWith('Skipped')"),
        "only the participant who skipped is offered Undo");
    await maya.wait(`${current("Second")} && !document.querySelector('#pause').disabled`);
    await alex.tap("#notice-action");
    for (const client of [alex, maya]) {
        await client.wait(`${current("First")} && !document.querySelector('#pause').disabled`);
        await waitQueue(client, ["Second", "Third"]);
    }
    await alex.wait("document.querySelector('#notice').hidden");
    await maya.wait(resumed);
    console.log("PASS skip on the first press and undo from its toast");
}

const ticket = (id, label, title) => `!document.querySelector('#${id}').hidden &&
    document.querySelector('#${id} .label').textContent === ${JSON.stringify(label)} &&
    document.querySelector('#${id} strong').textContent === ${JSON.stringify(title)}`;

async function checkOfflineYoutube(client) {
    await search(client, "No such song");
    await client.wait(`!document.querySelector('#youtube').hidden &&
        document.querySelector('#youtube-heading').textContent === 'No library match'`);
    assert.equal(await client.js("document.querySelector('#youtube-search').hidden"), true);
    assert.equal(await client.js("document.querySelector('#youtube-availability').hidden"), false);
    await client.fill("#search", "");
    await client.wait("document.querySelector('#youtube').hidden");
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
    const client = await open(guest + "/preview");
    await client.viewport(320, 568);
    await search(client, "Search result");
    await client.wait("!document.querySelector('#youtube-search').hidden");
    assert.equal(await client.js("document.querySelector('#youtube-availability').hidden"), true);
    await client.tap("#youtube-search");
    await client.wait("document.querySelector('#youtube-results button')?.textContent === 'Download & queue'");
    await chooseCopy(client, "up_to_360p");
    await client.tap("#youtube-results button");
    await client.wait(downloaded);
    assert.equal(await client.js("document.querySelector('#search').value"), "", "a requested download clears the search");
    await search(client, "https://youtu.be/abcdefghij1");
    await client.wait("document.querySelector('#youtube-search').textContent === 'Preview YouTube link'");
    await client.tap("#youtube-search");
    await client.wait("!document.querySelector('#download-form').hidden");
    await chooseCopy(client, "up_to_720p");
    await client.tap("#download-submit");
    await client.wait("!document.querySelector('#download-submit').disabled && " + downloaded);
    await until(async () => (await readdir(library)).includes("Acquired song [abcdefghij1 720p].mp4"), "the pasted link");
    await search(client, "Acquired song");
    await client.wait("document.querySelectorAll('#songs .row').length === 2");
    assert.deepEqual(await client.js("Array.from(document.querySelectorAll('#songs .row-text strong'), title => title.textContent)"), ["Acquired song", "Acquired song"]);
    const copyIds = ["Acquired song [abcdefghij0 360p cc].mp4", "Acquired song [abcdefghij1 720p].mp4"];
    assert.deepEqual((await client.js("Array.from(document.querySelectorAll('#songs [data-instrumental-song]'), row => row.dataset.instrumentalSong)")).sort(), copyIds);
    const installed = await readdir(library);
    assert(copyIds.every(id => installed.includes(id)));
    await checkDownloadFeedback(open, guest, `http://${env.KARAOKE_HOST_BIND}`);
    await checkDownloadDismissal(open, guest, `http://${env.KARAOKE_HOST_BIND}`);
    assert.match(diagnostics.join(""), /private fixture diagnostic/);
    assert.doesNotMatch(diagnostics.join(""), /diagnostic limit sentinel/);
}

// Download outcomes share the one toast (DWF01).
const toastText = "document.querySelector('#notice-text').textContent";
const toastShown = "!document.querySelector('#notice').hidden";
const downloaded = `${toastShown} && ${toastText} === 'Download added to the song library.'`;

// Picks a quality and toggles captions in the collapsed "Quality & captions" section.
async function chooseCopy(client, quality) {
    if (!await client.js("document.querySelector('#download-settings').open")) {
        await client.tap("#download-settings > summary");
    }
    await client.choose("#download-quality", quality);
    await client.tap("#download-captions");
}

const visible = selector => `(() => {
    const element = document.querySelector('${selector}');
    const rect = element?.getBoundingClientRect();
    return rect?.height > 0 && rect.top >= 0 && rect.bottom <= innerHeight &&
        element.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
})()`;
const failed = `${toastShown} && ${toastText}.includes('Download failed') && document.querySelector('#notice').classList.contains('error')`;

async function checkDownloadFeedback(open, guest, host) {
    const requester = await open(guest + "/");
    const observer = await open(guest);
    const hostRequester = await open(host + "/");
    for (const client of [requester, observer, hostRequester]) {
        await client.viewport(320, 568);
        await client.wait(live);
    }
    await add(observer, "First");
    await requester.wait("!document.querySelector('#pause').disabled");
    await search(requester, "Failure fixtures");
    await requester.wait("!document.querySelector('#youtube-search').hidden");
    await requester.tap("#youtube-search");
    await requester.wait("document.querySelectorAll('#youtube-results button').length === 10");
    await chooseCopy(requester, "up_to_360p");
    await requester.tap("#youtube-results li:last-child button");
    await requester.wait(failed);
    // DWF01: the toast stays within the viewport while scrolling results.
    assert(await requester.js(visible("#notice")), "last-result failure is visible without scrolling");
    assert(await requester.js(visible("#pause")), "guest can still reach Pause");
    assert(await requester.js("!document.body.textContent.includes('private fixture diagnostic')"),
        "tool diagnostics stay in server logs");
    assert(await observer.js(`!${toastText}.includes('Download failed')`), "failure stays private");
    await showCard(requester, "line");
    await requester.call("Page.reload", {});
    await requester.wait(`${live} && ${failed}`);
    assert.equal(await requester.js("document.querySelector('#notice-action').textContent"), "Details");
    await requester.tap("#notice-action");
    await requester.wait("document.querySelector('#download-details').open");
    assert.match(await requester.js("document.querySelector('#download-description').textContent"), /failure0001.*Up to 360p.*Creator captions/);
    await requester.tap("#retry-download");
    await requester.wait(downloaded);
    assert((await readdir(library)).includes("Acquired song [failure0001 360p cc].mp4"));

    await search(hostRequester, "https://youtu.be/failure0002");
    await hostRequester.wait("!document.querySelector('#download-submit').disabled && !document.querySelector('#download-form').hidden");
    await hostRequester.tap("#download-submit");
    await hostRequester.wait(`${toastText} === 'Downloading · In queue'`);
    await showCard(hostRequester, "line");
    await hostRequester.wait("!document.querySelector('#download-jobs').hidden && document.querySelector('#download-jobs button')?.textContent === 'Cancel'");
    assert.equal(await requester.js("document.querySelector('#download-jobs').getClientRects().length"), 0,
        "download jobs are host-only");
    await writeFile(join(workspace, "fail-host"), "");
    await hostRequester.wait(failed);
    assert(await hostRequester.js(visible("#notice")), "host sees failure while viewing Queue");
    assert(await hostRequester.js(visible("#pause")), "host can still reach Pause from Queue");
    assert(await requester.js("!document.querySelector('#download-description').textContent.includes('failure0002')"),
        "another requester does not see the host's job");
    await search(hostRequester, "https://youtube.com/nothing");
    await hostRequester.wait("!document.querySelector('#download-submit').disabled && !document.querySelector('#download-form').hidden");
    await hostRequester.tap("#download-submit");
    await hostRequester.wait(`${toastText} === 'Enter a valid YouTube video link.'`);
    await hostRequester.tap("#notice-action");
    assert(await hostRequester.js("document.querySelector('#retry-download').hidden"),
        "invalid links need correction before resubmission");
    console.log("PASS private download failure, reload, retry, host jobs and invalid links");
}

// DWF04: a success is shown once and stays seen across reconnect and reload in the same tab.
// A failure stays until closed; once closed it is not shown again, and the next outcome is.
async function checkDownloadDismissal(open, guest, host) {
    async function submit(client, video) {
        await search(client, `https://youtu.be/${video}`);
        await client.wait("!document.querySelector('#download-submit').disabled && !document.querySelector('#download-form').hidden");
        await client.tap("#download-submit");
    }

    async function success(client, video) {
        await client.wait(downloaded);
        await until(async () => (await readdir(library)).includes(`Acquired song [${video}].mp4`), video);
        assert.equal(await client.js("document.querySelector('#notice-action').textContent"), "Queue", "success offers Queue");
        assert.equal(await client.js("document.querySelector('#notice-close').hidden"), true, "success closes by itself");
    }

    for (const [origin, first, second] of [
        [guest, "dismiss0001", "dismiss0002"],
        [host, "dismiss0003", "dismiss0004"],
    ]) {
        const client = await open(origin + "/");
        await client.viewport(320, 568);
        await client.wait(live);
        await submit(client, first);
        await success(client, first);
        await client.wait("document.querySelector('#notice').hidden", "success closes by itself", 7000);
        if (origin === guest) {
            const otherTab = await client.openTab(origin + "/");
            await otherTab.wait(live);
            await success(otherTab, first);
        }
        closedSockets.delete(client.sessionId);
        await client.js("window.dispatchEvent(new Event('online'))");
        await until(() => closedSockets.has(client.sessionId), "download requester reconnects");
        await client.wait(live);
        assert.equal(await client.js(`${toastText}.startsWith('Download added')`) && await client.js(toastShown), false,
            "a seen success is not shown again after reconnect");
        await client.call("Page.reload", {});
        await client.wait(live);
        await new Promise(resolve => setTimeout(resolve, 500));
        assert.equal(await client.js(`${toastShown} && ${toastText}.startsWith('Download added')`), false,
            "a seen success is not shown again after reload");
        await submit(client, second);
        await success(client, second);
        await submit(client, "failure0002");
        await client.wait(`${failed} && ${toastText} === 'Download failed.'`);
        assert.equal(await client.js("document.querySelector('#notice-close').hidden"), false, "a failure can be closed");
        await client.tap("#notice-action");
        await client.wait("document.querySelector('#download-details').open && !document.querySelector('#retry-download').hidden");
        await closeSheet(client, "download-details");
        await client.tap("#notice-close");
        await client.call("Page.reload", {});
        await client.wait(live);
        await new Promise(resolve => setTimeout(resolve, 500));
        assert.equal(await client.js(failed), false, "a closed failure is not shown again after reload");
    }
    console.log("PASS guest and host download outcomes shown once, reconnect, reload and closed failures");
}

async function checkQueueClear(guest, host) {
    const count = number => `document.querySelectorAll('#queue-entries li').length === ${number}`;
    const dialogOpen = "document.querySelector('#clear-queue-dialog').open";
    for (const client of [guest, host]) {
        await showCard(client, "line");
        await client.wait(`${count(0)} && document.querySelector('#clear-queue').disabled`);
    }
    await guest.tap("#pause");
    await guest.wait(paused);
    await add(guest, "First");
    for (const client of [guest, host]) {
        await showCard(client, "line");
        await client.wait(`${count(1)} && !document.querySelector('#clear-queue').disabled`);
    }
    await host.tap("#clear-queue");
    await host.wait(dialogOpen);
    await closeSheet(host, "clear-queue-dialog");
    await host.wait(count(1), "closing the dialog keeps the queue");

    await host.tap("#clear-queue");
    await host.wait(dialogOpen);
    await add(guest, "Third");
    await host.wait(`${count(2)} && !(${dialogOpen})`, "a changed queue cancels the confirmation");
    await host.wait("document.querySelector('#notice-text').textContent === 'The queue changed. Review it before clearing.'");
    await showCard(guest, "line");
    await guest.tap("#clear-queue");
    await guest.wait(dialogOpen);
    await guest.tap("#confirm-clear-queue");
    for (const client of [guest, host]) {
        await client.wait(`${count(0)} && document.querySelector('#clear-queue').disabled &&
            !document.querySelector('#queue-empty').hidden`);
        assert.equal(await client.js("document.querySelector('#current-title').textContent"), "Second");
        assert(await client.js(paused), "playback stays paused");
    }
    console.log("PASS confirmed queue clear by a guest, cancellation, changes during confirmation, preserved playback");
}

async function checkLibraryRename(guest, host) {
    const third = '#songs button[aria-label="Rename Third"]';
    await search(host, "");
    await search(guest, "");
    await host.wait(`Boolean(document.querySelector('${third}'))`);
    await guest.wait("document.querySelectorAll('#songs li').length === 3");
    assert.equal(await guest.js("document.querySelector('#songs button[aria-label^=Rename], #songs button[aria-label^=Delete]')"), null);
    await writeFile(join(library, "Third.en-US.srt"), "captions");

    const renameSong = async (song, title) => {
        await host.tap(`#songs button[aria-label="Rename ${song}"]`);
        await host.wait("document.querySelector('#rename-song-dialog').open");
        await host.fill("#rename-song-title", title);
        await host.tap("#save-song-title");
    };
    await renameSong("Second", "Currently paused");
    await host.wait("document.querySelector('#notice-text').textContent.includes('playing or queued')");
    await renameSong("Third", "First");
    await host.wait("document.querySelector('#notice-text').textContent.includes('already in use')");
    assert.equal(await readFile(join(library, "Third.en-US.srt"), "utf8"), "captions");

    await renameSong("Third", "新しい歌");
    for (const client of [host, guest]) {
        await client.wait(`document.querySelector('#songs button[aria-label="Add 新しい歌"]') &&
            !document.querySelector('#songs button[aria-label="Add Third"]')`);
    }
    assert.equal(await readFile(join(library, "新しい歌.en-US.srt"), "utf8"), "captions");
    assert(!(await readdir(library)).includes("Third.mp4"));
    assert(!(await readdir(library)).includes("Third.en-US.srt"));
    await add(guest, "新しい歌");
    await waitQueue(guest, ["新しい歌"]);
    console.log("PASS host library rename, active and collision rejections, subtitle rename and guest catalog refresh");
}

async function checkLibraryDelete(guest, host) {
    await search(guest, "");
    await search(host, "");
    await copyFile(join(library, "First.mp4"), join(library, "Delete me.mp4"));
    await writeFile(join(library, "Delete me.en.srt"), "captions");
    await host.tap("#rescan");
    await guest.wait(`document.querySelector('#songs button[aria-label="Add Delete me"]')`);
    await host.wait(`document.querySelector('#songs button[aria-label="Delete Delete me"]')`);
    async function openDelete(title) {
        await host.tap(`#songs button[aria-label="Delete ${title}"]`);
        await host.wait("document.querySelector('#delete-song-dialog').open");
        assert(await host.js("document.activeElement.id !== 'confirm-delete-song'"), "Delete is not preselected");
    }

    await openDelete("Delete me");
    assert.equal(await host.js("document.querySelector('#delete-song-target').textContent"), "Delete me.mp4");
    await closeSheet(host, "delete-song-dialog");
    assert.equal(await readFile(join(library, "Delete me.en.srt"), "utf8"), "captions");

    for (const title of ["Second", "新しい歌"]) {
        await openDelete(title);
        await host.tap("#confirm-delete-song");
        await host.wait("document.querySelector('#notice-text').textContent.includes('playing or queued')");
    }

    await openDelete("Delete me");
    await host.tap("#confirm-delete-song");
    for (const client of [host, guest]) {
        await client.wait(`!document.querySelector('#songs button[aria-label="Add Delete me"]') &&
            document.querySelector('#songs button[aria-label="Add Second"]') &&
            document.querySelector('#current-title').textContent === 'Second'`);
        await waitQueue(client, ["新しい歌"]);
    }
    const files = await readdir(library);
    assert(!files.includes("Delete me.mp4") && !files.includes("Delete me.en.srt"));
    assert(!files.some(name => name.startsWith(".karaoke-delete-")));
    console.log("PASS host library deletion, confirmation, queued song protection and guest catalog refresh");
}

async function checkHostLibraryLayout(host) {
    const title = "長い曲名".repeat(16);
    await copyFile(join(library, "First.mp4"), join(library, title + ".mp4"));
    await search(host, "");
    await host.tap("#rescan");
    const addSong = `#songs button[aria-label="Add ${title}"]`;
    await host.wait(`Boolean(document.querySelector('${addSong}'))`);

    for (const width of [320, 430, 1366]) {
        await host.viewport(width, 844);
        const layout = await host.js(`(() => {
            const row = document.querySelector('${addSong}').closest('li');
            const bounds = row.getBoundingClientRect();
            const buttons = [...row.querySelectorAll('button')];
            return {
                labels: buttons.map(button => button.textContent).sort(),
                titleWidth: row.querySelector('.row-text').getBoundingClientRect().width,
                fits: buttons.every(button => {
                    const rect = button.getBoundingClientRect();
                    return rect.left >= bounds.left && rect.right <= bounds.right && rect.height >= 44;
                }),
                page: document.documentElement.scrollWidth <= innerWidth,
            };
        })()`);
        assert.deepEqual(layout.labels, ["+ Add", "Delete", "Rename"]);
        // HOSTUI03's side-by-side or stacked rule went with the desktop layout (D22). The title is
        // narrow beside three actions on small phones, so only its presence is checked.
        assert(layout.titleWidth > 0, `host Library title shows at ${width}px`);
        assert(layout.fits && layout.page, `host Library actions fit at ${width}px`);
    }
    await host.viewport(320, 568);
    console.log("PASS host Library titles and actions at phone and desktop widths");
}

async function checkPlayerSummary(guest) {
    const longTitle = "長い曲名".repeat(16);
    await guest.wait(paused);
    assert.equal(await guest.js("document.querySelector('#now-playing-label').textContent"), "Paused");
    await add(guest, longTitle);
    await waitQueue(guest, ["新しい歌", longTitle]);
    await skip(guest);
    await guest.wait("document.querySelector('#current-title').textContent === '新しい歌'");
    await skip(guest);
    await guest.wait(`document.querySelector('#current-title').textContent === '${longTitle}'`);
    assert(await guest.js(`(() => {
        const title = document.querySelector('#current-title');
        const buttons = document.querySelector('#skip').getBoundingClientRect();
        return title.scrollWidth > title.clientWidth && getComputedStyle(title).textOverflow === 'ellipsis' &&
            title.getAnimations().length === 0 && buttons.right <= innerWidth;
    })()`), "a long current title stays still, truncates and leaves Skip reachable");
    await showCard(guest, "line");
    await guest.wait(ticket("line-ticket", "On the mic · Maya", longTitle).replace("On the mic · Maya", "Your turn"));
    await guest.tap("#line-ticket");
    await guest.wait("document.querySelector('#player-toggle').getAttribute('aria-expanded') === 'true'");
    await showCard(guest, "find");
    console.log("PASS player summary, long titles and the singer's own ticket");
}

let sockets;
try {
    await mkdir(library);
    execFileSync("ffmpeg", ["-v", "error", "-f", "lavfi", "-i", "color=size=96x64:rate=10",
        "-f", "lavfi", "-i", "anullsrc", "-t", "600", "-c:v", "mpeg4", "-c:a", "aac", join(library, "First.mp4")]);
    await writeFile(join(library, "First.srt"), "1\n00:00:00,000 --> 00:09:00,000\nFixture lyrics\n");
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
    assert.equal((await fetch(hostBind + "/preview")).status, 404, "preview is guest-only");
    const guest = await fetch(guestBind);
    assert.equal(guest.status, 200);
    const guestPage = await guest.text();
    assert.match(guestPage, /id="foreground"/, "the QR destination serves the layered page");
    assert.equal(guestPage, await preview.text(), "the root and preview URL serve the same guest layout");

    const openPage = browser(start(chromium, [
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
    const bookmark = await open(hostBind + "/admin-preview#pending-queue");
    await bookmark.wait(live);
    assert.equal(await bookmark.js("location.pathname + location.hash"), "/#pending-queue");
    assert.equal(await host.js("document.querySelector('#local-tv-link').getAttribute('href')"), "/tv");
    assert.equal(await host.js("document.body.dataset.role"), "host");
    assert.equal(await host.js("document.querySelector('#rescan').hidden"), false);
    assert.equal(await alex.js("document.querySelector('#local-tv-link')"), null);
    assert.equal(await alex.js(`Array.from(document.querySelectorAll('[data-host]'))
        .filter(element => element.getClientRects().length).length`), 0, "host components are hidden for guests");

    await alex.viewport(320, 568);
    await alex.wait("document.querySelectorAll('#songs .row').length === 3");
    await host.viewport(390, 844);
    await maya.viewport(390, 844);
    await checkCard(alex);
    assert.equal(await alex.js("document.querySelector('#find-ticket')"), null, "Songs has no ticket");
    await alex.wait(ticket("line-ticket", "On the mic", "Room is quiet"));
    await checkPressFeedback(alex);
    await alex.tap("#search");
    await alex.viewport(320, 360);
    assert(await alex.js(`document.activeElement.id === 'search' &&
        document.querySelector('nav').getBoundingClientRect().bottom <= innerHeight`),
    "search keeps focus with a shorter viewport");
    await alex.viewport(320, 568);

    for (let index = 0; index < 30; index++) {
        await copyFile(join(library, "First.mp4"), join(library, `Filler ${index}.mp4`));
    }
    await search(host, "");
    await host.tap("#rescan");
    await alex.wait("document.querySelector('#library-count').textContent === '33 songs'");
    await checkNativeScrolling(alex);
    for (let index = 0; index < 30; index++) await rm(join(library, `Filler ${index}.mp4`));
    await search(host, "");
    await host.tap("#rescan");
    await alex.wait("document.querySelectorAll('#songs .row').length === 3");
    await checkOfflineYoutube(alex);

    await rename(alex, "Alex");
    await rename(maya, "Maya");
    await checkPictures(alex, maya);
    await add(alex, "First");
    await alex.wait("!document.querySelector('#pause').disabled");
    await search(alex, "");
    await alex.wait(ticket("line-ticket", "Your turn", "First"));
    await add(maya, "Second");
    await waitQueue(maya, ["Second"]);
    await search(maya, "");
    await showCard(maya, "line");
    await maya.wait(ticket("line-ticket", "Your next song", "Second"));
    assert.equal(await maya.js("document.querySelector('#line-ticket .stamp b').textContent"), "Next");
    assert.equal(await maya.js("document.querySelector('#queue-entries small.mine').textContent"), "You");
    await add(alex, "Third");
    await search(alex, "");
    await alex.wait("document.querySelectorAll('#songs .row').length === 3");

    await checkUiMotion(alex, host, maya);
    await checkUiPolish(alex, maya, host);
    await checkPitchTempo(alex, maya, host);
    await checkSeekAndLoop(alex, maya, host);
    await checkVideoTiming(alex, maya, host);
    await checkQueueDrag(host, alex, maya);

    // Pausing keeps the guest on the screen they were using.
    await showCard(alex, "find");
    await alex.tap("#pause");
    assert(await alex.js("!document.querySelector('#find').hidden"));
    await maya.wait(paused);
    await alex.tap("#pause");
    await maya.wait(resumed);
    await maya.tap("#pause");
    await alex.wait(paused);

    await checkUndoSkip(alex, maya);
    await alex.tap("#pause");
    await maya.wait(paused);

    // Skip acts on the first press.
    await skip(alex);
    for (const client of [alex, maya]) {
        await client.wait("document.querySelector('#current-title').textContent === 'Second'");
        await waitQueue(client, ["Third"]);
    }
    assert.equal(await alex.js("document.querySelector('dialog[open]')"), null);
    closedSockets.delete(alex.sessionId);
    await alex.js("window.dispatchEvent(new Event('online'))");
    await until(() => closedSockets.has(alex.sessionId), "the guest reconnects its WebSocket");
    await alex.wait(`${live} && document.querySelector('#profile-name').textContent === 'Alex'`);
    assert.equal(await alex.js("document.querySelector('#current-title').textContent"), "Second");
    await waitQueue(alex, ["Third"]);
    await skip(alex);
    await maya.wait("document.querySelector('#current-title').textContent === 'Third'");
    await alex.wait("document.querySelector('#current-title').textContent === 'Third'");
    await skip(alex);
    await maya.wait(`document.querySelector('#skip').disabled && document.querySelector('#pause').disabled &&
        document.querySelector('#now-playing-label').textContent === 'Room is quiet'`);
    await showControls(maya, 0);
    await maya.wait("!document.querySelector('#player-idle').hidden && document.querySelector('#playback-group').hidden");
    await maya.tap("#player-idle [data-go]");
    await maya.wait("document.querySelector('#player-toggle').getAttribute('aria-expanded') === 'false'");

    await writeFile(blocked, "");
    await add(alex, "First");
    await until(async () => !(await readdir(workspace)).includes("block-load"), "fixture player holds the first load");
    await alex.wait(`document.querySelector('#now-playing-label').textContent === 'Loading' &&
        !document.querySelector('#skip').disabled`);
    assert.equal(await alex.js("document.querySelector('#pause').disabled"), true);
    await add(alex, "Second");
    await waitQueue(alex, ["Second"]);
    await skip(alex);
    await maya.wait("document.querySelector('#current-title').textContent === 'Second' && !document.querySelector('#pause').disabled");

    await checkToast(maya, "Third");
    await showCard(maya, "line");
    await waitQueue(maya, ["Third", "Third", "Third"]);
    for (let left = 2; left >= 0; left--) {
        await removeEntry(maya, "Third");
        await waitQueue(maya, Array(left).fill("Third"));
    }
    await checkQueueClear(maya, host);
    await checkLibraryRename(maya, host);
    await checkLibraryDelete(maya, host);
    await checkHostLibraryLayout(host);
    await checkPlayerSummary(maya);
    const savedSong = await maya.js("document.querySelector('#current-title').textContent");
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
        await maya.wait(live);
        await add(maya, savedSong);
        await showControls(maya, 2);
    });
    await server.stop();
    await checkDownloads(open, guestBind, env);
    assert.deepEqual(errors, []);
    assert.deepEqual(remoteRequests, []);
    console.log("PASS layered guest and host page in Chromium, offline assets and both download paths");
} finally {
    sockets?.forEach(socket => socket.close());
    await stopAll();
    await rm(workspace, { force: true, recursive: true, maxRetries: 3, retryDelay: 50 });
}
