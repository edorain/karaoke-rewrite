import assert from "node:assert/strict";
import { live, paused, resumed, showControls } from "./guest-page.mjs";

async function openVideoTiming(client) {
    await showControls(client, 2);
    if (!await client.js("document.querySelector('#video-timing-control').open")) {
        await client.tap("#video-timing-control > summary");
    }
    await client.wait("document.querySelector('#video-timing-control').open");
}

export async function checkVideoTiming(alex, maya, host) {
    const clients = [alex, maya, host];
    const shared = async value => {
        for (const client of clients) {
            await client.wait(`!document.querySelector('#video-earlier').disabled &&
                document.querySelector('#video-offset').textContent === '${value}'`);
        }
    };
    await shared("0 ms");
    for (const client of clients) {
        assert(!await client.js("document.querySelector('#video-timing-control').open"), "video timing starts collapsed");
        await openVideoTiming(client);
    }
    await alex.tap("#video-earlier");
    await shared("50 ms earlier");
    await host.tap("#pause");
    await alex.wait(paused);
    await host.tap("#video-later");
    await shared("0 ms");
    await maya.tap("#video-later");
    await shared("50 ms later");
    const tab = await alex.openTab(await alex.js("location.origin + '/'"));
    await tab.wait(live);
    await tab.wait("document.querySelector('#video-offset').textContent === '50 ms later'");
    assert(await alex.js(`document.documentElement.scrollWidth <= innerWidth &&
        document.querySelector('#video-earlier').getBoundingClientRect().height >= 44`));
    await host.tap("#video-reset");
    await shared("0 ms");
    await host.tap("#pause");
    await alex.wait(resumed);
    console.log("PASS shared video timing, both roles, playing and paused, reset, new tab and phone width");
}

export async function checkSavedVideoTiming(guest, restartAndQueue) {
    const settled = async value => guest.wait(`document.querySelector('#video-offset').textContent === '${value}' &&
        !document.querySelector('#video-later').disabled`);
    await openVideoTiming(guest);
    await guest.tap("#video-later");
    await settled("50 ms later");
    await restartAndQueue();
    await settled("50 ms later");
    await openVideoTiming(guest);
    await guest.tap("#video-reset");
    await settled("0 ms");
    await restartAndQueue();
    await settled("0 ms");
    console.log("PASS persistent video offset and reset across two server restarts");
}
