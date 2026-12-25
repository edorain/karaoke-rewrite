import assert from "node:assert/strict";

export async function checkLocalization(openPage, guestOrigin, hostOrigin, invitation) {
    const connected = "document.querySelector('#connection')?.textContent === '已连接'";
    const text = selector => `document.querySelector('${selector}').textContent`;
    const choose = (client, dialog, value) => client.choose(`${dialog} [data-language]`, value);
    const session = async client => {
        await client.tap("#profile");
        await client.wait("document.querySelector('#session-sheet').open");
    };
    const close = async client => {
        await client.tap("#session-sheet .close");
        await client.wait("!document.querySelector('#session-sheet').open");
    };

    const guest = await openPage(guestOrigin);
    await guest.viewport(320, 568);
    await guest.wait("document.querySelector('#join-prompt')?.open");
    await choose(guest, "#join-prompt", "zh-CN");
    await guest.wait("document.documentElement.lang === 'zh-CN' && document.querySelector('#join-prompt')?.open");
    assert.equal(await guest.js(text("#join-title")), "加入卡拉OK");

    await guest.call("Page.navigate", { url: invitation });
    await guest.wait(connected);
    await guest.wait("document.querySelectorAll('#songs .row').length === 3");
    assert.equal(await guest.js("document.querySelector('#library-heading').textContent"), "今晚你想唱什么?");
    assert.equal(await guest.js("document.querySelector('#search').placeholder"), "歌名、歌手或 YouTube 链接");
    assert.deepEqual(await guest.js("Array.from(document.querySelectorAll('nav button'), button => button.textContent.trim())"),
        ["歌曲", "队列", "播放中"]);
    assert.deepEqual(await guest.js("Array.from(document.querySelectorAll('[role=tab]'), tab => tab.textContent)"),
        ["播放", "声音", "歌词"]);
    assert.equal(await guest.js("document.querySelector('#foreground-handle').getAttribute('aria-label')"), "显示正在播放");
    assert(await guest.js("Boolean(document.querySelector('#songs button[aria-label=\"添加 First\"]'))"));
    await session(guest);
    assert(await guest.js("document.documentElement.scrollWidth <= innerWidth"));
    await guest.fill("#singer-name", "Queue");
    await guest.tap("#save-name");
    await guest.wait("document.querySelector('#profile-name').textContent === 'Queue'");
    await guest.fill("#singer-name", "长".repeat(81));
    await guest.tap("#save-name");
    await guest.wait("document.querySelector('#notice-text').textContent === '请输入 1–80 个字符的姓名。'");
    const token = await guest.js("localStorage.getItem('karaoke.session-token.v1')");

    await choose(guest, "#session-sheet", "en");
    await guest.wait("document.documentElement.lang === 'en' && document.querySelector('#connection')?.textContent === 'Live'");
    assert.equal(await guest.js(text("#profile-name")), "Queue");
    await session(guest);
    await choose(guest, "#session-sheet", "zh-CN");
    await guest.wait(`document.documentElement.lang === 'zh-CN' && ${connected}`);
    await session(guest);
    await guest.tap("#host-access a");
    await guest.wait(`location.pathname === '/host' && ${connected}`);
    assert.equal(await guest.js("document.documentElement.lang"), "zh-CN");
    assert.equal(await guest.js("document.querySelector('#singer-name').value"), "Queue");
    assert.equal(await guest.js("localStorage.getItem('karaoke.session-token.v1')"), token);
    assert.equal(await guest.js(text("#rescan")), "重新扫描曲库");
    await guest.wait("Boolean(document.querySelector('#songs button[aria-label=\"添加 First\"]'))");
    await guest.tap('#songs button[aria-label="添加 First"]');
    await guest.wait("document.querySelector('#current-title').textContent === 'First' && !document.querySelector('#pause').disabled");
    await guest.wait("document.querySelector('#notice-text').textContent === '已添加 · First'");
    assert.equal(await guest.js(text("#now-playing-label")), "正在播放");
    await guest.tap('#songs button[aria-label="添加 Second"]');
    await guest.tap('nav [data-go="line"]');
    await guest.wait("Boolean(document.querySelector('#queue-entries button[aria-label=\"编辑 Second\"]'))");
    await guest.tap("#pause");
    await guest.wait("document.querySelector('#pause').getAttribute('aria-label') === '继续'");
    await guest.tap("#pause");
    await guest.wait("document.querySelector('#pause').getAttribute('aria-label') === '暂停'");
    await guest.tap('#queue-entries button[aria-label="编辑 Second"]');
    await guest.wait("document.querySelector('#entry-dialog').open");
    assert.equal(await guest.js(text("#entry-remove")), "移除点歌");
    await guest.tap("#entry-remove");
    await guest.wait("document.querySelector('#queue-empty').textContent === '队列是空的。' && !document.querySelector('#queue-empty').hidden");
    await guest.tap("#skip");
    await guest.wait("document.querySelector('#current-title').textContent === '准备好唱了吗？'");
    await session(guest);
    await guest.tap("#return-guest");
    await guest.wait(`location.pathname === '/' && ${connected}`);
    assert.equal(await guest.js(text("#profile-name")), "Queue");
    await session(guest);
    await close(guest);

    const host = await openPage(hostOrigin + "/?lang=zh-CN");
    await host.wait(connected);
    assert.equal(await host.js(text("#clear-queue")), "清空待唱歌曲");
    assert.equal(await host.js(text("#normalization-reset")), "全部重置");
    console.log("PASS English and Chinese browser localization, admission, identity and host mode");
}
