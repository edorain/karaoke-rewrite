// LAY02 and LAY03: the card over Now Playing, its gestures, control pages and native list scrolling.
import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import { showCard } from "./guest-page.mjs";

const revealed = "document.querySelector('#player-toggle').getAttribute('aria-expanded') === 'true'";
const cardTop = "document.querySelector('#foreground').getBoundingClientRect().top";
const still = "!document.querySelector('#foreground').getAnimations().length";
const open = `${revealed} && ${still} && document.querySelector('#foreground-content').inert &&
    !document.querySelector('#player-controls').inert && !document.querySelector('#player-pages').inert`;
const closed = `!(${revealed}) && ${still} && !document.querySelector('#foreground-content').inert &&
    document.querySelector('#player-controls').inert && document.querySelector('#player-pages').inert`;
const selected = index => `document.querySelector('#control-tab-${index}').getAttribute('aria-selected') === 'true' &&
    document.querySelectorAll('[role=tab][aria-selected=true]').length === 1 &&
    Math.abs(document.querySelector('#player-controls').scrollLeft -
        ${index} * document.querySelector('#player-controls').clientWidth) < 2`;

export async function checkCard(client) {
    await client.viewport(390, 844);
    await client.wait(closed, "the card covers Now Playing on load");
    assert.equal(await client.js("document.querySelector('[role=tab][aria-selected=true]').textContent"), "Sound",
        "Sound is the default page");
    assert.equal(await client.js("document.querySelector('#now-playing-label').textContent"), "Room is quiet");
    const rest = await client.js(cardTop);

    await client.tap("#player-toggle");
    await client.wait(open, "tapping the summary reveals the controls");
    assert(await client.js(`${cardTop} > innerHeight * .7`), "the card moves to the bottom");
    await client.wait(selected(1), "Sound is showing");
    assert.equal(await client.js("document.activeElement.id"), "player-toggle");
    await client.press("Escape");
    await client.wait(closed, "Escape returns");

    await client.tap("#foreground-handle");
    await client.wait(open, "tapping the grip reveals");
    assert.equal(await client.js("document.querySelector('#foreground-handle').getAttribute('aria-label')"),
        "Return to Songs and Queue");
    await client.tap("#foreground-handle");
    await client.wait(closed, "the grip returns");

    await client.js("document.querySelector('#search').focus()");
    await client.js("document.querySelector('#player-toggle').click()");
    await client.wait(open);
    assert.equal(await client.js("document.activeElement.id"), "control-tab-1", "focus leaves the inert card");
    for (const [key, index] of [["ArrowRight", 2], ["ArrowLeft", 1], ["Home", 0], ["End", 2], ["ArrowLeft", 1]]) {
        await client.press(key);
        await client.wait(selected(index), `${key} selects page ${index}`);
        assert.equal(await client.js("document.activeElement.id"), `control-tab-${index}`);
    }
    await client.press("ArrowUp");
    await client.wait(closed, "ArrowUp returns");
    assert.equal(await client.js("document.activeElement.id"), "player-toggle");

    for (const [index, name] of [[0, "Playback"], [2, "Lyrics"], [1, "Sound"]]) {
        if (!await client.js(revealed)) await client.tap("#player-toggle");
        await client.wait(open);
        await client.tap(`#control-tab-${index}`);
        await client.wait(selected(index), `the ${name} tab`);
    }

    // The third navigation button tucks the card down; Songs or Queue bring it back.
    const current = "Array.from(document.querySelectorAll('nav [aria-current]'), button => button.dataset.go).join()";
    for (const screen of ["line", "find"]) {
        await showCard(client, screen);
        await client.tap('nav [data-go="sing"]');
        await client.wait(open, "Playing reveals the controls");
        assert.equal(await client.js(current), "sing");
        await client.tap('nav [data-go="sing"]');
        await client.wait(open, "a second press keeps them open");
        await client.tap(`nav [data-go="${screen}"]`);
        await client.wait(closed, "the page button brings the card back");
        assert.equal(await client.js(current), screen);
    }
    await client.tap("#player-toggle");
    await client.wait(open);
    assert.equal(await client.js(current), "sing", "the button lights up however the player was opened");
    await client.press("Escape");
    await client.wait(closed);
    assert.equal(await client.js(current), "find");

    // Touch: a drag on the grip, then swipes and vertical drags on the fixed stage.
    await client.tap('nav [data-go="sing"]');
    await client.wait(open);
    const grip = await client.point("#foreground-handle");
    await client.swipe(grip, 0, -300);
    await client.wait(closed, "dragging the grip up returns");
    await client.swipe(await client.point("#foreground-handle"), 0, 300);
    await client.wait(open, "dragging the grip down reveals");
    const openTop = await client.js(cardTop);
    const stage = { x: 200, y: 500 };
    await client.swipe(stage, -160, 0);
    await client.wait(selected(2), "swipe left changes page");
    await client.swipe(stage, 160, 0);
    await client.wait(selected(1), "swipe right changes page");
    for (const dy of [-250, 250]) {
        await client.swipe(stage, 0, dy);
        await client.wait(still);
        assert.equal(await client.js(cardTop), openTop, "a vertical drag on Now Playing leaves the card");
        await client.call("Input.dispatchMouseEvent", { type: "mouseWheel", ...stage, deltaX: 0, deltaY: dy });
        await client.wait(still);
        assert.equal(await client.js(cardTop), openTop, "a wheel on Now Playing leaves the card");
    }
    await client.tap("#foreground-handle");
    await client.wait(closed);
    assert.equal(await client.js(cardTop), rest);

    // The mouse drags the card too.
    await client.drag(await client.point("#foreground-handle"), 0, 300);
    await client.wait(open, "a mouse drag reveals");
    await client.drag(await client.point("#foreground-handle"), 0, -300);
    await client.wait(closed, "a mouse drag returns");

    for (const [width, height] of [[320, 568], [390, 844], [844, 390], [1366, 900]]) {
        await client.viewport(width, height);
        for (const screen of ["line", "find"]) {
            await showCard(client, screen);
            await client.wait(closed);
            assert(await client.js(`document.documentElement.scrollWidth <= innerWidth &&
                ['.brand', '#profile', 'nav', '#player-toggle'].every(selector => {
                    const rect = document.querySelector(selector).getBoundingClientRect();
                    return rect.width > 0 && rect.left >= 0 && rect.right <= innerWidth &&
                        rect.top >= 0 && rect.bottom <= innerHeight;
                })`), `${screen} fits ${width} × ${height}`);
            assert(await client.js(`(() => {
                const bar = document.querySelector('nav').getBoundingClientRect();
                return [...document.querySelectorAll('nav button')].every(button => {
                    const rect = button.getBoundingClientRect();
                    return rect.left >= bar.left && rect.right <= bar.right && rect.height >= 44 &&
                        button.scrollWidth <= button.clientWidth;
                });
            })()`), `the navigation buttons fit inside the bar at ${width} × ${height}`);
        }
        await client.tap("#player-toggle");
        await client.wait(open);
        assert(await client.js(`(() => {
            const panel = document.querySelector('#control-panel-1');
            return document.documentElement.scrollWidth <= innerWidth && panel.scrollWidth <= panel.clientWidth + 1;
        })()`), `controls fit ${width} × ${height}`);
        if (width === 844) {
            assert(await client.js(`(() => {
                const nav = document.querySelector('nav').getBoundingClientRect();
                return nav.height > nav.width && nav.right <= innerWidth && nav.left > innerWidth / 2;
            })()`), "landscape navigation is a right-hand rail");
        }
        await client.tap("#foreground-handle");
        await client.wait(closed);
    }
    await client.viewport(320, 568);
    console.log("PASS card reveal and return by tap, key, touch and mouse, control pages, focus and layout");
}

