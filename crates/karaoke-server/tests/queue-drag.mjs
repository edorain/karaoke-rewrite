// Q02: both roles reorder by drag handle or through Edit.
import assert from "node:assert/strict";
import { add, editEntry, removeEntry, showCard, waitQueue, whilePaused } from "./guest-page.mjs";

async function reorderChecks(host, guest, otherGuest) {
    const clients = [host, guest, otherGuest];
    const waitOrder = async (...order) => {
        for (const client of clients) await waitQueue(client, order);
    };
    const row = index => `#queue-entries li:nth-child(${index + 1})`;
    const begin = async (client, index) => assert(await client.js(`(() => {
        const handle = document.querySelector('${row(index)} .queue-drag-handle');
        window.queueDragTransfer = new DataTransfer();
        return Boolean(handle?.draggable) && handle.dispatchEvent(new DragEvent('dragstart', {
            bubbles: true, cancelable: true, dataTransfer: window.queueDragTransfer
        }));
    })()`), "a draggable queue handle");
    const target = (client, index, edge, drop = true) => client.js(`(() => {
        const row = document.querySelector('${row(index)}');
        const bounds = row.getBoundingClientRect();
        const options = { bubbles: true, cancelable: true, dataTransfer: window.queueDragTransfer,
            clientY: ${edge === "before" ? "bounds.top + 1" : "bounds.bottom - 1"} };
        const accepted = !row.dispatchEvent(new DragEvent('dragover', options));
        if (${drop}) row.dispatchEvent(new DragEvent('drop', options));
        return accepted;
    })()`);

    for (const client of clients) await showCard(client, "line");
    await waitOrder("Second", "Third");
    for (const client of clients) {
        assert.equal(await client.js("document.querySelectorAll('#queue-entries .queue-drag-handle').length"), 2,
            "every participant can drag");
    }

    await begin(host, 1);
    assert(await target(host, 0, "before", false), "a pending row accepts the drag");
    assert(await host.js("document.querySelector('#queue-entries .drop-before') !== null"), "insertion indicator");
    await waitOrder("Second", "Third");
    assert(await target(host, 0, "before"));
    await waitOrder("Third", "Second");
    assert.equal(await host.js("document.querySelector('#current-title').textContent"), "First");

    await begin(guest, 0);
    assert(await target(guest, 1, "after"));
    await waitOrder("Second", "Third");
    await begin(guest, 0);
    assert(await target(guest, 0, "before"));
    await waitOrder("Second", "Third");

    await begin(host, 1);
    await target(host, 0, "before", false);
    await host.js(`document.querySelector('${row(1)} .queue-drag-handle')
        .dispatchEvent(new DragEvent('dragend', { bubbles: true }))`);
    assert.equal(await target(host, 0, "before"), false, "dragend cancels the gesture");
    assert.equal(await host.js("document.querySelector('#queue-entries .drop-before, #queue-entries .drop-after, #queue-entries .dragging')"), null);
    await waitOrder("Second", "Third");

    await begin(host, 1);
    await removeEntry(guest, "Third");
    await waitOrder("Second");
    assert.equal(await target(host, 0, "after"), false, "a changed queue cancels the old drag");
    assert.equal(await guest.js("document.querySelectorAll('.queue-drag-handle').length"), 0, "one entry has nothing to drag");

    await add(guest, "Third");
    await showCard(guest, "line");
    await waitOrder("Second", "Third");

    await editEntry(guest, "Second");
    assert(await guest.js("document.querySelector('#entry-up').hidden && !document.querySelector('#entry-down').hidden"));
    await guest.tap("#entry-down");
    await waitOrder("Third", "Second");
    await editEntry(otherGuest, "Second");
    assert(await otherGuest.js("!document.querySelector('#entry-up').hidden && document.querySelector('#entry-down').hidden"));
    await otherGuest.tap("#entry-up");
    await waitOrder("Second", "Third");
    console.log("PASS drag reordering by both roles, shared order, cancellation and Move up or down");
}

// Q02 on a phone: a finger on the handle moves the song instead of scrolling the list or the card.
async function touchChecks(host, guest, otherGuest) {
    const clients = [host, guest, otherGuest];
    const waitOrder = async (...order) => {
        for (const client of clients) await waitQueue(client, order);
    };
    const row = index => `#queue-entries li:nth-child(${index + 1})`;
    const scrollTop = "document.querySelector('#foreground-content').scrollTop";
    const cardTop = "getComputedStyle(document.querySelector('#foreground')).getPropertyValue('--card-top')";
    await guest.viewport(390, 844);
    await guest.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
    await showCard(guest, "line");
    await waitOrder("Second", "Third");
    const bounds = index => guest.js(`(() => {
        const box = document.querySelector('${row(index)}').getBoundingClientRect();
        return { top: box.top, bottom: box.bottom };
    })()`);
    const restScroll = await guest.js(scrollTop);
    const restCard = await guest.js(cardTop);

    // Up past the middle of the first row.
    let from = await guest.point(`${row(1)} .queue-drag-handle`);
    let to = await bounds(0);
    await guest.swipe(from, 0, to.top + 4 - from.y);
    await waitOrder("Third", "Second");
    assert.equal(await guest.js(cardTop), restCard, "dragging a song leaves the card where it was");
    assert.equal(await guest.js(scrollTop), restScroll, "dragging a song does not scroll the list");
    assert.equal(await guest.js("document.querySelector('#queue-entries .drop-before, #queue-entries .drop-after, #queue-entries .dragging')"), null,
        "lifting the finger clears the drag marks");

    // Down past the middle of the last row.
    from = await guest.point(`${row(0)} .queue-drag-handle`);
    to = await bounds(1);
    await guest.swipe(from, 0, to.bottom - 4 - from.y);
    await waitOrder("Second", "Third");

    // A finger that comes back to its own row moves nothing.
    from = await guest.point(`${row(0)} .queue-drag-handle`);
    await guest.swipe(from, 0, 3);
    await waitOrder("Second", "Third");

    await guest.call("Emulation.setTouchEmulationEnabled", { enabled: false });
    console.log("PASS touch drag reordering on a phone without scrolling the list or moving the card");
}

export async function checkQueueDrag(host, guest, otherGuest) {
    await whilePaused(host, () => reorderChecks(host, guest, otherGuest));
    await whilePaused(host, () => touchChecks(host, guest, otherGuest));
}
