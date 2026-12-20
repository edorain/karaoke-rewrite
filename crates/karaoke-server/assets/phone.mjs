import { createSessionClient } from "./session.mjs";
import { initializeLocalization } from "./localization.mjs";

const t = initializeLocalization();

const pick = id => document.getElementById(id);
const connection = pick("connection");
const guestPlayback = pick("guest-playback");
const guestBrand = document.querySelector(".guest-masthead .brand");
const guestUpNext = pick("guest-up-next");
const guestPlaybackLabel = pick("now-playing-label");
const queueCurrent = pick("queue-current");
const queueCurrentTitle = pick("queue-current-title");
const currentTitle = pick("current-title");
const currentSinger = pick("current-singer");
const nextTitle = pick("next-title");
const nextSinger = pick("next-singer");
const position = pick("position");
const seek = pick("seek");
const tuningControls = pick("pitch-tempo");
const playbackSettings = pick("playback-settings");
const normalizationControl = pick("normalization-control");
const normalizationToggle = pick("normalization");
const normalizationStatus = pick("normalization-status");
const subtitleControl = pick("subtitle-control");
const subtitleSelect = pick("subtitles");
const lyricControl = pick("lyric-timing-control");
const findLyricsControl = pick("find-lyrics-control");
const lyricQuery = pick("lyric-query");
const findLyrics = pick("find-lyrics");
const lyricSearchStatus = pick("lyric-search-status");
const lyricCandidateControl = pick("lyric-candidate-control");
const lyricCandidates = pick("lyric-candidates");
const chooseLyrics = pick("choose-lyrics");
const lyricOffset = pick("lyric-offset");
const lyricEarlier = pick("lyric-earlier");
const lyricLater = pick("lyric-later");
const lyricReset = pick("lyric-reset");
const pitchControl = pick("pitch");
const tempoControl = pick("tempo");
const videoOffset = pick("video-offset");
const videoEarlier = pick("video-earlier");
const videoLater = pick("video-later");
const videoReset = pick("video-reset");
const seekControl = pick("seek-control");
const seekDuration = pick("seek-duration");
const pause = pick("pause");
const pauseIcon = pause.querySelector("use");
const restart = pick("restart");
const skip = pick("skip");
const volume = pick("volume");
const volumeValue = pick("volume-value");
const rescan = pick("rescan");
const nameForm = pick("name-form");
const nameField = pick("singer-name");
const saveName = pick("save-name");
const profileName = pick("profile-name");
const profilePicture = pick("profile-picture");
const joinQr = pick("join-qr");
const joinQrControl = pick("join-qr-control");
const joinQrStatus = pick("join-qr-status");
const pictureChoices = document.querySelectorAll(".picture-choice");
const notice = pick("notice");
const queueRows = pick("queue-entries") ?? pick("queue");
const queueMotion = matchMedia("(prefers-reduced-motion: no-preference)");
const queueCount = pick("queue-count");
const queueEmpty = pick("queue-empty");
const clearQueue = pick("clear-queue");
const clearQueueDialog = pick("clear-queue-dialog");
const search = pick("search");
const librarySort = pick("library-sort");
const libraryFolder = pick("library-folder");
const songs = pick("songs");
const deleteSongDialog = pick("delete-song-dialog");
const deleteSongTarget = pick("delete-song-target");
const renameSongDialog = pick("rename-song-dialog");
const renameSongTitle = pick("rename-song-title");
const libraryStatus = pick("library-status");
const instrumentalAvailability = pick("instrumental-availability");
const currentInstrumental = pick("current-instrumental");
const audioControls = pick("audio-selection");
const originalAudio = pick("audio-original");
const instrumentalAudio = pick("audio-instrumental");
const instrumentalLabels = {
    waiting: t("Waiting to prepare"),
    preparing: t("Preparing instrumental"),
    ready: t("Instrumental ready"),
    failed: t("Couldn’t prepare instrumental"),
};
const more = pick("load-more");
const songIcon = pick("song-icon");
const youtubeAvailability = pick("youtube-availability");
const youtubeOptions = pick("youtube-options");
const youtubeAcquisition = pick("youtube-acquisition");
const youtubeForm = pick("youtube-search-form");
const youtubeQuery = pick("youtube-query");
const youtubeStatus = pick("youtube-status");
const youtubeResults = pick("youtube-results");
const downloadSettings = pick("download-settings");
const downloadQuality = pick("download-quality");
const downloadCaptions = pick("download-captions");
const downloadQualityNames = { best: t("Best available"), up_to_720p: t("Up to 720p"), up_to_360p: t("Up to 360p") };
const downloadForm = pick("download-form");
const downloadUrl = pick("download-url");
const downloadSubmit = pick("download-submit");
const downloadBanner = pick("download-banner");
const downloadStatus = pick("download-status");
const downloadVideo = pick("download-video");
const downloadAnnouncement = pick("download-announcement");
const openDownloadDetails = pick("open-download-details");
const dismissDownload = pick("dismiss-download");
const downloadDetails = pick("download-details");
const downloadDescription = pick("download-description");
const retryDownload = pick("retry-download");
const downloadJobs = pick("download-jobs");
const downloadMessages = {
    pending: t("Download queued."),
    running: t("Downloading…"),
    succeeded: t("Download added to the song library."),
    failed: t("Download failed."),
    cancelled: t("Download cancelled by the host."),
    timed_out: t("Download timed out. Try again."),
};
const downloadIssues = new Set(["failed", "timed_out", "cancelled"]);
const downloadRejectionMessages = {
    download_queue_full: t("The download queue is full. Try again in a moment."),
    busy: t("The server is busy. Try again shortly."),
    download_client_busy: t("Wait for your current download to finish."),
    download_unavailable: t("Downloads are unavailable on this host."),
    invalid_command: t("Enter a valid YouTube video link."),
};

let live = false;
let view = null;
let member = null;
let revision = null;
let queueDrag = null;
let nextOffset = null;
let libraryRevision = null;
let instrumentals = null;
let audioSelection = null;
let seekRange = null;
let confirmedTuning = null;
let confirmedSubtitles = null;
let confirmedLyrics = null;
let lyricRetrieval = null;
let lyricQueryToken = null;
let normalization = null;
let normalizationSettings = null;
const normalizationAdvanced = pick("normalization-advanced");
const normalizationReset = pick("normalization-reset");
const normalizationParameters = pick("normalization-parameters");
const normalizationFields = [
    ["target", t("Target loudness"), -240, -120, 5, "LUFS"],
    ["boost", t("Maximum boost"), 0, 120, 5, "dB"],
    ["reduction", t("Maximum reduction"), 0, 240, 5, "dB"],
    ["quiet", t("Quiet-section threshold"), -600, -300, 5, "LUFS"],
    ["peak", t("True peak ceiling"), -60, -10, 5, "dBTP"],
    ["smoothing", t("Smoothing"), 1, 21, 2, "s"],
];
const normalizationRows = new Map();

