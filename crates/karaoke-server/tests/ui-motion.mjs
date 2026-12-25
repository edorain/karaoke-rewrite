// UI07: brief motion, all of it disabled by reduced motion.
import assert from "node:assert/strict";
import { add, closeSheet, showCard, waitQueue, editEntry, whilePaused } from "./guest-page.mjs";

async function reorderChecks(guest, host, other) {
    const clients = [guest, host];
    const style = (selector, property) => `getComputedStyle(document.querySelector('${selector}')).${property}`;
    const order = async titles => {
        for (const client of clients) await waitQueue(client, titles);
    };
    const settled = "Array.from(document.querySelectorAll('#queue-entries li')).every(row => !row.getAnimations().length)";
    const move = async (title, button) => {
        await editEntry(host, title);
        await host.tap(button);
    };
    const sheetAnimation = async client => {
        await client.tap("#profile");
        await client.wait("document.querySelector('#session-sheet').open");
        const name = await client.js(style("#session-sheet", "animationName"));
        await closeSheet(client, "session-sheet");
        return name;
    };
    for (const client of clients) {
        await showCard(client, "line");
        await client.motion("no-preference");
        await client.js(`{
            const original = Element.prototype.animate;
            window.queueMotions = [];
            Element.prototype.animate = function (frames, options) {
                if (this.matches('li[data-entry-id]')) {
                    window.queueMotions.push({ title: this.querySelector('.row-text strong').textContent, frames });
                }
                return original.call(this, frames, options);
            };
            window.restoreQueueMotion = () => { Element.prototype.animate = original; };
        }`);
    }
    await order(["Second", "Third"]);
    for (const client of clients) {
        assert.equal(await sheetAnimation(client), "rise", "sheets rise into view");
        await client.tap("#player-toggle");
        assert(await client.js(`parseFloat(${style("#foreground", "transitionDuration")}) > 0`), "the card glides");
        await showCard(client, "line");
    }
    for (const client of clients) await client.js("window.queueMotions.length = 0");
    // A third participant adds, so both observers keep the queue on screen.
    await add(other, "Third");
    for (const client of clients) {
        await waitQueue(client, ["Second", "Third", "Third"]);
        assert(await client.js("window.queueMotions.some(motion => motion.title === 'Third' && motion.frames[0].opacity === .5)"),
            "a newly confirmed queue entry fades into view");
    }
    await host.tap("#queue-entries li:last-child button");
    await host.tap("#entry-remove");
    await order(["Second", "Third"]);
    for (const client of clients) {
        await client.wait(settled);
        await client.js("window.queueMotions.length = 0");
    }
    await move("Second", "#entry-down");
    await order(["Third", "Second"]);
    for (const client of clients) {
        assert.deepEqual(await client.js("window.queueMotions.map(motion => motion.title).sort()"), ["Second", "Third"],
            "both changed rows animate after the shared reorder");
    }

    for (const client of clients) {
        await client.motion("reduce");
        await client.wait(settled);
        await client.js("window.queueMotions.length = 0");
        assert.equal(await client.js(`parseFloat(${style("#foreground", "transitionDuration")})`), 0);
        assert.equal(await sheetAnimation(client), "none");
    }
    await move("Second", "#entry-up");
    await order(["Second", "Third"]);
    for (const client of clients) {
        assert.deepEqual(await client.js("window.queueMotions"), [], "reduced motion disables queue movement");
        await client.js("window.restoreQueueMotion()");
        await client.motion("no-preference");
    }
    console.log("PASS card, sheet and confirmed queue animations with reduced-motion support");
}

export async function checkUiMotion(guest, host, other) {
    await whilePaused(host, () => reorderChecks(guest, host, other));
}
