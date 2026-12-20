import assert from "node:assert/strict";

export async function checkVideoTiming(alex, maya, host) {
    const shared = async value => {
        for (const client of [alex, maya, host]) {
            await client.wait(`!document.querySelector('#video-earlier').disabled && document.querySelector('#video-offset').textContent === '${value}'`);
        }
    };
    await shared("0 ms");
    await alex.click("#video-earlier");
    await shared("50 ms earlier");
    await host.click("#pause");
    await alex.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
    await host.click("#video-later");
    await shared("0 ms");
    await maya.click("#video-later");
    await shared("50 ms later");
    const tab = await alex.openTab(await alex.js("location.origin + '/#queue'"));
    await tab.wait("document.querySelector('#video-offset').textContent === '50 ms later'");
    assert(await alex.js("document.documentElement.scrollWidth <= innerWidth && document.querySelector('#video-earlier').getBoundingClientRect().height >= 44"));
    await host.click("#video-reset");
    await shared("0 ms");
    await host.click("#pause");
    await alex.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Pause'");
    console.log("PASS shared video timing, both roles, playing and paused, reset, reconnect and mobile width");
}

export async function checkSavedVideoTiming(guest, restartAndQueue) {
    await guest.wait("!document.querySelector('#video-later').disabled");
    await guest.click("#video-later");
    await guest.wait("document.querySelector('#video-offset').textContent === '50 ms later' && !document.querySelector('#video-later').disabled");
    await restartAndQueue();
    await guest.wait("document.querySelector('#video-offset').textContent === '50 ms later' && !document.querySelector('#video-reset').disabled");
    await guest.click("#video-reset");
    await guest.wait("document.querySelector('#video-offset').textContent === '0 ms' && !document.querySelector('#video-later').disabled");
    await restartAndQueue();
    await guest.wait("document.querySelector('#video-offset').textContent === '0 ms' && !document.querySelector('#video-later').disabled");
    console.log("PASS persistent video offset and reset across two server restarts");
}
