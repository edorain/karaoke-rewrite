import assert from "node:assert/strict";

export async function checkUiMotion(guest, host) {
    const motion = (client, value) => client.call("Emulation.setEmulatedMedia", {
        features: [{ name: "prefers-reduced-motion", value }],
    });
    const page = async screen => {
        await guest.click(`.bottom-nav a[href="#${screen}"]`);
        await guest.wait(`!document.querySelector('#${screen}').hidden`);
    };
    const queueOrder = (client, titles) => client.wait(`Array.from(document.querySelectorAll('li[data-entry-id] .row-text'), row => row.firstChild.textContent).join('|') === '${titles}'`);
    for (const client of [guest, host]) {
        await queueOrder(client, "Second|Third");
        await motion(client, "no-preference");
        await client.js(`{
            const original = Element.prototype.animate;
            window.queueMotions = [];
            Element.prototype.animate = function (frames, options) {
                if (this.matches('li[data-entry-id]')) {
                    window.queueMotions.push({ title: this.querySelector('.row-text').firstChild.textContent, frames, options });
                }
                return original.call(this, frames, options);
            };
            window.restoreQueueMotion = () => { Element.prototype.animate = original; };
        }`);
        assert(await client.js("parseFloat(getComputedStyle(document.querySelector('#pause')).transitionDuration) > 0"),
            "transport buttons have a brief visual transition");
    }
    await page("library");
    assert.notEqual(await guest.js("getComputedStyle(document.querySelector('#library')).animationName"), "none");
    await page("queue");
    for (const client of [guest, host]) {
        await client.click("#playback-settings > summary");
        assert.notEqual(await client.js("getComputedStyle(document.querySelector('#pitch-tempo')).animationName"), "none",
            "opening playback settings animates their appearance");
        await client.click("#playback-settings > summary");
    }
    await host.click('#songs button[aria-label="Add Third"]');
    for (const client of [guest, host]) {
        await queueOrder(client, "Second|Third|Third");
        assert(await client.js("window.queueMotions.some(motion => motion.title === 'Third' && motion.frames[0].opacity === .5)"),
            "a newly confirmed queue entry fades into view");
    }
    await host.click('#queue li:last-child button[aria-label="Remove Third"]');
    for (const client of [guest, host]) {
        await queueOrder(client, "Second|Third");
        await client.wait("Array.from(document.querySelectorAll('li[data-entry-id]')).every(row => !row.getAnimations().length)");
        await client.js("window.queueMotions.length = 0");
    }
    await host.click('#queue button[aria-label="Move Second down"]');
    for (const client of [guest, host]) {
        await queueOrder(client, "Third|Second");
        assert.deepEqual(await client.js("window.queueMotions.map(motion => motion.title).sort()"), ["Second", "Third"],
            "both changed rows animate after the shared reorder");
    }

    for (const client of [guest, host]) {
        await motion(client, "reduce");
        await client.wait("Array.from(document.querySelectorAll('li[data-entry-id]')).every(row => !row.getAnimations().length)");
        await client.js("window.queueMotions.length = 0");
        assert.equal(await client.js("parseFloat(getComputedStyle(document.querySelector('#pause')).transitionDuration)"), 0);
    }
    await page("library");
    assert.equal(await guest.js("getComputedStyle(document.querySelector('#library')).animationName"), "none");
    await page("queue");
    for (const client of [guest, host]) {
        await client.click("#playback-settings > summary");
        assert.equal(await client.js("getComputedStyle(document.querySelector('#pitch-tempo')).animationName"), "none");
        await client.click("#playback-settings > summary");
    }
    await host.click('#queue button[aria-label="Move Second up"]');
    for (const client of [guest, host]) {
        await queueOrder(client, "Second|Third");
        assert.deepEqual(await client.js("window.queueMotions"), [], "reduced motion disables queue movement");
        await client.js("window.restoreQueueMotion()");
        await motion(client, "no-preference");
    }
    console.log("PASS page, playback setting and confirmed queue animations with reduced-motion support");
}
