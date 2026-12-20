import assert from "node:assert/strict";

export async function checkQueueDrag(host, guest, otherGuest) {
    const hostOrder = order => `Array.from(document.querySelectorAll('#queue .row-text'), row => row.firstChild.textContent).join('|') === '${order}'`;
    const guestOrder = order => `Array.from(document.querySelectorAll('#queue-entries .row-text'), row => row.firstChild.textContent).join('|') === '${order}'`;
    async function waitOrder(order) {
        await host.wait(hostOrder(order));
        await guest.wait(guestOrder(order));
        await otherGuest.wait(guestOrder(order));
    }
    async function begin(index) {
        assert(await host.js(`{
            const handle = document.querySelectorAll('#queue .queue-drag-handle')[${index}];
            window.queueDragTransfer = new DataTransfer();
            handle?.draggable && handle.dispatchEvent(new DragEvent('dragstart', {
                bubbles: true, cancelable: true, dataTransfer: window.queueDragTransfer
            }))
        }`), "host has a draggable queue handle");
    }
    async function target(index, edge, drop = true) {
        return host.js(`{
            const row = document.querySelectorAll('#queue li')[${index}];
            const bounds = row.getBoundingClientRect();
            const options = { bubbles: true, cancelable: true, dataTransfer: window.queueDragTransfer,
                clientY: ${edge === "before" ? "bounds.top + 1" : "bounds.bottom - 1"} };
            const accepted = !row.dispatchEvent(new DragEvent('dragover', options));
            if (${drop}) row.dispatchEvent(new DragEvent('drop', options));
            accepted;
        }`);
    }
    await waitOrder("Second|Third");
    assert.equal(await guest.js("document.querySelectorAll('.queue-drag-handle, #queue-entries [draggable=true]').length"), 0);
    await begin(1);
    assert(await target(0, "before", false), "pending row accepts drag");
    assert(await host.js("document.querySelector('#queue .drop-before') !== null"), "insertion indicator");
    await waitOrder("Second|Third");
    assert(await target(0, "before"));
    await waitOrder("Third|Second");
    assert.equal(await host.js("document.querySelector('#current-title').textContent"), "First");

    await begin(0);
    assert(await target(1, "after"));
    await waitOrder("Second|Third");
    await begin(0);
    assert(await target(0, "before"));
    await waitOrder("Second|Third");

    await begin(1);
    await target(0, "before", false);
    await host.js("document.querySelectorAll('#queue .queue-drag-handle')[1].dispatchEvent(new DragEvent('dragend', {bubbles: true}))");
    assert.equal(await target(0, "before"), false, "dragend cancels the gesture");
    assert.equal(await host.js("document.querySelector('#queue .drop-before, #queue .drop-after, #queue .dragging')"), null);
    await waitOrder("Second|Third");

    await begin(1);
    await guest.click('#queue-entries button[aria-label="Remove Third"]');
    await waitOrder("Second");
    assert.equal(await target(0, "after"), false, "a changed queue cancels the old drag");
    // Restore the fixture for the remaining browser workflows.
    await guest.click('.bottom-nav a[href="#library"]');
    await guest.fill("#search", "Third");
    await guest.wait('document.querySelector(\'#songs button[aria-label="Add Third"]\') !== null');
    await guest.click('#songs button[aria-label="Add Third"]');
    await guest.click('.bottom-nav a[href="#queue"]');
    await waitOrder("Second|Third");
    await host.click('#queue button[aria-label="Move Second down"]');
    await waitOrder("Third|Second");
    await host.click('#queue button[aria-label="Move Second up"]');
    await waitOrder("Second|Third");
    console.log("PASS host drag reordering, shared order, cancellation and existing buttons");
}
