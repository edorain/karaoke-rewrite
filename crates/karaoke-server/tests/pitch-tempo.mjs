import assert from "node:assert/strict";
import { live, paused, resumed, showControls } from "./guest-page.mjs";

export async function checkPitchTempo(alex, maya, host) {
    const clients = [alex, maya, host];
    const settled = async (key, tempo, waitFor = clients) => {
        for (const client of waitFor) {
            await client.wait(`document.querySelector('#pitch').textContent === '${key}' &&
                document.querySelector('#tempo').textContent === '${tempo}' &&
                !document.querySelector('#pitch-up').disabled && !document.querySelector('#tempo-down').disabled`,
            `shared key ${key} and tempo ${tempo}`);
        }
    };
    await settled("0", "100%");
    for (const client of clients) await showControls(client, 1);
    for (const key of ["+1", "+2", "+3"]) {
        await alex.tap("#pitch-up");
        await settled(key, "100%");
    }
    await host.tap("#pause");
    await alex.wait(paused);
    for (const tempo of ["95%", "90%", "85%"]) {
        await maya.tap("#tempo-down");
        await settled("+3", tempo);
    }

    const tab = await alex.openTab(await alex.js("location.origin + '/'"));
    await tab.wait(live);
    await settled("+3", "85%", [tab]);
    await tab.call("Page.reload");
    await tab.wait(live);
    await settled("+3", "85%", [tab]);
    assert(await alex.js(`document.documentElement.scrollWidth <= innerWidth &&
        ['#pitch-down', '#pitch-up', '#tempo-down', '#tempo-up'].every(selector =>
            document.querySelector(selector).getBoundingClientRect().height >= 44)`),
    "key and tempo buttons are large enough to tap");

    for (const key of ["+2", "+1", "0"]) {
        await host.tap("#pitch-down");
        await settled(key, "85%");
    }
    for (const tempo of ["90%", "95%", "100%"]) {
        await alex.tap("#tempo-up");
        await settled("0", tempo);
    }
    await host.tap("#pause");
    await alex.wait(resumed);
    console.log("PASS shared key and tempo steps, both roles, paused and playing, new tab and reload");
}
