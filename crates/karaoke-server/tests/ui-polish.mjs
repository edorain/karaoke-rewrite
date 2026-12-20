import assert from "node:assert/strict";

export async function checkUiPolish(alex, maya, host) {
    await host.wait("!document.querySelector('#pause').disabled");
    await host.call("DOM.enable");
    await host.call("CSS.enable");
    const { root } = await host.call("DOM.getDocument");
    const { nodeId } = await host.call("DOM.querySelector", { nodeId: root.nodeId, selector: "#pause" });
    const contrast = `{
        const style = getComputedStyle(document.querySelector('#pause'));
        const luminance = color => color.match(/\\d+/g).slice(0, 3)
            .map(value => Number(value) / 255)
            .map(value => value <= .04045 ? value / 12.92 : ((value + .055) / 1.055) ** 2.4)
            .reduce((sum, value, index) => sum + value * [.2126, .7152, .0722][index], 0);
        const values = [luminance(style.color), luminance(style.backgroundColor)].sort((a,b) => b-a);
        (values[0] + .05) / (values[1] + .05);
    }`;
    for (const label of ["Pause", "Resume"]) {
        await host.wait(`document.querySelector('#pause').textContent === '${label}'`);
        for (const forcedPseudoClasses of [[], ["hover"]]) {
            await host.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses });
            assert(await host.js(contrast) >= 4.5, `${label} has readable contrast`);
        }
        await host.call("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] });
        await host.click("#pause");
    }

    for (const client of [alex, maya, host]) {
        await client.wait("!document.querySelector('#playback-settings').hidden && !document.querySelector('#subtitles').disabled");
        await client.click("#playback-settings > summary");
        assert(await client.js("document.querySelector('#subtitles').getBoundingClientRect().height >= 44"), "expanded settings expose subtitles");
    }
    await alex.js(`{
        const select = document.querySelector('#subtitles');
        select.value = select.options[1].value;
        select.dispatchEvent(new Event('change', { bubbles: true }));
    }`);
    for (const client of [alex, maya, host]) {
        await client.wait("!document.querySelector('#lyric-earlier').disabled");
        assert(await client.js("document.querySelector('#lyric-earlier').getBoundingClientRect().height >= 44"));
        await client.click("#playback-settings > summary");
        assert.equal(await client.js("document.querySelector('#pitch').getBoundingClientRect().height"), 0);
    }

    await host.call("Emulation.setDeviceMetricsOverride", { width: 840, height: 520, deviceScaleFactor: 1, mobile: false });
    await host.js("document.querySelector('#pending-queue').scrollIntoView()");
    assert(await host.js(`{
        const bounds = document.querySelector('.session-controls').getBoundingClientRect();
        innerHeight - bounds.bottom >= 250;
    }`), "short desktop viewport retains room for the queue");
    const compactHeight = await host.js("document.querySelector('.session-controls').offsetHeight");
    await host.click("#playback-settings > summary");
    await host.wait("!document.querySelector('#normalization-advanced').hidden");
    await host.click("#normalization-advanced > summary");
    assert(await host.js("document.querySelector('#normalization-parameters input').getBoundingClientRect().height > 0"));
    assert.equal(await host.js("document.querySelector('.session-controls').offsetHeight"), compactHeight,
        "expanded settings stay outside the sticky player");
    await host.click("#normalization-advanced > summary");
    await host.click("#playback-settings > summary");
    await host.call("Emulation.clearDeviceMetricsOverride");

    await alex.js("window.scrollTo(0, 0)");
    assert(await alex.js(`{
        const row = document.querySelector('#queue-entries li').getBoundingClientRect();
        const dock = document.querySelector('.dock').getBoundingClientRect();
        row.top < dock.top && row.bottom <= dock.top;
    }`), "first pending request is visible at 320 CSS pixels");

    await host.call("Page.bringToFront");
    await host.js("document.querySelector('#queue button[aria-label=\"Move Second down\"]').focus()");
    assert.equal(await host.js("document.activeElement.getAttribute('aria-label')"), "Move Second down");
    await host.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
    await host.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
    await host.wait("document.querySelector('#next-title').textContent === 'Third'");
    assert.equal(await host.js("document.activeElement.getAttribute('aria-label')"), "Move Second up");
    const tab = await host.openTab(await host.js("location.origin"));
    await tab.wait("!document.querySelector('#queue button[aria-label=\"Move Second up\"]')?.disabled && document.querySelector('#next-title').textContent === 'Third'");
    await tab.click('#queue button[aria-label="Move Second up"]');
    await host.wait("document.querySelector('#next-title').textContent === 'Second'");
    assert.equal(await host.js("document.activeElement.getAttribute('aria-label')"), "Move Second down");
    await host.js("document.querySelector('#queue button[aria-label=\"Remove Third\"]').focus()");
    await alex.click('#queue-entries button[aria-label="Remove Third"]');
    await host.wait("document.querySelectorAll('#queue li').length === 1");
    assert.equal(await host.js("document.activeElement.getAttribute('aria-label')"), "Remove Second");
    await alex.click('.bottom-nav a[href="#library"]');
    await alex.fill("#search", "Third");
    await alex.wait("document.querySelector('#songs button[aria-label=\"Add Third\"]') !== null");
    await alex.click('#songs button[aria-label="Add Third"]');
    await alex.click('.bottom-nav a[href="#queue"]');
    await host.wait("document.querySelectorAll('#queue li').length === 2");

    for (const client of [alex, maya, host]) {
        await client.click("#playback-settings > summary");
        assert(await client.js("document.querySelector('#pitch').getBoundingClientRect().height >= 44"), "expanded settings expose pitch");
    }
    console.log("PASS compact playback settings, readable host transport and keyboard focus after shared queue edits");
}
