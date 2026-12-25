// The layered page: a Songs and Queue card over the Now Playing surface.
export const live = "document.querySelector('#connection')?.textContent === 'Live'";
const revealed = "document.querySelector('#player-toggle').getAttribute('aria-expanded') === 'true'";

export const isRevealed = client => client.js(revealed);

// Songs ("find") or Queue ("line") on the card.
export async function showCard(client, name) {
    await client.tap(`nav [data-go="${name}"]`);
    await client.wait(`!document.getElementById('${name}').hidden && !(${revealed}) &&
        document.querySelector('nav [aria-current="page"]').dataset.go === '${name}'`);
}

// Playback (0), Sound (1) or Lyrics (2) on the Now Playing surface.
export async function showControls(client, index) {
    if (!await isRevealed(client)) await client.tap("#player-toggle");
    await client.wait(revealed);
    await client.tap(`#control-tab-${index}`);
    await client.wait(`document.querySelector('#control-tab-${index}').getAttribute('aria-selected') === 'true' &&
        !document.querySelector('#control-panel-${index}').inert &&
        Math.abs(document.querySelector('#control-panel-${index}').getBoundingClientRect().left -
            document.querySelector('#player-controls').getBoundingClientRect().left) < 1`,
    `control page ${index} is showing`);
}

export async function closeSheet(client, id) {
    await client.tap(`#${id} .close`);
    await client.wait(`!document.getElementById('${id}').open`);
}

export async function openSession(client) {
    if (await isRevealed(client)) await showCard(client, "find");
    await client.tap("#profile");
    await client.wait("document.querySelector('#session-sheet').open");
}

export async function rename(client, name) {
    await openSession(client);
    await client.fill("#singer-name", name);
    await client.tap("#save-name");
    await client.wait(`document.querySelector('#profile-name').textContent === '${name}'`);
    await closeSheet(client, "session-sheet");
}

export async function search(client, term) {
    await showCard(client, "find");
    await client.fill("#search", term);
}

export async function add(client, title) {
    await search(client, title);
    const selector = `#songs button[aria-label="Add ${title}"]`;
    await client.wait(`Boolean(document.querySelector('${selector}'))`);
    await client.tap(selector);
}

const titles = "Array.from(document.querySelectorAll('#queue-entries .row-text strong'), title => title.textContent)";
export const queueTitles = client => client.js(titles);
export async function waitQueue(client, expected) {
    try {
        await client.wait(`${titles}.join('|') === ${JSON.stringify(expected.join("|"))}`);
    } catch (error) {
        const shown = await queueTitles(client);
        throw new Error(`expected the queue ${expected.join(", ")}, got ${shown.join(", ")}`, { cause: error });
    }
}

export const paused = "document.querySelector('#pause').getAttribute('aria-label') === 'Resume'";
export const resumed = "document.querySelector('#pause').getAttribute('aria-label') === 'Pause'";

export async function editEntry(client, title) {
    await showCard(client, "line");
    await client.tap(`#queue-entries button[aria-label="Edit ${title}"]`);
    await client.wait("document.querySelector('#entry-dialog').open");
}

export async function removeEntry(client, title) {
    await editEntry(client, title);
    await client.tap("#entry-remove");
    await client.wait("!document.querySelector('#entry-dialog').open");
}

// Reorder, clear and delete carry the page's revision, and every playback position update advances
// it. Holding the song still keeps those checks from racing a tick.
export async function whilePaused(client, check) {
    await client.tap("#pause");
    await client.wait(paused);
    await check();
    await client.tap("#pause");
    await client.wait(resumed);
}

export async function skip(client) {
    await client.tap("#skip");
}