for (const [parameter, label, min, max, step, unit] of normalizationFields) {
    if (!normalizationParameters) break;
    const row = document.createElement("div");
    row.className = "normalization-parameter";
    const title = document.createElement("label");
    const slider = document.createElement("input");
    const value = document.createElement("output");
    slider.type = "range";
    slider.id = "normalization-" + parameter;
    slider.min = min;
    slider.max = max;
    slider.step = step;
    title.htmlFor = slider.id;
    title.textContent = label;
    value.htmlFor = slider.id;
    const minus = document.createElement("button");
    const plus = document.createElement("button");
    minus.type = plus.type = "button";
    minus.textContent = "−";
    plus.textContent = "+";
    minus.setAttribute("aria-label", t("Decrease {label}", { label }));
    plus.setAttribute("aria-label", t("Increase {label}", { label }));
    const show = () => {
        const number = Number(slider.value);
        value.textContent = (unit === "s" ? number : (number / 10).toFixed(1)) + " " + unit;
        slider.setAttribute("aria-valuetext", value.textContent);
        minus.disabled = slider.disabled || number <= min;
        plus.disabled = slider.disabled || number >= max;
    };
    const send = () => dispatch({type: "set_normalization_parameter", parameter, value: Number(slider.value)});
    slider.addEventListener("input", show);
    slider.addEventListener("change", send);
    minus.addEventListener("click", () => { slider.stepDown(); show(); send(); });
    plus.addEventListener("click", () => { slider.stepUp(); show(); send(); });
    row.append(title, value, minus, slider, plus);
    normalizationParameters.append(row);
    normalizationRows.set(parameter, { slider, show });
}

function renderNormalizationSettings() {
    if (!normalizationAdvanced) return;
    normalizationAdvanced.hidden = !normalizationSettings;
    normalizationReset.disabled = !live || !normalizationSettings;
    for (const [parameter, { slider, show }] of normalizationRows) {
        slider.disabled = !live || !normalizationSettings;
        if (normalizationSettings) slider.value = normalizationSettings[parameter];
        show();
    }
}
normalizationReset?.addEventListener("click", () => dispatch({type: "reset_normalization"}));
let loudness = null;
let seekGesture = null;
let searchTimer = null;
let browseRequest = null;
let youtubeRequest = null;
let committedName = "";
let downloadProgress = null;
let downloadCopy = null;
let rejectedDownload = null;
let downloadRetryIntent = null;
const dismissedDownloadKey = "karaoke.dismissedDownload";
let dismissedDownload = null;
try {
    dismissedDownload = sessionStorage.getItem(dismissedDownloadKey);
} catch {
    // Keep dismissal in memory when browser storage is unavailable.
}

function write(element, value) {
    if (element.textContent !== value) element.textContent = value;
}

function showNotice(message) {
    write(notice, message);
    notice.hidden = !message;
}

function dispatch(intent, expectedRevision = null) {
    const command = intent.type === "download_and_queue" ? {
        ...intent,
        type: "request_download_and_queue",
        quality: downloadQuality.value,
        captions: downloadCaptions.checked,
    } : intent;
    const sent = session.command(command, expectedRevision);
    if (sent) showNotice("");
    return sent;
}

function describeDownloadCopy(copy) {
    return [
        copy.video_id && t("YouTube video {id}", { id: copy.video_id }),
        downloadQualityNames[copy.quality],
        copy.captions ? t("Creator captions") : t("Captions off"),
    ].filter(Boolean).join(" · ");
}

function downloadVideoId(url) {
    try {
        const link = new URL(url.trim());
        const id = link.hostname === "youtu.be" ? link.pathname.slice(1)
            : ["youtube.com", "www.youtube.com", "m.youtube.com"].includes(link.hostname)
                ? link.searchParams.get("v")
                : null;
        return /^[\w-]{11}$/.test(id ?? "") ? id : "";
    } catch {
        return "";
    }
}

function renderDownload() {
    const status = downloadProgress?.status;
    const message = rejectedDownload?.message ?? downloadMessages[status] ?? "";
    const copy = rejectedDownload?.copy ?? downloadCopy;
    const hasIssue = Boolean(rejectedDownload || downloadIssues.has(status));
    const succeeded = !rejectedDownload && status === "succeeded";
    const dismissed = succeeded && dismissedDownload === String(downloadProgress.job_id);
    downloadRetryIntent = rejectedDownload ? rejectedDownload.retry : null;
    if (!rejectedDownload && copy && (status === "failed" || status === "timed_out")) {
        downloadRetryIntent = {
            type: "request_download_and_queue",
            url: `https://youtu.be/${copy.video_id}`,
            quality: copy.quality,
            captions: copy.captions,
        };
    }
    downloadBanner.hidden = !message || dismissed;
    openDownloadDetails.hidden = !hasIssue;
    dismissDownload.hidden = !succeeded || dismissed;
    downloadVideo.hidden = !copy?.video_id;
    write(downloadStatus, message);
    write(downloadAnnouncement, dismissed ? "" : message);
    write(downloadVideo, copy?.video_id ? t("YouTube video {id}", { id: copy.video_id }) : "");
    write(downloadDescription, copy ? `${message} ${describeDownloadCopy(copy)}` : message);
    retryDownload.hidden = !downloadRetryIntent;
    if (!hasIssue && downloadDetails.open) downloadDetails.close();
    syncDownloadControls();
}

function rememberDownloadDismissal(jobId) {
    dismissedDownload = jobId;
    try {
        if (jobId === null) sessionStorage.removeItem(dismissedDownloadKey);
        else sessionStorage.setItem(dismissedDownloadKey, jobId);
    } catch {
        // The current page can still hide the banner.
    }
}

function syncDownloadControls() {
    const active = ["pending", "running"].includes(downloadProgress?.status);
    const disabled = !live || downloadForm.hidden || active;
    downloadUrl.disabled = disabled;
    downloadSubmit.disabled = disabled;
    retryDownload.disabled = disabled;
    for (const action of youtubeResults.querySelectorAll("button")) action.disabled = disabled;
}

function singerName(id) {
    return view?.singers.find(singer => singer.client_id === id)?.name ?? "";
}

