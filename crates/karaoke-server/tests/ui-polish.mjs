// Contrast, what fits on a small phone, the Sound and Lyrics pages and keyboard focus in the queue.
import assert from "node:assert/strict";
import { add, showCard, showControls, waitQueue, editEntry, whilePaused } from "./guest-page.mjs";

const contrast = `(() => {
    const button = document.querySelector('#pause');
    const luminance = color => color.match(/[\\d.]+/g).slice(0, 3)
        .map(value => value / 255)
        .map(value => value <= .04045 ? value / 12.92 : ((value + .055) / 1.055) ** 2.4)
        .reduce((sum, value, i) => sum + value * [.2126, .7152, .0722][i], 0);
    const style = getComputedStyle(button);
    const a = luminance(style.color), b = luminance(style.backgroundColor);
    return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
})()`;

const firstRowVisible = `(() => {
    const row = document.querySelector('#queue-entries li').getBoundingClientRect();
    const nav = document.querySelector('nav').getBoundingClientRect();
    const beside = nav.left >= row.right;
    return row.top >= 0 && row.bottom <= (beside ? innerHeight : nav.top);
})()`;

async function checkLyrics(alex, host) {
    for (const client of [alex, host]) await showControls(client, 2);
    for (const client of [alex, host]) {
        await client.wait("!document.querySelector('#subtitles').hidden && document.querySelector('#subtitles').options.length === 2");
    }
    const track = await alex.js("document.querySelector('#subtitles').options[1].value");
    await alex.choose("#subtitles", track);
    const offset = async value => {
        for (const client of [alex, host]) {
            await client.wait(`!document.querySelector('#lyric-timing-control').hidden &&
                !document.querySelector('#lyric-later').disabled &&
                document.querySelector('#lyric-offset').textContent === '${value}'`);
        }
    };
    await offset("0 ms");
    await alex.tap("#lyric-later-second");
    await offset("1 s later");
    await host.tap("#lyric-earlier");
    await offset("950 ms later");
    await alex.tap("#lyric-earlier-second");
    await offset("50 ms earlier");
    await host.tap("#lyric-later");
    await offset("0 ms");
    await alex.tap("#lyric-later");
    await offset("50 ms later");
    await host.tap("#lyric-reset");
    await offset("0 ms");
    await alex.tap("#open-find-lyrics");
    await alex.wait("document.querySelector('#lyrics-dialog').open && document.querySelector('#lyric-query').value === 'First'");
    await alex.tap("#lyrics-dialog .close");
    await alex.wait("!document.querySelector('#lyrics-dialog').open");
}

async function checkNormalization(alex, host) {
    await showControls(host, 1);
    await showControls(alex, 1);
    assert.equal(await alex.js("document.querySelector('#normalization-control').getClientRects().length"), 0,
        "loudness controls are host-only");
    await host.wait("!document.querySelector('#normalization-advanced').hidden");
    await host.tap("#normalization-advanced > summary");
    await host.wait("document.querySelector('#normalization-advanced').open");
    const rows = await host.js(`Array.from(document.querySelectorAll('.normalization-parameter'), row => {
        const [heading, minus, slider, plus] = [...row.children].map(child => child.getBoundingClientRect());
        return heading.bottom <= slider.top + 1 && minus.right <= slider.left && slider.right <= plus.left &&
            minus.width >= 44 && plus.height >= 44 && plus.right <= innerWidth;
    })`);
    assert.equal(rows.length, 6);
    assert(rows.every(Boolean), "name and value sit above each − slider + row");
    await host.wait("!document.querySelector('#normalization-reset').disabled");
    const value = "document.querySelector('.normalization-parameter output').textContent";
    const original = await host.js(value);
    await host.tap(".normalization-parameter button:last-child");
    await host.wait(`${value} !== '${original}'`);
    await host.tap("#normalization-reset");
    await host.wait(`${value} === '${original}'`);
    await host.tap("#normalization-advanced > summary");
}

export async function checkUiPolish(alex, maya, host) {
    for (const client of [alex, maya, host]) await showCard(client, "line");
    for (const client of [alex, host]) {
        assert(await client.js(contrast) >= 4.5, "enabled Pause contrast");
        await client.call("Input.dispatchMouseEvent", { type: "mouseMoved", ...await client.point("#pause") });
        assert(await client.js(contrast) >= 4.5, "hovered Pause contrast");
        await client.tap("#pause");
        await client.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
        assert(await client.js(contrast) >= 4.5, "enabled Resume contrast");
        await client.tap("#pause");
        await client.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Pause'");
    }

    await waitQueue(alex, ["Second", "Third"]);
    // UI06's no-scroll rule for small screens went with the old layout (D22): here the row only
    // has to be reachable, and a common phone shows it straight away.
    await alex.js("document.querySelector('#queue-entries li').scrollIntoView({ block: 'center' })");
    assert(await alex.js(firstRowVisible), "the first pending row scrolls clear of the navigation at 320 × 568");
    await alex.viewport(390, 844);
    await alex.js("document.querySelector('#foreground-content').scrollTop = 0");
    await alex.wait(firstRowVisible, "the first pending row is visible at 390 × 844");
    await alex.viewport(320, 568);

    await checkLyrics(alex, host);
    await checkNormalization(alex, host);

    for (const client of [alex, host]) await showCard(client, "line");
    await whilePaused(host, () => checkQueueFocus(alex, host));
    console.log("PASS Pause contrast, small-screen queue, shared lyric timing, host loudness layout and queue focus");
}

// Keyboard activation and focus survive a local reorder, a remote one and a removal.
async function checkQueueFocus(alex, host) {
    const focusLabel = "document.activeElement?.getAttribute('aria-label')";
    await host.js(`document.querySelector('#queue-entries button[aria-label="Edit Second"]').focus()`);
    await host.press("Enter");
    await host.wait("document.querySelector('#entry-dialog').open");
    await host.tap("#entry-down");
    await waitQueue(host, ["Third", "Second"]);
    await host.wait(`${focusLabel} === 'Edit Second'`, "focus follows the moved entry");
    await editEntry(alex, "Second");
    await alex.tap("#entry-up");
    await waitQueue(host, ["Second", "Third"]);
    assert.equal(await host.js(focusLabel), "Edit Second", "focus follows a remote reorder");
    await editEntry(alex, "Second");
    await alex.tap("#entry-remove");
    await waitQueue(host, ["Third"]);
    assert.equal(await host.js(focusLabel), "Edit Third", "focus moves to the adjacent entry after removal");
    await add(alex, "Second");
    await showCard(alex, "line");
    await editEntry(alex, "Second");
    await alex.tap("#entry-up");
    await waitQueue(host, ["Second", "Third"]);
}
