import assert from "node:assert/strict";

export async function checkPitchTempo(alex, maya, host) {
    for (const client of [alex, maya, host]) {
        await client.wait("!document.querySelector('#pitch').disabled && document.querySelector('#pitch').value === '0' && document.querySelector('#tempo').value === '100'");
    }
    const tune = (client, selector, value) => client.js(`{
        const select = document.querySelector('${selector}');
        select.value = '${value}';
        select.dispatchEvent(new Event('change', { bubbles: true }));
    }`);
    await tune(alex, "#pitch", 3);
    for (const client of [alex, maya, host]) {
        await client.wait("!document.querySelector('#pitch').disabled && document.querySelector('#pitch').value === '3' && document.querySelector('#tempo').value === '100'");
    }
    await host.click("#pause");
    await alex.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Resume'");
    await tune(maya, "#tempo", 85);
    for (const client of [alex, maya, host]) {
        await client.wait("!document.querySelector('#tempo').disabled && document.querySelector('#pitch').value === '3' && document.querySelector('#tempo').value === '85'");
    }
    const tuneTab = await alex.openTab(await alex.js("location.origin + '/#queue'"));
    await tuneTab.wait("!document.querySelector('#tempo').disabled && document.querySelector('#pitch').value === '3' && document.querySelector('#tempo').value === '85'");
    await tuneTab.call("Page.reload");
    await tuneTab.wait("!document.querySelector('#tempo').disabled && document.querySelector('#pitch').value === '3' && document.querySelector('#tempo').value === '85'");
    assert(await alex.js("document.documentElement.scrollWidth <= innerWidth && document.querySelector('#pitch').getBoundingClientRect().height >= 44"));
    await tune(host, "#pitch", 0);
    await maya.wait("!document.querySelector('#pitch').disabled && document.querySelector('#pitch').value === '0'");
    await tune(alex, "#tempo", 100);
    await host.wait("!document.querySelector('#tempo').disabled && document.querySelector('#tempo').value === '100'");
    await host.click("#pause");
    await alex.wait("document.querySelector('#pause').getAttribute('aria-label') === 'Pause'");
    console.log("PASS shared pitch and tempo, both roles, paused and playing, neutral and reconnect at 320 CSS pixels");
}