export async function checkNativeScrolling(client) {
    const scrollTop = "document.querySelector('#foreground-content').scrollTop";
    await client.viewport(390, 844);
    await showCard(client, "find");
    await client.fill("#search", "");
    await client.wait("document.querySelectorAll('#songs .row').length >= 30");
    await client.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
    await client.js(`{
        document.querySelector('#foreground-content').scrollTop = 0;
    }`);
    await client.wait(`document.querySelector('#foreground-content').style.touchAction === 'pan-down'`);
    const rest = await client.js(cardTop);
    const gesture = yDistance => client.call("Input.synthesizeScrollGesture", {
        x: 190, y: 500, yDistance, xDistance: 0, speed: 1500, preventFling: false, gestureSourceType: "touch",
    });
    const settle = async () => {
        let previous;
        let current = await client.js(scrollTop);
        do {
            previous = current;
            await delay(100);
            current = await client.js(scrollTop);
        } while (current !== previous);
        return current;
    };

    await gesture(-200);
    const scrolled = await settle();
    assert(scrolled > 210, `a flick carries on with momentum past the finger's 200px, got ${scrolled}`);
    assert.equal(await client.js(cardTop), rest, "scrolling the list leaves the card");
    assert(!await client.js(revealed));

    await gesture(100);
    const back = await settle();
    assert(back < scrolled, "the list scrolls back natively");
    assert.equal(await client.js(cardTop), rest, "a pull from mid-list leaves the card");

    await client.js("document.querySelector('#foreground-content').scrollTop = 0");
    await client.wait(`document.querySelector('#foreground-content').style.touchAction === 'pan-down'`);
    await client.swipe({ x: 190, y: 330 }, 0, 320);
    await client.wait(open, "a pull from the top of the list reveals Now Playing");
    await client.tap("#foreground-handle");
    await client.wait(closed);

    await client.js("{ const list = document.querySelector('#foreground-content'); list.scrollTop = list.scrollHeight; }");
    assert(await client.js(`document.querySelector('#songs .row:last-child').getBoundingClientRect().bottom <=
        document.querySelector('nav').getBoundingClientRect().top`), "the last result clears the navigation bar");
    await client.js("document.querySelector('#foreground-content').scrollTop = 0");
    await client.call("Emulation.setTouchEmulationEnabled", { enabled: false });
    await client.viewport(320, 568);
    console.log("PASS native list scrolling with momentum, pull from the top to reveal, last row reachable");
}
