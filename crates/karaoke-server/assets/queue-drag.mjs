// Drag handles and confirmed-move animation for the pending queue.
// The list is redrawn only after the server confirms a move, so a drag never reorders it locally.
// A mouse uses native drag and drop. Phones do not start native drag and drop from a finger, and the
// card would take the gesture as a scroll, so touch and pen follow the pointer on the handle instead.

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
        endFinger();
    }

    // Where a dragged row would land if dropped at clientY: the row under the point and which half.
    function dropTarget(clientY) {
        for (const item of rows.children) {
            const bounds = item.getBoundingClientRect();
            if (clientY >= bounds.top && clientY < bounds.bottom) {
                return { item, before: clientY < bounds.top + bounds.height / 2 };
            }
        }
        const items = [...rows.children];
        if (!items.length) return null;
        const first = items[0].getBoundingClientRect();
        if (clientY < first.top) return { item: items[0], before: true };
        return { item: items[items.length - 1], before: false };
    }

    function move(id, item, before) {
        const entryId = Number(item.dataset.entryId);
        if (id === entryId) return;
        const remaining = pending().filter(waiting => waiting.entry_id !== id);
        const target = remaining.findIndex(waiting => waiting.entry_id === entryId);
        if (target < 0) return;
        reorder(id, before ? remaining[target - 1]?.entry_id ?? null : entryId);
    }

    // Touch and pen: the handle holds the pointer, the list scrolls near its edges.
    let finger = null;
    const EDGE = 48;
    const START = 6;

    function scroller() {
        return rows.closest("#foreground-content") ?? rows.parentElement;
    }

    function showFinger() {
        if (!finger?.active) return;
        clearIndicator();
        const target = dropTarget(finger.y);
        if (target && target.item !== finger.row) target.item.classList.add(target.before ? "drop-before" : "drop-after");
    }

    function edgeScroll() {
        if (!finger?.active) return;
        const list = scroller();
        const bounds = list.getBoundingClientRect();
        const speed = finger.y < bounds.top + EDGE ? -(bounds.top + EDGE - finger.y)
            : finger.y > bounds.bottom - EDGE ? finger.y - (bounds.bottom - EDGE) : 0;
        if (speed !== 0) {
            list.scrollTop += Math.max(-EDGE, Math.min(EDGE, speed)) / 4;
            showFinger();
        }
        finger.frame = requestAnimationFrame(edgeScroll);
    }

    function endFinger() {
        if (!finger) return;
        cancelAnimationFrame(finger.frame);
        if (finger.handle.hasPointerCapture?.(finger.pointer)) finger.handle.releasePointerCapture(finger.pointer);
        finger.handle.draggable = isLive();
        finger = null;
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

        handle.addEventListener("pointerdown", event => {
            if (event.pointerType === "mouse" || !event.isPrimary || !isLive()) return;
            // The card would read this finger as a list scroll or a pull, so keep the gesture here.
            event.stopPropagation();
            event.preventDefault();
            stop();
            cancel();
            // No native drag from a long press while the finger is driving the move.
            handle.draggable = false;
            finger = { pointer: event.pointerId, handle, row: item, entryId: entry.entry_id,
                startY: event.clientY, y: event.clientY, active: false, frame: 0 };
            handle.setPointerCapture?.(event.pointerId);
        });
        handle.addEventListener("pointermove", event => {
            if (!finger || finger.pointer !== event.pointerId) return;
            event.stopPropagation();
            event.preventDefault();
            finger.y = event.clientY;
            if (!finger.active) {
                if (Math.abs(finger.y - finger.startY) < START) return;
                finger.active = true;
                dragging = { row: item, entryId: entry.entry_id };
                item.classList.add("dragging");
                finger.frame = requestAnimationFrame(edgeScroll);
            }
            showFinger();
        });
        handle.addEventListener("pointerup", event => {
            if (!finger || finger.pointer !== event.pointerId) return;
            event.stopPropagation();
            const { active, entryId } = finger;
            const target = active && isLive() ? dropTarget(event.clientY) : null;
            cancel();
            if (target) move(entryId, target.item, target.before);
        });
        handle.addEventListener("pointercancel", event => {
            if (!finger || finger.pointer !== event.pointerId) return;
            event.stopPropagation();
            cancel();
        });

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
            move(id, item, before(event));
        });
    }

    return { enable, cancel, positions, animate, stop };
}
