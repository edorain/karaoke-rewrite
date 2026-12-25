// Drag handles and confirmed-move animation for the pending queue.
// The list is redrawn only after the server confirms a move, so a drag never reorders it locally.

export function createQueueDrag({ rows, t, isLive, pending, reorder }) {
    const motion = matchMedia("(prefers-reduced-motion: no-preference)");
    let dragging = null;

    function clearIndicator() {
        for (const item of rows.querySelectorAll(".drop-before, .drop-after")) {
            item.classList.remove("drop-before", "drop-after");
        }
    }

    function cancel() {
        dragging?.row.classList.remove("dragging");
        dragging = null;
        clearIndicator();
    }

    function stop() {
        for (const item of rows.children) {
            for (const animation of item.getAnimations()) animation.cancel();
        }
    }

    motion.addEventListener("change", () => {
        if (!motion.matches) stop();
    });

    function positions() {
        if (!isLive() || !motion.matches || !rows.getClientRects().length) return null;
        const origin = rows.getBoundingClientRect().top - rows.scrollTop;
        return new Map([...rows.children].map(item => [
            item.dataset.entryId, item.getBoundingClientRect().top - origin,
        ]));
    }

    function animate(entries, previousPositions) {
        if (!previousPositions) return;
        const origin = rows.getBoundingClientRect().top - rows.scrollTop;
        // Measure before starting any movement so subsequent rows use the confirmed layout.
        const movements = entries.map(item => {
            const previous = previousPositions.get(item.dataset.entryId);
            return { item, distance: previous === undefined ? null : previous - (item.getBoundingClientRect().top - origin) };
        });
        for (const { item, distance } of movements) {
            if (distance === null || Math.abs(distance) > 320) {
                item.animate([{ opacity: .5, transform: "translateY(6px)" }, { opacity: 1, transform: "translateY(0)" }],
                    { duration: 180, easing: "ease-out" });
            } else if (Math.abs(distance) > 1) {
                item.animate([{ transform: `translateY(${distance}px)` }, { transform: "translateY(0)" }],
                    { duration: 220, easing: "cubic-bezier(.2,.75,.3,1)" });
            }
        }
    }

    // Every participant may reorder (D22), so the handle only needs a live session.
    function enable(item, entry) {
        const handle = document.createElement("span");
        handle.className = "queue-drag-handle";
        handle.textContent = "⠿";
        handle.title = t("Drag to reorder");
        handle.setAttribute("aria-hidden", "true");
        handle.draggable = isLive();
        item.prepend(handle);

        handle.addEventListener("dragstart", event => {
            if (!isLive() || !event.dataTransfer) {
                event.preventDefault();
                return;
            }
            stop();
            cancel();
            dragging = { row: item, entryId: entry.entry_id };
            item.classList.add("dragging");
            event.dataTransfer.effectAllowed = "move";
            event.dataTransfer.setData("text/plain", String(entry.entry_id));
        });
        handle.addEventListener("dragend", cancel);

        const before = event => {
            const bounds = item.getBoundingClientRect();
            return event.clientY < bounds.top + bounds.height / 2;
        };
        item.addEventListener("dragover", event => {
            if (!dragging || !isLive()) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = "move";
            clearIndicator();
            if (dragging.row !== item) item.classList.add(before(event) ? "drop-before" : "drop-after");
        });
        item.addEventListener("dragleave", event => {
            if (!item.contains(event.relatedTarget)) item.classList.remove("drop-before", "drop-after");
        });
        item.addEventListener("drop", event => {
            if (!dragging || !isLive()) return;
            event.preventDefault();
            const id = dragging.entryId;
            cancel();
            if (id === entry.entry_id) return;
            const remaining = pending().filter(waiting => waiting.entry_id !== id);
            const target = remaining.findIndex(waiting => waiting.entry_id === entry.entry_id);
            if (target < 0) return;
            reorder(id, before(event) ? remaining[target - 1]?.entry_id ?? null : entry.entry_id);
        });
    }

    return { enable, cancel, positions, animate, stop };
}