function formatPosition(milliseconds) {
    if (!Number.isFinite(milliseconds) || milliseconds < 0) return "";
    const seconds = Math.floor(milliseconds / 1000);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

function syncControls() {
    const phase = view?.playback.type;
    if (joinQr) {
        joinQrControl.hidden = view?.join_qr === undefined;
        joinQr.disabled = !live || joinQrControl.hidden || phase === "idle";
        joinQr.setAttribute("aria-pressed", String(phase === "idle" || view?.join_qr === true));
        write(joinQrStatus, phase === "idle" ? t("The join QR is shown while the TV is idle.") : t("Let new guests scan the QR code during playback."));
    }
    renderAudio();
    renderTuning();
    renderSubtitles();
    renderNormalization();
    pause.disabled = !live || (phase !== "playing" && phase !== "paused");
    restart.disabled = !live || !phase || phase === "idle";
    skip.disabled = restart.disabled;
    volume.disabled = !live;
    nameField.disabled = !live;
    saveName.disabled = !live;
    for (const choice of pictureChoices) choice.disabled = !live;
    if (rescan) {
        rescan.hidden = member?.role !== "host";
        rescan.disabled = !live;
    }
    if (clearQueue) {
        clearQueue.hidden = member?.role !== "host";
        clearQueue.disabled = clearQueue.hidden || !live || !view?.pending.length;
        if (clearQueue.disabled && clearQueueDialog.open) clearQueueDialog.close();
    }
    search.disabled = !live;
    librarySort.disabled = !live;
    libraryFolder.disabled = !live;
    more.disabled = !live || browseRequest !== null;
    syncDownloadControls();
    if (!live) {
        cancelQueueDrag();
        for (const handle of queueRows.querySelectorAll(".queue-drag-handle")) handle.draggable = false;
        if (renameSongDialog?.open) renameSongDialog.close();
        if (deleteSongDialog?.open) deleteSongDialog.close();
        for (const action of document.querySelectorAll(".row-actions button")) action.disabled = true;
    }
}

function renderSeek() {
    if (!seek) return;
    const active = live && seekRange && ["playing", "paused"].includes(view?.playback.type);
    seek.disabled = !active;
    seekControl.hidden = !active;
    if (!active) return;

    const max = seekRange.duration_ms - 1;
    seek.step = max >= 1000 ? "1000" : "1";
    seek.max = String(max);
    write(seekDuration, formatPosition(seekRange.duration_ms));
    if (seekGesture === null) {
        seek.value = String(view.playback.position_ms);
        seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
    }
}

function render(model, identity) {
    const previous = view;
    const previousMember = member;
    view = model.state;
    member = identity;
    revision = model.revision;
    if (clearQueueDialog?.open && previous?.pending !== view.pending) {
        clearQueueDialog.close();
        showNotice(t("The queue changed. Review it before clearing."));
    }
    const current = view.playback.entry;
    const next = view.pending.find(entry => !entry.downloading) ?? view.pending[0];
    write(currentTitle, current?.title ?? t("Pick a song to get started"));
    write(currentSinger, current ? singerName(current.singer_id) : "");
    currentInstrumental.dataset.instrumentalSong = current?.song_id ?? "";
    renderInstrumental(currentInstrumental);
    write(nextTitle, next?.title ?? t("No songs waiting"));
    write(nextSinger, next ? queueSubtitle(next) : "");
    const loading = view.playback.type === "loading";
    const paused = view.playback.type === "paused";
    write(position, loading ? t("Loading") : formatPosition(view.playback.position_ms));
    if (!current || (loading && previous?.playback !== view.playback)) {
        seekRange = null;
        confirmedTuning = null;
        confirmedSubtitles = null;
        confirmedLyrics = null;
        lyricRetrieval = null;
        lyricQueryToken = null;
    }
    renderSeek();
    if (guestPlayback) {
        guestPlayback.hidden = !current;
        guestBrand.hidden = Boolean(current);
        guestUpNext.hidden = !next;
        write(guestPlaybackLabel, loading ? t("Loading") : paused ? t("Paused") : t("Now playing"));
        queueCurrent.hidden = !current;
        write(queueCurrentTitle, current?.title ?? "");
    }
    const pauseLabel = paused ? t("Resume") : t("Pause");
    if (pauseIcon) {
        pause.setAttribute("aria-label", pauseLabel);
        pauseIcon.setAttribute("href", paused ? "#i-play" : "#i-pause");
    } else write(pause, pauseLabel);

    if (previous?.volume !== view.volume) {
        if (view.volume !== null) volume.value = String(view.volume);
        write(volumeValue, view.volume === null ? "—" : `${view.volume}%`);
    }

    const name = singerName(identity.clientId);
    if (name !== committedName || previousMember?.clientId !== identity.clientId) {
        committedName = name;
        nameField.value = name;
        if (profileName) write(profileName, name);
    }

    if (profilePicture) {
        const picture = view.singers.find(singer => singer.client_id === identity.clientId)?.picture ?? 0;
        profilePicture.dataset.picture = String(picture);
        profilePicture.querySelector("use").setAttribute("href", picture ? `#picture-${picture}` : "#i-person");
        for (const choice of pictureChoices) choice.setAttribute("aria-pressed", String(Number(choice.dataset.picture) === picture));
    }

    if (previous?.pending !== view.pending || previous?.singers !== view.singers || previousMember !== member) {
        renderQueue();
    }
    syncControls();
}

function button(label, intent, description = "", extraClass = "") {
    const element = document.createElement("button");
    element.type = "button";
    element.className = extraClass;
    element.textContent = label;
    element.disabled = !live;
    if (description) element.setAttribute("aria-label", description);
    element.addEventListener("click", () => dispatch(intent));
    return element;
}

function renderInstrumental(element) {
    const song = element.dataset.instrumentalSong;
    const status = instrumentals && song ? instrumentals.get(song) ?? "waiting" : "";
    element.hidden = !status;
    write(element, instrumentalLabels[status] ?? "");
}

function renderTuning() {
    const active = live && confirmedTuning && ["playing", "paused"].includes(view?.playback.type);
    tuningControls.hidden = !active;
    updatePlaybackSettings();
    pitchControl.disabled = !active || confirmedTuning.changing;
    tempoControl.disabled = pitchControl.disabled;
    const offset = confirmedTuning?.video_offset_ms ?? 0;
    videoEarlier.disabled = pitchControl.disabled || offset <= -2000;
    videoLater.disabled = pitchControl.disabled || offset >= 2000;
    videoReset.disabled = pitchControl.disabled || offset === 0;
    write(videoOffset, offset === 0 ? t("0 ms") : t(offset < 0 ? "{offset} ms earlier" : "{offset} ms later", { offset: Math.abs(offset) }));
    if (active) {
        pitchControl.value = String(confirmedTuning.semitones);
        tempoControl.value = String(confirmedTuning.tempo_percent);
    }
}

function renderLyricRetrieval() {
    const token = confirmedSubtitles?.play_token;
    const active = live && token != null && ["playing", "paused"].includes(view?.playback.type);
    findLyricsControl.hidden = !active;
    if (!active) return;
    if (lyricQueryToken !== token) {
        lyricQueryToken = token;
        lyricQuery.value = (view.playback.entry?.title ?? "").slice(0, 128);
        lyricCandidates.replaceChildren();
    }
    const result = lyricRetrieval?.play_token === token ? lyricRetrieval : null;
    const busy = ["searching", "installing"].includes(result?.status);
    findLyrics.disabled = busy;
    lyricQuery.disabled = busy;
    const messages = { searching: t("Finding synchronized lyrics…"), results: t("Choose the matching recording."), empty: t("No synchronized lyrics found."), failed: t("Couldn’t reach LRCLIB. Try again."), timeout: t("LRCLIB took too long. Try again."), invalid_response: t("LRCLIB returned unusable data. Try again."), rate_limited: t("LRCLIB is busy. Try again later."), installing: t("Saving lyrics…"), selected: t("Lyrics selected."), installation_failed: t("Couldn’t activate lyrics. Try again.") };
    write(lyricSearchStatus, result?.status === "results" && result.duration_ms ? t("Choose the matching recording · video {duration}", { duration: formatPosition(result.duration_ms) }) : messages[result?.status] ?? "");
    const candidates = result?.candidates ?? [];
    lyricCandidateControl.hidden = candidates.length === 0 || result?.status === "selected";
    if (lyricCandidates.options.length !== candidates.length || candidates.some((candidate, index) => lyricCandidates.options[index]?.value !== String(candidate.id))) {
        lyricCandidates.replaceChildren(...candidates.map(candidate => {
            const option = document.createElement("option");
            option.value = String(candidate.id);
            option.textContent = [candidate.title, candidate.artist, candidate.album, formatPosition(candidate.duration_ms)].filter(Boolean).join(" · ");
            return option;
        }));
    }
    chooseLyrics.disabled = busy || !candidates.length || confirmedSubtitles.changing;
}

function renderSubtitles() {
    renderLyricRetrieval();
    const active = live && confirmedSubtitles && confirmedSubtitles.tracks.length > 0
        && ["playing", "paused"].includes(view?.playback.type);
    subtitleControl.hidden = !active;
    subtitleSelect.disabled = !active || confirmedSubtitles.changing;
    const lyricsActive = active && confirmedLyrics && confirmedSubtitles.selected !== 0
        && confirmedLyrics.play_token === confirmedSubtitles.play_token
        && confirmedLyrics.track_id === confirmedSubtitles.selected;
    lyricControl.hidden = !lyricsActive;
    const offset = confirmedLyrics?.offset_ms ?? 0;
    lyricEarlier.disabled = !lyricsActive || subtitleSelect.disabled || offset <= -2000;
    lyricLater.disabled = !lyricsActive || subtitleSelect.disabled || offset >= 2000;
    lyricReset.disabled = !lyricsActive || subtitleSelect.disabled || offset === 0;
    write(lyricOffset, offset === 0 ? t("0 ms") : t(offset < 0 ? "{offset} ms earlier" : "{offset} ms later", { offset: Math.abs(offset) }));
    if (!active) return;
    const options = [{ id: 0, label: t("Off") }, ...confirmedSubtitles.tracks.map(track => {
        const prefix = ["Embedded", "Local"].find(source => track.label.startsWith(source + ": "));
        return prefix ? { ...track, label: t(prefix + ": {label}", { label: track.label.slice(prefix.length + 2) }) } : track;
    })];
    if (subtitleSelect.options.length !== options.length
        || options.some((track, index) => subtitleSelect.options[index]?.value !== String(track.id)
            || subtitleSelect.options[index]?.textContent !== track.label)) {
        subtitleSelect.replaceChildren(...options.map(track => {
            const option = document.createElement("option");
            option.value = String(track.id);
            option.textContent = track.label;
            return option;
        }));
    }
    subtitleSelect.value = String(confirmedSubtitles.selected);
}

function renderAudio() {
    const current = view?.playback.entry;
    const mode = audioSelection?.mode ?? "original";
    const ready = current && instrumentals?.get(current.song_id) === "ready";
    const available = view?.playback.type === "playing" || view?.playback.type === "paused";
    const disabled = !live || !available || !audioSelection || audioSelection.switching;
    audioControls.hidden = !live || !current || instrumentals === null;
    originalAudio.disabled = disabled;
    instrumentalAudio.disabled = disabled || !ready;
    originalAudio.setAttribute("aria-pressed", String(mode === "original"));
    instrumentalAudio.setAttribute("aria-pressed", String(mode === "instrumental"));
}

function selectAudio(mode) {
    if (audioSelection && (mode === "original" || audioSelection.mode !== mode)) {
        dispatch({ type: "select_audio", mode, play_token: audioSelection.play_token });
    }
}

function refreshInstrumentals(song) {
    instrumentalAvailability.hidden = !live || instrumentals !== null;
    renderAudio();
    for (const element of document.querySelectorAll("[data-instrumental-song]")) {
        if (song === undefined || song === element.dataset.instrumentalSong) renderInstrumental(element);
    }
}

function row(title, subtitle, actions, song) {
    const item = document.createElement("li");
    item.className = "row";
    const text = document.createElement("span");
    text.className = "row-text";
    text.textContent = title;
    if (subtitle) {
        const details = document.createElement("small");
        details.textContent = subtitle;
        text.append(details);
    }
    if (song) {
        const status = document.createElement("small");
        status.className = "preparation";
        status.dataset.instrumentalSong = song;
        renderInstrumental(status);
        text.append(status);
    }
    const controls = document.createElement("span");
    controls.className = "row-actions";
    controls.append(...actions);
    if (songIcon) item.append(songIcon.content.cloneNode(true));
    item.append(text, controls);
    return item;
}

function clearQueueDropIndicator() {
    for (const item of queueRows.querySelectorAll(".drop-before, .drop-after")) {
        item.classList.remove("drop-before", "drop-after");
    }
}

function cancelQueueDrag() {
    queueDrag?.row.classList.remove("dragging");
    queueDrag = null;
    clearQueueDropIndicator();
}

function stopQueueMotion() {
    for (const item of queueRows.children) {
        for (const animation of item.getAnimations()) animation.cancel();
    }
}

queueMotion.addEventListener("change", () => {
    if (!queueMotion.matches) stopQueueMotion();
});

function queuePositions() {
    if (!live || !queueMotion.matches || !queueRows.getClientRects().length) return null;
    const origin = queueRows.getBoundingClientRect().top - queueRows.scrollTop;
    return new Map([...queueRows.children].map(item => [
        item.dataset.entryId, item.getBoundingClientRect().top - origin,
    ]));
}

function animateQueue(entries, previousPositions) {
    if (!previousPositions) return;
    const origin = queueRows.getBoundingClientRect().top - queueRows.scrollTop;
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

function enableQueueDrag(item, entry) {
    const handle = document.createElement("span");
    handle.className = "queue-drag-handle";
    handle.textContent = "⠿";
    handle.title = t("Drag to reorder");
    handle.setAttribute("aria-hidden", "true");
    handle.draggable = live;
    item.prepend(handle);

    handle.addEventListener("dragstart", event => {
        if (!live || member.role !== "host" || !event.dataTransfer) {
            event.preventDefault();
            return;
        }
        stopQueueMotion();
        cancelQueueDrag();
        queueDrag = { row: item, entryId: entry.entry_id };
        item.classList.add("dragging");
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", String(entry.entry_id));
    });
    handle.addEventListener("dragend", cancelQueueDrag);

    const before = event => {
        const bounds = item.getBoundingClientRect();
        return event.clientY < bounds.top + bounds.height / 2;
    };
    item.addEventListener("dragover", event => {
        if (!queueDrag || !live || member.role !== "host") return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        clearQueueDropIndicator();
        if (queueDrag.row !== item) item.classList.add(before(event) ? "drop-before" : "drop-after");
    });
    item.addEventListener("dragleave", event => {
        if (!item.contains(event.relatedTarget)) item.classList.remove("drop-before", "drop-after");
    });
    item.addEventListener("drop", event => {
        if (!queueDrag || !live || member.role !== "host") return;
        event.preventDefault();
        const id = queueDrag.entryId;
        cancelQueueDrag();
        if (id === entry.entry_id) return;
        const remaining = view.pending.filter(pending => pending.entry_id !== id);
        const target = remaining.findIndex(pending => pending.entry_id === entry.entry_id);
        if (target < 0) return;
        const after = before(event) ? remaining[target - 1]?.entry_id ?? null : entry.entry_id;
        dispatch({ type: "reorder", entry: id, after }, revision);
    });
}

function renderQueue() {
    const previousPositions = queuePositions();
    const focused = document.activeElement;
    const focusedRow = focused?.closest("li[data-entry-id]");
    const restoreFocus = focusedRow && queueRows.contains(focusedRow);
    const focusedIndex = restoreFocus ? [...queueRows.children].indexOf(focusedRow) : -1;
    cancelQueueDrag();
    const pending = view.pending;
    const isHost = member.role === "host";
    const entries = pending.map((entry, index) => {
        const actions = [];
        if (isHost && index > 0) {
            actions.push(button(t("Up"), {
                type: "reorder", entry: entry.entry_id, after: pending[index - 2]?.entry_id ?? null,
            }, t("Move {title} up", { title: entry.title })));
        }
        if (isHost && index + 1 < pending.length) {
            actions.push(button(t("Down"), {
                type: "reorder", entry: entry.entry_id, after: pending[index + 1].entry_id,
            }, t("Move {title} down", { title: entry.title })));
        }
        if (isHost || entry.singer_id === member.clientId) {
            actions.push(button(t("Remove"), {
                type: isHost ? "remove_any_entry" : "remove_own_entry", entry: entry.entry_id,
            }, t("Remove {title}", { title: entry.title })));
        }
        const item = row(entry.title, queueSubtitle(entry), actions, entry.song_id);
        item.dataset.entryId = String(entry.entry_id);
        if (isHost && pending.length > 1) enableQueueDrag(item, entry);
        return item;
    });
    queueRows.replaceChildren(...entries);
    animateQueue(entries, previousPositions);
    if (restoreFocus) {
        const sameRow = entries.find(item => item.dataset.entryId === focusedRow.dataset.entryId);
        const row = sameRow ?? entries[Math.min(focusedIndex, entries.length - 1)];
        const actions = [...(row?.querySelectorAll("button:enabled") ?? [])];
        const sameAction = actions.find(action => action.textContent === focused.textContent);
        const fallback = actions.find(action => action.textContent === t("Up") || action.textContent === t("Down"));
        (sameAction ?? fallback ?? actions[0] ?? pick("queue-heading")).focus();
    }
    write(queueCount, pending.length ? `(${pending.length})` : "");
    write(queueEmpty, t("No pending songs"));
    queueEmpty.hidden = pending.length > 0;
}

function queueSubtitle(entry) {
    const singer = singerName(entry.singer_id);
    return entry.downloading ? `${singer} · ${t("Downloading…")}` : singer;
}

function updateFolders(folders) {
    const selected = libraryFolder.value;
    const options = folders.map(folder => new Option(folder || t("Library root"), folder || "/"));
    libraryFolder.replaceChildren(new Option(t("All folders"), ""), ...options);
    if (selected && !options.some(option => option.value === selected)) return false;
    libraryFolder.value = selected;
    return true;
}

function describeLoudness(analysis) {
    if (!analysis) return t("Waiting for analysis");
    if (analysis.status === "analyzing") return t("Analyzing…");
    if (analysis.status === "failed") return t("Analysis unavailable");
    return `${(analysis.integrated_tenths / 10).toFixed(1)} LUFS`;
}

function renderLoudnessRow(element) {
    const song = element.dataset.loudnessSong;
    const original = loudness?.original.get(song);
    const instrumental = loudness?.instrumental.get(song);
    const hasInstrumental = instrumental || instrumentals?.get(song) === "ready";
    element.hidden = !loudness;
    write(element, `${t("Original")}: ${describeLoudness(original)}${hasInstrumental ? ` · ${t("Instrumental")}: ${describeLoudness(instrumental)}` : ""}`);
}

function updatePlaybackSettings() {
    playbackSettings.hidden = tuningControls.hidden && (!normalizationControl || normalizationControl.hidden);
}

function renderNormalization() {
    if (!normalizationControl) return;
    normalizationControl.hidden = !normalization;
    updatePlaybackSettings();
    normalizationToggle.disabled = !live || !normalization;
    if (!live) renderNormalizationSettings();
    if (!normalization) return;
    normalizationToggle.checked = normalization.enabled;
    const current = view?.playback.entry;
    const mode = audioSelection?.mode ?? "original";
    const analysis = loudness?.[mode]?.get(current?.song_id);
    const label = !normalization.enabled ? t("Bypassed for this session") : normalization.active ? t("Leveling active") : !current ? t("Enabled") : analysis?.status === "ready" ? t("Leveling unconfirmed") : analysis?.status === "failed" ? t("Analysis unavailable; playing unprocessed audio") : t("Waiting for analysis; playing unprocessed audio");
    const details = analysis?.status === "ready" ? ` · ${describeLoudness(analysis)} · ${analysis.peak_tenths === null ? t("Silent") : `${(analysis.peak_tenths / 10).toFixed(1)} dBTP`} · ${(analysis.range_tenths / 10).toFixed(1)} LU` : "";
    write(normalizationStatus, label + details);
}

function refreshLoudness(song) {
    for (const element of songs.querySelectorAll("[data-loudness-song]")) {
        if (song === undefined || song === element.dataset.loudnessSong) renderLoudnessRow(element);
    }
    renderNormalization();
}

function renderLibrary(page, offset) {
    const entries = page.songs.map(song => {
        const actions = [
            button(t("Add"), { type: "add_to_queue", song_id: song.song_id }, t("Add {title}", { title: song.title }), "add-song"),
        ];
        if (renameSongDialog && member?.role === "host") {
            actions.unshift(renameButton(song), deleteButton(song));
        }
        const item = row(song.title, "", actions, song.song_id);
        if (normalizationControl && member?.role === "host") {
            const details = document.createElement("small");
            details.dataset.loudnessSong = song.song_id;
            renderLoudnessRow(details);
            item.querySelector(".row-text").append(details);
        }
        return item;
    });
    if (offset === 0) songs.replaceChildren(...entries);
    else songs.append(...entries);
    libraryRevision = page.catalog_revision;
    nextOffset = page.next_offset;
    more.hidden = nextOffset === null;
    if (page.status === "failed") write(libraryStatus, t("The latest scan failed. Previous results are still available."));
    else if (page.status === "starting") write(libraryStatus, t("Scanning the library…"));
    else if (page.status === "not_configured") write(libraryStatus, t("The host has yet to set a song folder."));
    else if (page.warning_count) write(libraryStatus, t("{count} paths skipped during the scan.", { count: page.warning_count }));
    else write(libraryStatus, songs.children.length ? "" : t("No songs found."));
}

function renameButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Rename");
    control.setAttribute("aria-label", t("Rename {title}", { title: song.title }));
    control.setAttribute("aria-haspopup", "dialog");
    control.addEventListener("click", () => {
        renameSongTitle.setCustomValidity("");
        renameSongTitle.value = song.title;
        renameSongDialog.dataset.songId = song.song_id;
        renameSongDialog.showModal();
        renameSongTitle.select();
    });
    return control;
}

function deleteButton(song) {
    const control = document.createElement("button");
    control.type = "button";
    control.disabled = !live;
    control.textContent = t("Delete");
    control.setAttribute("aria-label", t("Delete {title}", { title: song.title }));
    control.setAttribute("aria-haspopup", "dialog");
    control.addEventListener("click", () => {
        deleteSongDialog.dataset.songId = song.song_id;
        write(deleteSongTarget, song.song_id);
        deleteSongDialog.showModal();
    });
    return control;
}

async function browse(offset = 0) {
    clearTimeout(searchTimer);
    if (!live) return;
    browseRequest?.abort();
    const request = new AbortController();
    browseRequest = request;
    if (offset === 0) {
        nextOffset = null;
        more.hidden = true;
        songs.replaceChildren();
        write(libraryStatus, t("Loading songs…"));
    }
    more.disabled = true;
    const params = new URLSearchParams({ q: search.value, offset: String(offset), sort: librarySort.value });
    if (libraryFolder.value) params.set("folder", libraryFolder.value === "/" ? "" : libraryFolder.value);

    try {
        const response = await fetch(`/library?${params}`, { signal: request.signal, cache: "no-store", headers: session.authorizationHeaders() });
        if (!response.ok) throw new Error("Search failed");
        const page = await response.json();
        if (browseRequest !== request || request.signal.aborted) return;
        if (offset === 0 ? !updateFolders(page.folders) : page.catalog_revision !== libraryRevision) {
            void browse();
            return;
        }
        renderLibrary(page, offset);
    } catch {
        if (!request.signal.aborted) write(libraryStatus, t("Search unavailable. Try again."));
    } finally {
        if (browseRequest === request) {
            browseRequest = null;
            more.disabled = !live;
        }
    }
}

function showYoutubeStatus(message) {
    write(youtubeStatus, message);
    youtubeStatus.hidden = !message;
}

function showDownloadForms(available) {
    youtubeForm.hidden = !available;
    downloadSettings.hidden = !available;
    downloadForm.hidden = !available;
    if (youtubeAvailability) {
        youtubeOptions.hidden = !available;
        youtubeAcquisition.hidden = !available;
        youtubeAvailability.hidden = available;
        write(youtubeAvailability, live ? t("YouTube downloads are unavailable on this host.") : t("Waiting for the session…"));
    }
}

async function searchYoutube(event) {
    event.preventDefault();
    if (!live || youtubeForm.hidden) return;
    youtubeRequest?.abort();
    youtubeRequest = null;
    youtubeResults.replaceChildren();
    const q = youtubeQuery.value.trim();
    if (!q || [...q].length > 128) {
        showYoutubeStatus(t("Enter a search of 1–128 characters."));
        return;
    }
    const request = new AbortController();
    youtubeRequest = request;
    showYoutubeStatus(t("Searching YouTube…"));
    try {
        const params = new URLSearchParams({ q });
        const response = await fetch(`/youtube/search?${params}`, {
            method: "POST", signal: request.signal, cache: "no-store", headers: session.authorizationHeaders(),
        });
        if (youtubeRequest !== request) return;
        if (response.status === 429) {
            showYoutubeStatus(t("YouTube search is busy. Try again shortly."));
            return;
        }
        if (response.status === 504) {
            showYoutubeStatus(t("YouTube search timed out. Try again."));
            return;
        }
        if (!response.ok) throw new Error("YouTube search failed");
        const results = await response.json();
        if (youtubeRequest !== request) return;
        youtubeResults.replaceChildren(...results.map(({ title, url }) => row(title, "", [
            button(t("Download"), { type: "download_and_queue", url }, t("Download {title} and add it to the queue", { title })),
        ])));
        showYoutubeStatus(results.length ? t("Downloads join the karaoke queue immediately.") : t("No YouTube results found."));
        syncControls();
    } catch {
        if (youtubeRequest === request) showYoutubeStatus(t("YouTube search unavailable. Try again."));
    } finally {
        if (youtubeRequest === request) youtubeRequest = null;
    }
}

const lanHost = location.pathname === "/host";
const joinPrompt = lanHost || document.body.classList.contains("guest-phone")
    ? document.getElementById("join-prompt") : null;
const hostAccess = document.getElementById("host-access");
if (lanHost) {
    document.getElementById("local-tv-link").hidden = true;
    document.getElementById("return-guest").hidden = false;
}
function invitationFromFragment() {
    const value = new URLSearchParams(location.hash.slice(1)).get("invite");
    return /^[0-9a-f]{32}$/i.test(value ?? "") ? value : null;
}
joinPrompt?.addEventListener("cancel", event => event.preventDefault());
window.addEventListener("hashchange", () => {
    if (joinPrompt && invitationFromFragment()) location.reload();
});
const session = createSessionClient({
    socketPath: lanHost ? "/host/ws" : "/ws",
    requiresInvitation: Boolean(joinPrompt),
    invitation: joinPrompt ? invitationFromFragment() : null,
    onAdmitted() {
        if (invitationFromFragment()) history.replaceState(null, "", location.pathname + location.search);
    },
    onState(model, identity) {
        if (lanHost && identity.role === "guest") {
            location.replace("/");
            return;
        }
        render(model, identity);
    },
    onStatus(status) {
        live = status === "Live";
        if (hostAccess) hostAccess.hidden = !live;
        if (joinPrompt && status === "Join required" && !joinPrompt.open) joinPrompt.showModal();
        if (live && joinPrompt?.open) joinPrompt.close();
        connection.dataset.live = String(live);
        write(connection, t(status));
        if (!live) {
            instrumentals = null;
            audioSelection = null;
            seekRange = null;
            confirmedTuning = null;
            confirmedSubtitles = null;
            confirmedLyrics = null;
        lyricRetrieval = null;
        lyricQueryToken = null;
            normalization = null;
            normalizationSettings = null;
            renderNormalizationSettings();
            loudness = null;
            refreshLoudness();
            seekGesture = null;
            renderSeek();
            browseRequest?.abort();
            youtubeRequest?.abort();
            youtubeRequest = null;
            youtubeResults.replaceChildren();
            showYoutubeStatus("");
            if (downloadJobs) downloadJobs.hidden = true;
        }
        refreshInstrumentals();
        showDownloadForms(live && !downloadForm.hidden);
        syncControls();
    },
    onNotice: message => showNotice(t(message)),
    onNewSession() {
        rememberDownloadDismissal(null);
        downloadProgress = null;
        downloadCopy = null;
        rejectedDownload = null;
        renderDownload();
    },
    onRejected(reason, intent) {
        if (["set_normalization_parameter", "reset_normalization"].includes(intent?.type)) renderNormalizationSettings();
        if (intent?.type === "seek") renderSeek();
        if (["select_subtitle", "set_lyric_offset"].includes(intent?.type)) renderSubtitles();
        if (["set_pitch", "set_tempo", "set_video_offset"].includes(intent?.type)) renderTuning();
        if (intent?.type !== "request_download_and_queue") return false;
        rejectedDownload = {
            message: downloadRejectionMessages[reason] ?? t("Couldn’t request the download."),
            copy: { ...intent, video_id: downloadVideoId(intent.url) },
            retry: ["download_queue_full", "busy", "conflict"].includes(reason) ? intent : null,
        };
        renderDownload();
        return true;
    },
    onCatalog() {
        if (deleteSongDialog?.open) {
            deleteSongDialog.close();
            showNotice(t("The library changed. Review the song before deleting."));
        }
        return browse();
    },
    onLoudness(frame) {
        if (frame.type === "normalization_settings") {
            normalizationSettings = frame.settings;
            renderNormalizationSettings();
        } else if (frame.type === "normalization") {
            normalization = frame;
            renderNormalization();
        } else if (frame.type === "loudness_catalog") {
            loudness = { original: new Map(Object.entries(frame.original)), instrumental: new Map(Object.entries(frame.instrumental)) };
            refreshLoudness();
        } else if (loudness) {
            loudness[frame.mode].set(frame.song_id, frame.analysis);
            refreshLoudness(frame.song_id);
        }
    },
    onSubtitles(frame) {
        if (frame.type === "lyrics") lyricRetrieval = frame;
        else if (frame.type === "lyric_timing") confirmedLyrics = frame;
        else confirmedSubtitles = frame;
        renderSubtitles();
    },
    onTuning(frame) {
        if (frame.type === "pitch_tempo") {
            confirmedTuning = frame;
            renderTuning();
        } else if (frame.play_token === confirmedTuning?.play_token) {
            showNotice(t("Couldn’t change the shared playback settings."));
        }
    },
    onSeek(frame) {
        if (frame.type === "seek_range") {
            seekRange = frame;
            renderSeek();
        } else if (frame.play_token === seekRange?.play_token) {
            renderSeek();
            showNotice(t("Couldn’t seek in the current song."));
        }
    },
    onAudio(frame) {
        if (frame.type === "audio_selection") {
            audioSelection = frame;
            renderAudio();
            renderNormalization();
        } else if (frame.play_token === audioSelection?.play_token) {
            showNotice(t("Couldn’t switch the shared audio."));
        }
    },
    onInstrumental(frame) {
        if (frame.type === "instrumentals") {
            instrumentals = new Map(Object.entries(frame.songs));
            refreshInstrumentals();
            refreshLoudness();
        } else if (instrumentals) {
            instrumentals.set(frame.song_id, frame.status);
            refreshInstrumentals(frame.song_id);
            refreshLoudness(frame.song_id);
        }
    },
    onDownload(frame) {
        switch (frame.type) {
            case "downloads_available":
                showDownloadForms(true);
                syncDownloadControls();
                break;
            case "download_status":
                if (frame.job_id !== downloadProgress?.job_id || frame.status !== downloadProgress?.status) {
                    rejectedDownload = null;
                    downloadCopy = null;
                }
                downloadProgress = frame;
                if (frame.status === "succeeded") downloadUrl.value = "";
                renderDownload();
                break;
            case "download_details":
                if (frame.copy.job_id === downloadProgress?.job_id) {
                    downloadCopy = frame.copy;
                    renderDownload();
                }
                break;
            case "download_queue":
            case "download_queue_with_options":
                if (!downloadJobs) break;
                downloadJobs.replaceChildren(...frame.jobs.map(job => {
                    const title = t("YouTube video {id}", { id: job.video_id });
                    const quality = downloadQualityNames[job.quality];
                    const details = quality ? `${quality} · ${job.captions ? t("Creator captions") : t("Captions off")}` : "";
                    return row(title, details, [
                        button(t("Cancel"), { type: "cancel_download", job_id: job.job_id },
                            t("Cancel download for {title}", { title: [title, details].filter(Boolean).join(", ") })),
                    ]);
                }));
                downloadJobs.hidden = frame.jobs.length === 0;
                break;
        }
    },
});

originalAudio.addEventListener("click", () => selectAudio("original"));
instrumentalAudio.addEventListener("click", () => selectAudio("instrumental"));

search.addEventListener("input", () => {
    clearTimeout(searchTimer);
    browseRequest?.abort();
    nextOffset = null;
    songs.replaceChildren();
    more.hidden = true;
    write(libraryStatus, t("Searching…"));
    searchTimer = setTimeout(() => browse(), 180);
});

librarySort.addEventListener("change", () => browse());
libraryFolder.addEventListener("change", () => browse());

more.addEventListener("click", () => {
    if (nextOffset !== null) browse(nextOffset);
});

for (const choice of pictureChoices) {
    choice.addEventListener("click", () => dispatch({ type: "select_picture", picture: Number(choice.dataset.picture) }));
}

nameForm.addEventListener("submit", event => {
    event.preventDefault();
    const name = nameField.value;
    if (!name.trim() || [...name].length > 80) {
        showNotice(t("Enter a name of 1–80 characters."));
        return;
    }
    dispatch({ type: "rename_self", name });
});

youtubeForm.addEventListener("submit", searchYoutube);

downloadForm.addEventListener("submit", event => {
    event.preventDefault();
    dispatch({ type: "download_and_queue", url: downloadUrl.value });
});

openDownloadDetails.addEventListener("click", () => downloadDetails.showModal());
dismissDownload.addEventListener("click", () => {
    if (rejectedDownload || downloadProgress?.status !== "succeeded") return;
    const hadFocus = document.activeElement === dismissDownload;
    rememberDownloadDismissal(String(downloadProgress.job_id));
    renderDownload();
    if (hadFocus) {
        document.querySelector('.bottom-nav [aria-current="page"], .host-navigation a[href="#youtube"]')
            ?.focus({ preventScroll: true });
    }
});
retryDownload.addEventListener("click", () => {
    if (downloadRetryIntent && dispatch(downloadRetryIntent)) downloadDetails.close();
});

const hostSessionControls = document.querySelector(".session-controls");
if (hostSessionControls) {
    new ResizeObserver(() => {
        document.documentElement.style.setProperty("--host-controls-height", `${hostSessionControls.offsetHeight}px`);
    }).observe(hostSessionControls);
}

for (let value = -6; value <= 6; value += 1) {
    const option = document.createElement("option");
    option.value = String(value);
    option.textContent = value > 0 ? `+${value}` : String(value);
    pitchControl.append(option);
}
for (let value = 75; value <= 125; value += 1) {
    const option = document.createElement("option");
    option.value = String(value);
    option.textContent = `${value}%`;
    tempoControl.append(option);
}

findLyrics.addEventListener("click", () => {
    if (!findLyrics.disabled && confirmedSubtitles && lyricQuery.value.trim()) {
        dispatch({ type: "find_lyrics", play_token: confirmedSubtitles.play_token, query: lyricQuery.value.trim() });
    }
});
lyricQuery.addEventListener("keydown", event => {
    if (event.key === "Enter") { event.preventDefault(); findLyrics.click(); }
});
chooseLyrics.addEventListener("click", () => {
    if (!chooseLyrics.disabled && confirmedSubtitles) {
        dispatch({ type: "choose_lyrics", play_token: confirmedSubtitles.play_token, candidate_id: Number(lyricCandidates.value) });
    }
});
subtitleSelect.addEventListener("change", () => {
    if (!subtitleSelect.disabled && confirmedSubtitles) {
        dispatch({ type: "select_subtitle", play_token: confirmedSubtitles.play_token, track_id: Number(subtitleSelect.value) });
    }
    renderSubtitles();
});

function adjustLyrics(offset) {
    if (confirmedLyrics && !lyricControl.hidden && !subtitleSelect.disabled) {
        dispatch({ type: "set_lyric_offset", play_token: confirmedLyrics.play_token,
            track_id: confirmedLyrics.track_id, offset_ms: offset });
    }
}
lyricEarlier.addEventListener("click", () => adjustLyrics(confirmedLyrics.offset_ms - 50));
lyricLater.addEventListener("click", () => adjustLyrics(confirmedLyrics.offset_ms + 50));
lyricReset.addEventListener("click", () => adjustLyrics(0));

pitchControl.addEventListener("change", () => {
    if (!pitchControl.disabled && confirmedTuning) {
        dispatch({ type: "set_pitch", play_token: confirmedTuning.play_token, semitones: Number(pitchControl.value) });
    }
    renderTuning();
});
tempoControl.addEventListener("change", () => {
    if (!tempoControl.disabled && confirmedTuning) {
        dispatch({ type: "set_tempo", play_token: confirmedTuning.play_token, percent: Number(tempoControl.value) });
    }
    renderTuning();
});

function adjustVideoOffset(offset) {
    if (confirmedTuning && !pitchControl.disabled) {
        dispatch({ type: "set_video_offset", play_token: confirmedTuning.play_token, offset_ms: offset });
    }
}
videoEarlier.addEventListener("click", () => adjustVideoOffset(confirmedTuning.video_offset_ms - 50));
videoLater.addEventListener("click", () => adjustVideoOffset(confirmedTuning.video_offset_ms + 50));
videoReset.addEventListener("click", () => adjustVideoOffset(0));

seek?.addEventListener("pointerdown", () => { seekGesture = seekRange?.play_token ?? null; });
seek?.addEventListener("pointercancel", () => { seekGesture = null; renderSeek(); });
seek?.addEventListener("pointerup", () => {
    // Native ranges may fire change after pointerup.
    requestAnimationFrame(() => {
        if (seekGesture === null) return;
        seekGesture = null;
        renderSeek();
    });
});
seek?.addEventListener("keydown", () => { seekGesture = null; });
seek?.addEventListener("input", () => {
    seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
});
seek?.addEventListener("change", () => {
    const token = seekGesture ?? seekRange?.play_token;
    const target = seek.valueAsNumber;
    seekGesture = null;
    if (!seek.disabled && token === seekRange?.play_token) {
        if (dispatch({ type: "seek", play_token: token, position_ms: target })) return;
    }
    renderSeek();
});

pause.addEventListener("click", () => dispatch({ type: view.playback.type === "paused" ? "resume" : "pause" }));
pick("confirm-delete-song")?.addEventListener("click", () => {
    if (!live || !deleteSongDialog.open || member?.role !== "host") return;
    deleteSongDialog.close();
    dispatch({ type: "delete_song", song_id: deleteSongDialog.dataset.songId }, revision);
});
pick("cancel-rename-song")?.addEventListener("click", () => renameSongDialog.close());
pick("rename-song-form")?.addEventListener("submit", event => {
    event.preventDefault();
    if (!live || !renameSongDialog.open || member?.role !== "host") return;
    const title = renameSongTitle.value;
    if (!title.trim() || new TextEncoder().encode(title).length > 251) {
        renameSongTitle.setCustomValidity(t("Enter a shorter, nonempty title."));
        renameSongTitle.reportValidity();
        return;
    }
    renameSongDialog.close();
    dispatch({ type: "rename_song", song_id: renameSongDialog.dataset.songId, title });
});
renameSongTitle?.addEventListener("input", () => renameSongTitle.setCustomValidity(""));
restart.addEventListener("click", () => dispatch({ type: "restart" }));
skip.addEventListener("click", () => dispatch({ type: "skip" }));
normalizationToggle?.addEventListener("change", () => dispatch({ type: "set_normalization", enabled: normalizationToggle.checked }));
joinQr?.addEventListener("click", () => dispatch({ type: "set_join_qr", visible: view?.join_qr !== true }));
rescan?.addEventListener("click", () => dispatch({ type: "rescan_library" }));
clearQueue?.addEventListener("click", () => clearQueueDialog.showModal());
pick("confirm-clear-queue")?.addEventListener("click", () => {
    if (!clearQueueDialog.open || clearQueue.disabled) return;
    clearQueueDialog.close();
    dispatch({ type: "clear_queue" }, revision);
});
volume.addEventListener("input", () => write(volumeValue, `${volume.value}%`));
volume.addEventListener("change", () => dispatch({ type: "set_volume", percent: Number(volume.value) }));
window.addEventListener("online", () => session.resync());

session.start();
