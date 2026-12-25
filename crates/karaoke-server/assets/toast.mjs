// One toast for every notice on the phone page.
// A notice with a success action (such as Queue or Undo) uses the success colour and closes after
// the action's own time. A notice with an error action (such as a download's Details) uses the
// error colour, offers Close and can stay until closed. Any other notice is a warning or error:
// error colour, Close, 8 seconds.

const NOTICE_LONG_MS = 8000;

export function createToast({ notice, text, action, close, actions }) {
    let timer = null;
    let run = null;
    let closed = null;

    function show(message, actionName = null) {
        const chosen = actions[actionName] ?? null;
        const error = !chosen || chosen.tone === "error";
        clearTimeout(timer);
        if (text.textContent !== message) text.textContent = message;
        action.hidden = !chosen;
        close.hidden = !error;
        if (chosen) {
            action.textContent = chosen.label;
            if (chosen.go) action.dataset.go = chosen.go;
            else delete action.dataset.go;
        }
        run = chosen?.run ?? null;
        closed = chosen?.onClose ?? null;
        notice.classList.toggle("error", error);
        notice.hidden = !message;
        const ms = chosen ? chosen.ms : NOTICE_LONG_MS;
        if (message && ms) timer = setTimeout(() => { notice.hidden = true; }, ms);
    }

    action.addEventListener("click", () => {
        if (!run) return;
        const chosen = run;
        chosen();
    });
    close.addEventListener("click", () => {
        const onClose = closed;
        show("");
        onClose?.();
    });
    return show;
}
