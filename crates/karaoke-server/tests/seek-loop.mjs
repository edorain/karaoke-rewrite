// SEEK01–SEEK03, LOOP01–LOOP02 and WAVE01–WAVE02: both roles seek over the song's waveform and share a practice loop.
import assert from "node:assert/strict";
import { live, paused, resumed, showControls } from "./guest-page.mjs";

const position = "Number(document.querySelector('#seek').value)";
const near = (seconds, slack = 1500) => `Math.abs(${position} - ${seconds * 1000}) <= ${slack}`;
const looping = `!document.querySelector('#region').hidden && !document.querySelector('#bounds').hidden &&
    document.querySelector('#loop').textContent === 'End loop'`;
const notLooping = `document.querySelector('#region').hidden && document.querySelector('#bounds').hidden &&
    document.querySelector('#loop').textContent === 'Loop last 10s'`;
const bounds = (start, end) => `${looping} &&
    document.querySelector('#loop-start-time').textContent === '${start}' &&
    document.querySelector('#loop-end-time').textContent === '${end}'`;

export async function checkSeekAndLoop(alex, maya, host) {
    const clients = [alex, maya, host];
    const everyone = async (expression, label, timeout) => {
        for (const client of clients) {
            try {
                await client.wait(expression, label, timeout);
            } catch (error) {
                console.log("STATE", label, await client.js(`[${position}, document.querySelector('#loop').textContent,
                    document.querySelector('#loop-start-time').textContent, document.querySelector('#region').hidden,
                    document.querySelector('#notice-text').textContent]`));
                throw error;
            }
        }
    };
    for (const client of clients) await showControls(client, 0);
    await everyone("!document.querySelector('#seek').disabled", "guests and host may seek");
    assert.equal(await alex.js("document.querySelector('#seek-duration').textContent"), "10:00");

    // The loudness scan of the current song draws its waveform on every phone.
    const drawn = `!document.querySelector('#wave').hidden && document.querySelector('#sound').hasAttribute('data-wave') &&
        document.querySelectorAll('#wave i').length >= 24`;
    await everyone(drawn, "the seek track draws the song's waveform", 60000);

    // A tap on the middle of the track, while playing.
    await alex.tap("#seek");
    await everyone(near(300, 8000), "the guest's pointer seek reaches everyone");
    const playedShare = `document.querySelectorAll('#wave i.played').length / document.querySelectorAll('#wave i').length`;
    await everyone(`${playedShare} > 0.4 && ${playedShare} < 0.65`, "the played bars follow the position");

    await host.tap("#pause");
    await everyone(paused, "paused");
    const before = await alex.js(position);
    await alex.tap("#seek-forward");
    await everyone(`${position} >= ${before + 4000} && ${position} <= ${before + 6000}`, "+5 s");
    await maya.tap("#seek-back");
    await everyone(`Math.abs(${position} - ${before}) <= 1500`, "−5 s");
    await maya.js("document.querySelector('#seek').focus()");
    await maya.press("Home");
    await everyone(`${near(0)} && document.querySelector('#time').textContent === '0:00'`, "keyboard seek to the start");
    for (let step = 0; step < 3; step++) await maya.press("ArrowRight");
    await everyone(near(3), "keyboard seek by seconds");

    // Loop the last ten seconds before a known position.
    await alex.choose("#seek", 60000);
    await everyone(near(60), "seek to one minute");
    await alex.tap("#loop");
    await everyone(bounds("0:50", "1:00"), "the guest's loop reaches everyone");
    assert.equal(await host.js("document.querySelector('#loop').getAttribute('aria-pressed')"), "true");
    await maya.choose("#loop-start", 30000);
    await everyone(bounds("0:30", "1:00"), "moving From");
    await host.choose("#loop-end", 90000);
    await everyone(bounds("0:30", "1:30"), "moving To");

    const tab = await alex.openTab(await alex.js("location.origin + '/'"));
    await tab.wait(live);
    await tab.wait(bounds("0:30", "1:30"), "a new tab restores the loop");

    await alex.choose("#seek", 45000);
    await everyone(`${near(45)} && ${looping}`, "a seek inside the loop keeps it");
    await alex.choose("#seek", 200000);
    await everyone(`${near(200)} && ${notLooping}`, "a seek outside the loop ends it");

    await maya.tap("#loop");
    await everyone(looping, "a second loop");
    await host.tap("#loop");
    await everyone(notLooping, "End loop clears it for everyone");

    await alex.tap("#loop");
    await everyone(looping, "a loop before Restart");
    await maya.tap("#restart");
    await everyone(`${notLooping} && ${position} < 15000 && !document.querySelector('#seek').disabled`, "Restart clears it");
    await everyone(resumed, "Restart plays again");
    console.log("PASS guest and host seek over the waveform, five-second jumps, shared practice loop, restore and clearing");
}
