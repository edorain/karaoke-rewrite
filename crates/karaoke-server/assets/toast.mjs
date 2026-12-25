// One toast for every notice on the phone page.
// A notice with an action (such as Queue or Undo) uses the success colour and closes after the
// action's own time. Any other notice is a warning or error: it uses the error colour, offers
// Close and stays 8 seconds.

const NOTICE_LONG_MS = 8000;

export function createToast({ notice, text, action, close, actions }) {
    let timer = null;
    let run = null;

    function show(message, actionName = null) {
        const chosen = actions[actionName] ?? null;
        clearTimeout(timer);
        if (text.textContent !== message) text.textContent = message;
        action.hidden = !chosen;
        close.hidden = Boolean(chosen);
        if (chosen) {
            action.textContent = chosen.label;
            if (chosen.go) action.dataset.go = chosen.go;
            else delete action.dataset.go;
        }
        run = chosen?.run ?? null;
        notice.classList.toggle("error", !chosen);
        notice.hidden = !message;
        if (message) timer = setTimeout(() => { notice.hidden = true; }, chosen?.ms ?? NOTICE_LONG_MS);
    }

    action.addEventListener("click", () => {
        if (!run) return;
        const chosen = run;
        show("");
        chosen();
    });
    close.addEventListener("click", () => show(""));
    return show;
}
