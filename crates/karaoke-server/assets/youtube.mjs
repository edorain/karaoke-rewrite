// The YouTube half of the one Songs search (LAY04): a pasted link is previewed for
// Download and queue, and any other term searches YouTube through the server.

export function youtubeLink(text) {
    return /youtu\.be|youtube\.com/i.test(text) ? text.trim() : "";
}

export function createYoutube({ t, elements, search, isLive, downloadsAvailable, libraryHasResults, authorizationHeaders, resultRow, afterResults }) {
    const { youtube, heading, term: termLabel, availability, searchButton, status, results, downloadForm, downloadSubmit } = elements;
    let request = null;

    function showStatus(message) {
        if (status.textContent !== message) status.textContent = message;
        status.hidden = !message;
    }

    function render() {
        const term = search.value.trim();
        youtube.hidden = !term || !isLive();
        if (youtube.hidden) return;
        const link = youtubeLink(term);
        heading.textContent = libraryHasResults() ? t("Looking for another version?") : t("No library match");
        termLabel.textContent = `“${term}”`;
        availability.hidden = downloadsAvailable();
        availability.textContent = t("Offline · YouTube is unavailable. Library songs still work.");
        searchButton.hidden = !downloadsAvailable() || results.children.length > 0;
        searchButton.textContent = link ? t("Preview YouTube link") : t("Search YouTube");
        downloadForm.hidden = !downloadsAvailable() || (!link && results.children.length === 0);
        downloadSubmit.hidden = !link;
    }

    function reset() {
        request?.abort();
        request = null;
        results.replaceChildren();
        showStatus("");
        render();
    }

    async function searchNow() {
        if (!isLive() || !downloadsAvailable()) return;
        const term = search.value.trim();
        request?.abort();
        request = null;
        results.replaceChildren();
        if (youtubeLink(term)) {
            searchButton.hidden = true;
            downloadForm.hidden = false;
            showStatus(t("Downloads join the karaoke queue immediately."));
            return;
        }
        if (!term || [...term].length > 128) {
            showStatus(t("Enter a search of 1–128 characters."));
            return;
        }
        const current = new AbortController();
        request = current;
        showStatus(t("Searching YouTube…"));
        try {
            const params = new URLSearchParams({ q: term });
            const response = await fetch(`/youtube/search?${params}`, {
                method: "POST", signal: current.signal, cache: "no-store", headers: authorizationHeaders(),
            });
            if (request !== current) return;
            if (response.status === 429) {
                showStatus(t("YouTube search is busy. Try again shortly."));
                return;
            }
            if (response.status === 504) {
                showStatus(t("YouTube search timed out. Try again."));
                return;
            }
            if (!response.ok) throw new Error("YouTube search failed");
            const found = await response.json();
            if (request !== current) return;
            results.replaceChildren(...found.map(resultRow));
            showStatus(found.length ? t("Downloads join the karaoke queue immediately.") : t("No YouTube results found."));
            render();
            afterResults();
        } catch {
            if (request === current) showStatus(t("YouTube search unavailable. Try again."));
        } finally {
            if (request === current) request = null;
        }
    }

    return { render, reset, search: searchNow };
}
