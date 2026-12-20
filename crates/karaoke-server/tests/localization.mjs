import assert from "node:assert/strict";

export async function checkLocalization(openPage, guestOrigin, hostOrigin, invitation) {
    const guest = await openPage(guestOrigin);
    await guest.wait("document.querySelector('#join-prompt')?.open");
    await guest.js(`{
        const selector = document.querySelector('#join-prompt [data-language]');
        selector.value = 'zh-CN';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
    }`);
    await guest.wait("document.documentElement.lang === 'zh-CN' && document.querySelector('#join-prompt')?.open");
    assert.equal(await guest.js("document.querySelector('#join-title').textContent"), "加入卡拉OK");

    await guest.call("Page.navigate", { url: invitation });
    await guest.wait("document.querySelector('#connection')?.textContent === '已连接'");
    await guest.wait("document.querySelectorAll('#songs .row').length === 3");
    assert.equal(await guest.js("document.querySelector('#library-heading').textContent"), "歌曲库");
    assert.equal(await guest.js("document.querySelector('#search').placeholder"), "按歌名搜索");
    assert(await guest.js("Boolean(document.querySelector('#songs button[aria-label=\"添加 First\"]'))"));
    await guest.call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 1, mobile: true });
    await guest.click('.bottom-nav a[href="#profile"]');
    await guest.wait("!document.querySelector('#profile').hidden");
    assert(await guest.js("document.documentElement.scrollWidth <= innerWidth"));
    await guest.fill("#singer-name", "Queue");
    await guest.click("#save-name");
    await guest.wait("document.querySelector('#profile-name').textContent === 'Queue'");
    await guest.fill("#singer-name", "长".repeat(81));
    await guest.click("#save-name");
    await guest.wait("document.querySelector('#notice').textContent === '请输入 1–80 个字符的姓名。'");
    const token = await guest.js("localStorage.getItem('karaoke.session-token.v1')");

    await guest.js(`{
        const selector = document.querySelector('#profile [data-language]');
        selector.value = 'en';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
    }`);
    await guest.wait("document.documentElement.lang === 'en' && document.querySelector('#connection')?.textContent === 'Live'");
    assert.equal(await guest.js("document.querySelector('#profile-name').textContent"), "Queue");
    await guest.js(`{
        const selector = document.querySelector('#profile [data-language]');
        selector.value = 'zh-CN';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
    }`);
    await guest.wait("document.documentElement.lang === 'zh-CN' && document.querySelector('#connection')?.textContent === '已连接'");
    await guest.click("#host-access a");
    await guest.wait("location.pathname === '/host' && document.querySelector('#connection')?.textContent === '已连接'");
    assert.equal(await guest.js("document.documentElement.lang"), "zh-CN");
    assert.equal(await guest.js("document.querySelector('#singer-name').value"), "Queue");
    assert.equal(await guest.js("localStorage.getItem('karaoke.session-token.v1')"), token);
    assert.equal(await guest.js("document.querySelector('#rescan').textContent"), "重新扫描曲库");
    await guest.wait("Boolean(document.querySelector('#songs button[aria-label=\"添加 First\"]'))");
    await guest.click('#songs button[aria-label="添加 First"]');
    await guest.wait("document.querySelector('#current-title').textContent === 'First' && !document.querySelector('#pause').disabled");
    await guest.click('#songs button[aria-label="添加 Second"]');
    await guest.wait("Boolean(document.querySelector('#queue button[aria-label=\"移除 Second\"]'))");
    await guest.click("#pause");
    await guest.wait("document.querySelector('#pause').textContent === '继续'");
    await guest.click("#pause");
    await guest.wait("document.querySelector('#pause').textContent === '暂停'");
    await guest.click('#queue button[aria-label="移除 Second"]');
    await guest.wait("document.querySelector('#queue-empty').textContent === '暂无待唱歌曲' && !document.querySelector('#queue-empty').hidden");
    await guest.click("#skip");
    await guest.wait("document.querySelector('#current-title').textContent === '选择歌曲开始演唱'");
    await guest.click("#return-guest");
    await guest.wait("location.pathname === '/' && document.querySelector('#connection')?.textContent === '已连接'");
    assert.equal(await guest.js("document.querySelector('#profile-name').textContent"), "Queue");

    const host = await openPage(hostOrigin + "/?lang=zh-CN");
    await host.wait("document.querySelector('#connection')?.textContent === '已连接'");
    assert.equal(await host.js("document.querySelector('#clear-queue').textContent"), "清空队列");
    assert.equal(await host.js("document.querySelector('#normalization-reset').textContent"), "全部重置");
    console.log("PASS English and Chinese browser localization, admission, identity and host mode");
}
