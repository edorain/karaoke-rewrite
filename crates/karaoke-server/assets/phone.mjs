import { createSessionClient } from "./session.mjs";
import { initializeLocalization } from "./localization.mjs";
import { createToast } from "./toast.mjs";
import { createQueueDrag } from "./queue-drag.mjs";
import { buildNormalizationRows } from "./normalization-controls.mjs";
import { describeOffset, downloadVideoId, formatPosition } from "./format.mjs";
import { createYoutube, youtubeLink } from "./youtube.mjs";
import { barCount, resamplePeaks } from "./waveform.mjs";

const t = initializeLocalization();

const pick = id => document.getElementById(id);
const connection = pick("connection");
const playerLabel = pick("now-playing-label");
const currentTitle = pick("current-title");
const currentSinger = pick("current-singer");
const playerIdle = pick("player-idle");
const playbackGroup = pick("playback-group");
const loopGroup = pick("loop-group");
const findTicket = pick("find-ticket");
const lineTicket = pick("line-ticket");
const time = pick("time");
const seek = pick("seek");
const seekDuration = pick("seek-duration");
const seekBack = pick("seek-back");
const seekForward = pick("seek-forward");
const sound = pick("sound");
const region = pick("region");
const wave = pick("wave");
const seekBubble = pick("seek-bubble");
const loopButton = pick("loop");
const loopBounds = pick("bounds");
const loopStart = pick("loop-start");
const loopEnd = pick("loop-end");
const loopStartTime = pick("loop-start-time");
const loopEndTime = pick("loop-end-time");
const tuningControls = pick("pitch-tempo");
const pitchValue = pick("pitch");
const tempoValue = pick("tempo");
const pitchDown = pick("pitch-down");
const pitchUp = pick("pitch-up");
const tempoDown = pick("tempo-down");
const tempoUp = pick("tempo-up");
const normalizationControl = pick("normalization-control");
const normalizationToggle = pick("normalization");
const normalizationStatus = pick("normalization-status");
const subtitleSelect = pick("subtitles");
const subtitleEmpty = pick("subtitle-empty");
const openFindLyrics = pick("open-find-lyrics");
const lyricsDialog = pick("lyrics-dialog");
const lyricControl = pick("lyric-timing-control");
const lyricQuery = pick("lyric-query");
const findLyrics = pick("find-lyrics");
const lyricSearchStatus = pick("lyric-search-status");
const lyricCandidateControl = pick("lyric-candidate-control");
const lyricCandidates = pick("lyric-candidates");
const chooseLyrics = pick("choose-lyrics");
const lyricOffset = pick("lyric-offset");
const lyricSteps = [["lyric-earlier-second", -1000], ["lyric-earlier", -50], ["lyric-later", 50], ["lyric-later-second", 1000]]
    .map(([id, step]) => [pick(id), step]);
const lyricReset = pick("lyric-reset");
const videoTiming = pick("video-timing-control");
const videoOffset = pick("video-offset");
const videoEarlier = pick("video-earlier");
const videoLater = pick("video-later");
const videoReset = pick("video-reset");
const pause = pick("pause");
const pauseIcon = pause.querySelector("use");
const restart = pick("restart");
const skip = pick("skip");
const volume = pick("volume");
const volumeValue = pick("volume-value");
const rescan = pick("rescan");
const sessionSheet = pick("session-sheet");
const profileButton = pick("profile");
const profileRole = pick("profile-role");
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
const noticeText = pick("notice-text");
const noticeAction = pick("notice-action");
const noticeClose = pick("notice-close");
const songTitles = new Map();
let skippedTitle = "";
const queueRows = pick("queue-entries");
const queueCount = pick("queue-count");
const queueEmpty = pick("queue-empty");
const entryDialog = pick("entry-dialog");
const entryTitle = pick("entry-title");
const entryUp = pick("entry-up");
const entryDown = pick("entry-down");
const entryRemove = pick("entry-remove");
const clearQueue = pick("clear-queue");
const clearQueueDialog = pick("clear-queue-dialog");
const search = pick("search");
const searchClear = pick("search-clear");
const librarySort = pick("library-sort");
const libraryFolder = pick("library-folder");
const libraryCount = pick("library-count");
const librarySummary = pick("library-summary");
const songs = pick("songs");
const deleteSongDialog = pick("delete-song-dialog");
const deleteSongTarget = pick("delete-song-target");
const renameSongDialog = pick("rename-song-dialog");
const renameSongTitle = pick("rename-song-title");
const libraryStatus = pick("library-status");
const instrumentalAvailability = pick("instrumental-availability");
const queueSeparator = pick("queue-separator");
const currentInstrumental = pick("current-instrumental");
const originalAudio = pick("audio-original");
const instrumentalAudio = pick("audio-instrumental");
const audioBand = pick("audio-band");
const instrumentalAudioStatus = pick("audio-instrumental-status");
const audioAuto = pick("audio-auto");
const audioAutoSwitch = pick("audio-auto-switch");
const instrumentalShortLabels = { waiting: t("Waiting"), preparing: t("Preparing"), failed: t("Couldn’t prepare") };
const instrumentalLabels = {
    waiting: t("Waiting to prepare"),
    preparing: t("Preparing instrumental"),
    ready: t("Instrumental ready"),
    failed: t("Couldn’t prepare instrumental"),
};
const more = pick("load-more");
const youtube = pick("youtube");
const youtubeHeading = pick("youtube-heading");
const youtubeTerm = pick("youtube-term");
const youtubeAvailability = pick("youtube-availability");
const youtubeSearch = pick("youtube-search");
const youtubeStatus = pick("youtube-status");
const youtubeResults = pick("youtube-results");
const downloadQuality = pick("download-quality");
const downloadCaptions = pick("download-captions");
const downloadQualityNames = { best: t("Best available"), up_to_720p: t("Up to 720p"), up_to_360p: t("Up to 360p") };
const downloadForm = pick("download-form");
const downloadSubmit = pick("download-submit");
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
pick("foreground-handle").dataset.closeLabel = t("Return to Songs and Queue");

let live = false;
let view = null;
let member = null;
let revision = null;
let nextOffset = null;
let libraryRevision = null;
let instrumentals = null;
let audioSelection = null;
let seekRange = null;
let confirmedTuning = null;
let confirmedLoop = null;
let confirmedSubtitles = null;
let confirmedLyrics = null;
let lyricRetrieval = null;
let lyricQueryToken = null;
let downloadsAvailable = false;
let selectedEntry = null;

let normalization = null;
let normalizationSettings = null;
const normalizationAdvanced = pick("normalization-advanced");
const normalizationReset = pick("normalization-reset");
const normalizationParameters = pick("normalization-parameters");
const normalizationRows = buildNormalizationRows(normalizationParameters, {
    t,
    send: (parameter, value) => dispatch({ type: "set_normalization_parameter", parameter, value }),
});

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
// Loudness outlines of the current load by audio variant, from the server.
let waveforms = null;
let waveSource = null;
let waveBars = [];
let searchTimer = null;
let browseRequest = null;
let committedName = "";
let downloadProgress = null;
let downloadCopy = null;
let rejectedDownload = null;
let rejectionCount = 0;
let downloadRetryIntent = null;
// A download outcome is shown once in the toast. The tab remembers the last outcome the
// participant has seen (a success that was shown, or a failure they closed), so reconnects and
// reloads do not repeat it.
const seenDownloadKey = "karaoke.seenDownload";
let seenDownload = null;
let shownDownload = null;
try {
    seenDownload = sessionStorage.getItem(seenDownloadKey);
} catch {
    // Keep the memory in this page when browser storage is unavailable.
}


function write(element, value) {
    if (element.textContent !== value) element.textContent = value;
}

const showNotice = createToast({
    notice,
    text: noticeText,
    action: noticeAction,
    close: noticeClose,
    actions: {
        queue: { label: t("Queue"), go: "line", ms: 4500 },
        undoSkip: { label: t("Undo"), run: () => { showNotice(""); dispatch({ type: "undo_skip" }); }, ms: 8000 },
        downloadAdded: { label: t("Queue"), go: "line", ms: 4500 },
        downloadIssue: {
            label: t("Details"),
            tone: "error",
            run: () => downloadDetails.showModal(),
            onClose: () => rememberDownloadSeen(downloadKey()),
            ms: null,
        },
    },
});

function showAccepted(intent) {
    if (intent.type === "add_to_queue") {
        const title = songTitles.get(intent.song_id) ?? intent.song_id;
        showNotice(t("Added · {title}", { title }), "queue");
    } else if (intent.type === "request_download_and_queue") {
        showNotice(t("Downloading · In queue"), "queue");
    } else if (intent.type === "skip") {
        showNotice(skippedTitle ? t("Skipped · {title}", { title: skippedTitle }) : t("Skipped"), "undoSkip");
    }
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
    // A requested download leaves the search empty, ready for the next song.
    if (sent && intent.type === "download_and_queue") setSearch("");
    return sent;
}

function describeDownloadCopy(copy) {
    return [
        copy.video_id && t("YouTube video {id}", { id: copy.video_id }),
        downloadQualityNames[copy.quality],
        copy.captions ? t("Creator captions") : t("Captions off"),
    ].filter(Boolean).join(" · ");
}


function downloadKey() {
    if (rejectedDownload) return rejectedDownload.key;
    return downloadProgress ? `${downloadProgress.job_id}:${downloadProgress.status}` : null;
}

function renderDownload() {
    const status = downloadProgress?.status;
    const message = rejectedDownload?.message ?? downloadMessages[status] ?? "";
    const copy = rejectedDownload?.copy ?? downloadCopy;
    const hasIssue = Boolean(rejectedDownload || downloadIssues.has(status));
    const succeeded = !rejectedDownload && status === "succeeded";
    downloadRetryIntent = rejectedDownload ? rejectedDownload.retry : null;
    if (!rejectedDownload && copy && (status === "failed" || status === "timed_out")) {
        downloadRetryIntent = {
            type: "request_download_and_queue",
            url: `https://youtu.be/${copy.video_id}`,
            quality: copy.quality,
            captions: copy.captions,
        };
    }
    write(downloadDescription, copy ? `${message} ${describeDownloadCopy(copy)}` : message);
    retryDownload.hidden = !downloadRetryIntent;
    if (!hasIssue && downloadDetails.open) downloadDetails.close();
    const key = downloadKey();
    if ((succeeded || hasIssue) && key !== shownDownload && key !== seenDownload) {
        shownDownload = key;
        showNotice(message, succeeded ? "downloadAdded" : "downloadIssue");
        if (succeeded) rememberDownloadSeen(key);
    }
    syncDownloadControls();
}

function rememberDownloadSeen(key) {
    if (!key || key.startsWith("rejected:")) return;
    seenDownload = key;
    try {
        sessionStorage.setItem(seenDownloadKey, key);
    } catch {
        // The current page still remembers it.
    }
}

function syncDownloadControls() {
    const active = ["pending", "running"].includes(downloadProgress?.status);
    const disabled = !live || !downloadsAvailable || active;
    downloadSubmit.disabled = disabled;
    retryDownload.disabled = disabled;
    for (const action of youtubeResults.querySelectorAll("button")) action.disabled = disabled;
}


function singerName(id) {
    return view?.singers.find(singer => singer.client_id === id)?.name ?? "";
}

function isHost() {
    return member?.role === "host";
}


function playable() {
    return live && ["playing", "paused"].includes(view?.playback.type);
}

function syncControls() {
    const phase = view?.playback.type;
    joinQrControl.hidden = view?.join_qr === undefined;
    joinQr.disabled = !live || joinQrControl.hidden || phase === "idle";
    joinQr.setAttribute("aria-pressed", String(phase === "idle" || view?.join_qr === true));
    write(joinQrStatus, phase === "idle" ? t("The join QR is shown while the TV is idle.") : t("Let new guests scan the QR code during playback."));
    renderAudio();
    renderTuning();
    renderSubtitles();
    renderNormalization();
    renderSeek();
    pause.disabled = !live || (phase !== "playing" && phase !== "paused");
    restart.disabled = !live || !phase || phase === "idle";
    skip.disabled = restart.disabled;
    volume.disabled = !live;
    nameField.disabled = !live;
    saveName.disabled = !live;
    for (const choice of pictureChoices) choice.disabled = !live;
    rescan.hidden = !isHost();
    rescan.disabled = !live;
    clearQueue.disabled = !live || !view?.pending.length;
    if (clearQueue.disabled && clearQueueDialog.open) clearQueueDialog.close();
    search.disabled = !live;
    librarySort.disabled = !live;
    libraryFolder.disabled = !live;
    more.disabled = !live || browseRequest !== null;
    syncDownloadControls();
    if (!live) {
        queueDrag.cancel();
        for (const handle of queueRows.querySelectorAll(".queue-drag-handle")) handle.draggable = false;
        for (const dialog of [renameSongDialog, deleteSongDialog, entryDialog, lyricsDialog]) {
            if (dialog.open) dialog.close();
        }
        for (const action of document.querySelectorAll(".row-actions button")) action.disabled = true;
    }
}

function loopActive() {
    return Boolean(confirmedLoop?.range) && confirmedLoop.play_token === seekRange?.play_token;
}

function currentPeaks() {
    if (!seekRange || waveforms?.play_token !== seekRange.play_token) return null;
    const mode = audioSelection?.play_token === seekRange.play_token ? audioSelection.mode : "original";
    return waveforms.modes.get(mode) ?? null;
}

function layoutWave(peaks) {
    if (!peaks) {
        wave.hidden = true;
        delete sound.dataset.wave;
        waveSource = null;
        waveBars = [];
        return;
    }
    const count = barCount(sound.clientWidth || 330);
    if (peaks !== waveSource || count !== waveBars.length) {
        waveBars = resamplePeaks(peaks, count).map(height => {
            const bar = document.createElement("i");
            bar.style.height = `${8 + 0.9 * height}%`;
            return bar;
        });
        wave.replaceChildren(...waveBars);
        waveSource = peaks;
    }
    wave.hidden = false;
    sound.dataset.wave = "";
}

// Played bars, then those a drag would skip ahead over or back across.
function paintWave(position, shown, duration) {
    const count = waveBars.length;
    waveBars.forEach((bar, index) => {
        const at = (index + 0.5) * duration / count;
        const state = at < Math.min(position, shown) ? "played" : at < shown ? "ahead" : at < position ? "behind" : "";
        if (bar.className !== state) bar.className = state;
    });
}

function renderSeek() {
    const ranged = playable() && Boolean(seekRange);
    seek.disabled = !ranged;
    seekBack.disabled = !ranged;
    seekForward.disabled = !ranged;
    loopGroup.hidden = !ranged || !confirmedTuning;
    write(seekDuration, ranged ? formatPosition(seekRange.duration_ms) : "");
    const position = view?.playback.position_ms ?? 0;
    const shown = seekGesture === null ? position : seek.valueAsNumber;
    write(time, view?.playback.type === "loading" ? t("Loading") : formatPosition(shown) || "0:00");
    seekBubble.hidden = !ranged || seekGesture === null;
    if (!ranged) {
        sound.style.setProperty("--head", "0%");
        layoutWave(null);
        region.hidden = true;
        loopBounds.hidden = true;
        loopButton.disabled = true;
        loopButton.setAttribute("aria-pressed", "false");
        write(loopButton, t("Loop last 10s"));
        return;
    }
    const duration = seekRange.duration_ms;
    const max = duration - 1;
    seek.step = max >= 1000 ? "1000" : "1";
    seek.max = String(max);
    if (seekGesture === null) {
        seek.value = String(position);
        seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
    }
    sound.style.setProperty("--head", `${Math.min(100, 100 * shown / duration)}%`);
    layoutWave(currentPeaks());
    paintWave(position, shown, duration);
    const looping = loopActive();
    const changing = Boolean(confirmedLoop?.changing) || Boolean(confirmedTuning?.changing);
    loopButton.disabled = changing || (!looping && duration < 1000);
    loopButton.setAttribute("aria-pressed", String(looping));
    write(loopButton, looping ? t("End loop") : t("Loop last 10s"));
    region.hidden = !looping;
    loopBounds.hidden = !looping;
    if (looping) {
        const { start_ms: start, end_ms: end } = confirmedLoop.range;
        region.style.left = `${100 * start / duration}%`;
        region.style.width = `${100 * (end - start) / duration}%`;
        for (const [slider, value, label] of [[loopStart, start, loopStartTime], [loopEnd, end, loopEndTime]]) {
            slider.max = String(duration);
            slider.step = "1000";
            slider.disabled = changing;
            if (document.activeElement !== slider) slider.value = String(value);
            write(label, formatPosition(Number(slider.value)));
        }
    }
}

function seekTo(position) {
    if (!playable() || !seekRange) return false;
    const target = Math.max(0, Math.min(Math.round(position), seekRange.duration_ms - 1));
    return dispatch({ type: "seek", play_token: seekRange.play_token, position_ms: target });
}

function setLoop(start, end) {
    if (!playable() || !seekRange) return;
    const duration = seekRange.duration_ms;
    const last = Math.max(0, Math.min(Math.round(end), duration));
    const first = Math.max(0, Math.min(Math.round(start), last - 1000));
    if (last - first < 1000) {
        showNotice(t("A practice loop needs at least one second."));
        renderSeek();
        return;
    }
    dispatch({ type: "set_practice_loop", play_token: seekRange.play_token, start_ms: first, end_ms: last });
}

function ticket(element, current) {
    const ready = view.pending.filter(entry => !entry.downloading);
    const mine = ready.findIndex(entry => entry.singer_id === member.clientId);
    let label;
    let title;
    let detail;
    let stamp = null;
    element.dataset.go = "line";
    if (!current && view.pending.some(entry => entry.downloading)) {
        element.replaceChildren(t("Downloading your song · View queue ›"));
        return;
    }
    if (current && current.singer_id === member.clientId) {
        element.dataset.go = "sing";
        [label, title, detail] = [t("Your turn"), current.title, t("Adjust this song ›")];
    } else if (mine < 0 || element === lineTicket) {
        if (element === lineTicket) element.dataset.go = "sing";
        const paused = view.playback.type === "paused";
        label = current ? `${paused ? t("Paused") : t("On the mic")} · ${singerName(current.singer_id)}` : t("On the mic");
        title = current ? current.title : t("Room is quiet");
        detail = current ? (element === lineTicket ? t("Adjust ›") : t("View queue ›")) : t("Pick the first song");
    } else {
        label = t("Your next song");
        title = ready[mine].title;
        detail = mine ? t("After {singer}", { singer: singerName(ready[mine - 1].singer_id) }) : t("Get ready to sing");
        stamp = [mine ? String(mine) : t("Next"), mine ? t("ahead") : t("up")];
    }
    const text = document.createElement("span");
    text.className = "grow";
    const labelElement = document.createElement("span");
    labelElement.className = "label";
    labelElement.textContent = label;
    const titleElement = document.createElement("strong");
    titleElement.textContent = title;
    const detailElement = document.createElement("small");
    detailElement.textContent = detail;
    text.append(labelElement, titleElement, detailElement);
    element.replaceChildren(text);
    if (stamp) {
        const stampElement = document.createElement("span");
        stampElement.className = "stamp";
        const number = document.createElement("b");
        number.textContent = stamp[0];
        stampElement.append(number, stamp[1]);
        element.append(stampElement);
    }
}

function render(model, identity) {
    const previous = view;
    const previousMember = member;
    view = model.state;
    member = identity;
    revision = model.revision;
    document.body.dataset.role = identity.role;
    write(profileRole, identity.role === "host" ? t("Host") : t("Guest"));
    if (clearQueueDialog.open && previous?.pending !== view.pending) {
        clearQueueDialog.close();
        showNotice(t("The queue changed. Review it before clearing."));
    }
    if (entryDialog.open && !view.pending.some(entry => entry.entry_id === selectedEntry)) entryDialog.close();
    const current = view.playback.entry;
    const loading = view.playback.type === "loading";
    const paused = view.playback.type === "paused";
    write(playerLabel, !current ? t("Room is quiet") : loading ? t("Loading") : paused ? t("Paused") : t("Now playing"));
    write(currentTitle, current?.title ?? t("Ready to sing?"));
    write(currentSinger, current ? t("{singer} on the mic", { singer: singerName(current.singer_id) }) : t("Pick a song"));
    currentInstrumental.dataset.instrumentalSong = current?.song_id ?? "";
    renderInstrumental(currentInstrumental);
    playerIdle.hidden = Boolean(current);
    playbackGroup.hidden = !current;
    if (!current || (loading && previous?.playback !== view.playback)) {
        seekRange = null;
        confirmedTuning = null;
        confirmedLoop = null;
        confirmedSubtitles = null;
        confirmedLyrics = null;
        lyricRetrieval = null;
        lyricQueryToken = null;
    }
    const pauseLabel = paused ? t("Resume") : t("Pause");
    pause.setAttribute("aria-label", pauseLabel);
    pauseIcon.setAttribute("href", paused ? "#i-play" : "#i-pause");

    if (previous?.volume !== view.volume) {
        if (view.volume !== null) volume.value = String(view.volume);
        write(volumeValue, view.volume === null ? "—" : `${view.volume}%`);
    }

    const name = singerName(identity.clientId);
    if (name !== committedName || previousMember?.clientId !== identity.clientId) {
        committedName = name;
        nameField.value = name;
        write(profileName, name);
    }
    const picture = view.singers.find(singer => singer.client_id === identity.clientId)?.picture ?? 0;
    profilePicture.dataset.picture = String(picture);
    profilePicture.querySelector("use").setAttribute("href", picture ? `#picture-${picture}` : "#i-person");
    for (const choice of pictureChoices) choice.setAttribute("aria-pressed", String(Number(choice.dataset.picture) === picture));

    findTicket.hidden = Boolean(search.value.trim());
    ticket(findTicket, current);
    lineTicket.hidden = !current;
    if (current) ticket(lineTicket, current);

    if (previous?.pending !== view.pending || previous?.singers !== view.singers || previousMember?.role !== member.role
        || previousMember?.clientId !== member.clientId) {
        renderQueue();
    }
    if (previousMember && previousMember.role !== member.role) void browse();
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
    const active = playable() && Boolean(confirmedTuning);
    tuningControls.hidden = !active;
    videoTiming.hidden = !active;
    const disabled = !active || confirmedTuning.changing;
    const semitones = confirmedTuning?.semitones ?? 0;
    const tempo = confirmedTuning?.tempo_percent ?? 100;
    write(pitchValue, semitones > 0 ? `+${semitones}` : String(semitones));
    write(tempoValue, `${tempo}%`);
    pitchDown.disabled = disabled || semitones <= -6;
    pitchUp.disabled = disabled || semitones >= 6;
    tempoDown.disabled = disabled || tempo <= 75;
    tempoUp.disabled = disabled || tempo >= 125;
    const offset = confirmedTuning?.video_offset_ms ?? 0;
    videoEarlier.disabled = disabled || offset <= -2000;
    videoLater.disabled = disabled || offset >= 2000;
    videoReset.disabled = disabled || offset === 0;
    write(videoOffset, describeOffset(offset, t));
}

function renderSubtitles() {
    renderLyricRetrieval();
    const active = playable() && Boolean(confirmedSubtitles) && confirmedSubtitles.tracks.length > 0;
    subtitleSelect.hidden = !active;
    subtitleEmpty.hidden = active || !playable();
    subtitleSelect.disabled = !active || confirmedSubtitles.changing;
    const lyricsActive = active && confirmedLyrics && confirmedSubtitles.selected !== 0
        && confirmedLyrics.play_token === confirmedSubtitles.play_token
        && confirmedLyrics.track_id === confirmedSubtitles.selected;
    lyricControl.hidden = !lyricsActive;
    const offset = confirmedLyrics?.offset_ms ?? 0;
    for (const [control, step] of lyricSteps) {
        control.disabled = !lyricsActive || subtitleSelect.disabled || (step < 0 ? offset + step < -15000 : offset + step > 15000);
    }
    lyricReset.disabled = !lyricsActive || subtitleSelect.disabled || offset === 0;
    write(lyricOffset, describeOffset(offset, t));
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

function row(title, subtitle, actions, song, subtitleClass = "") {
    const item = document.createElement("li");
    item.className = "row";
    const text = document.createElement("span");
    text.className = "row-text";
    const heading = document.createElement("strong");
    heading.textContent = title;
    text.append(heading);
    if (subtitle) {
        const details = document.createElement("small");
        details.textContent = subtitle;
        if (subtitleClass) details.className = subtitleClass;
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
    item.append(text, controls);
    return item;
}

function renderLyricRetrieval() {
    const token = confirmedSubtitles?.play_token;
    const active = live && token != null && ["playing", "paused"].includes(view?.playback.type);
    openFindLyrics.disabled = !active;
    if (!active) {
        if (lyricsDialog.open) lyricsDialog.close();
        return;
    }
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


function renderAudio() {
    const current = view?.playback.entry;
    const mode = audioSelection?.mode ?? "original";
    const status = current ? instrumentals?.get(current.song_id) ?? "waiting" : "";
    const ready = status === "ready";
    const available = view?.playback.type === "playing" || view?.playback.type === "paused";
    const disabled = !live || !available || !audioSelection || audioSelection.switching;
    audioBand.hidden = !live || !current || instrumentals === null;
    originalAudio.disabled = disabled;
    instrumentalAudio.disabled = disabled || !ready;
    originalAudio.setAttribute("aria-pressed", String(mode === "original"));
    instrumentalAudio.setAttribute("aria-pressed", String(mode === "instrumental"));
    instrumentalAudioStatus.hidden = ready || !status;
    write(instrumentalAudioStatus, instrumentalShortLabels[status] ?? "");
    // While the instrumental is still being made, the room can ask to switch over once it is ready.
    audioAuto.hidden = ready || status === "failed" || !status;
    audioAutoSwitch.checked = audioSelection?.preference === "instrumental";
    audioAutoSwitch.disabled = disabled;
}

function selectAudio(mode) {
    if (audioSelection && (mode === "original" || audioSelection.mode !== mode)) {
        dispatch({ type: "select_audio", mode, play_token: audioSelection.play_token });
    }
}

function renderQueueSeparator() {
    if (!isHost() || !live || !view) {
        queueSeparator.hidden = true;
        return;
    }
    const counts = { waiting: 0, preparing: 0, ready: 0, failed: 0 };
    for (const entry of view.pending) {
        const status = instrumentals?.get(entry.song_id) ?? "waiting";
        if (status in counts) counts[status] += 1;
    }
    const text = instrumentals === null
        ? t("Vocal separator unavailable on this host")
        : view.pending.length
            ? t("Vocal separator: {ready} ready, {preparing} preparing, {waiting} waiting, {failed} failed", counts)
            : t("Vocal separator idle");
    write(queueSeparator, text);
    queueSeparator.hidden = false;
}

function refreshInstrumentals(song) {
    renderQueueSeparator();
    instrumentalAvailability.hidden = !live || instrumentals !== null;
    renderAudio();
    for (const element of document.querySelectorAll("[data-instrumental-song]")) {
        if (song === undefined || song === element.dataset.instrumentalSong) renderInstrumental(element);
    }
}


const queueDrag = createQueueDrag({
    rows: queueRows,
    t,
    isLive: () => live,
    pending: () => view?.pending ?? [],
    reorder: (entry, after) => dispatch({ type: "reorder", entry, after }, revision),
});


function openEntry(entry) {
    selectedEntry = entry.entry_id;
    write(entryTitle, entry.title);
    const index = view.pending.findIndex(pending => pending.entry_id === entry.entry_id);
    entryUp.hidden = index < 1;
    entryDown.hidden = index + 1 >= view.pending.length;
    entryDialog.showModal();
}

function renderQueue() {
    const previousPositions = queueDrag.positions();
    const focused = document.activeElement;
    const focusedRow = focused?.closest("li[data-entry-id]");
    const restoreFocus = focusedRow && queueRows.contains(focusedRow);
    const focusedIndex = restoreFocus ? [...queueRows.children].indexOf(focusedRow) : -1;
    queueDrag.cancel();
    const pending = view.pending;
    const first = pending.findIndex(entry => !entry.downloading);
    const entries = pending.map((entry, index) => {
        const edit = document.createElement("button");
        edit.type = "button";
        edit.className = "soft";
        edit.textContent = t("Edit");
        edit.disabled = !live;
        edit.setAttribute("aria-haspopup", "dialog");
        edit.setAttribute("aria-label", t("Edit {title}", { title: entry.title }));
        edit.addEventListener("click", () => openEntry(entry));
        const actions = [edit];
        const own = entry.singer_id === member.clientId;
        const item = row(entry.title, queueSubtitle(entry), actions, entry.song_id, own ? "mine" : "");
        const number = document.createElement("span");
        number.className = "num";
        number.textContent = String(index + 1);
        item.prepend(number);
        if (index === first) {
            const label = document.createElement("span");
            label.className = "label";
            label.textContent = t("Next to sing");
            item.querySelector(".row-text").prepend(label);
        }
        item.dataset.entryId = String(entry.entry_id);
        if (pending.length > 1) queueDrag.enable(item, entry);
        return item;
    });
    queueRows.replaceChildren(...entries);
    queueDrag.animate(entries, previousPositions);
    if (restoreFocus) {
        const sameRow = entries.find(item => item.dataset.entryId === focusedRow.dataset.entryId);
        const target = sameRow ?? entries[Math.min(focusedIndex, entries.length - 1)];
        (target?.querySelector("button:enabled") ?? pick("queue-heading")).focus();
    }
    write(queueCount, pending.length ? `(${pending.length})` : "");
    write(queueEmpty, t("The queue is empty."));
    queueEmpty.hidden = pending.length > 0;
    renderQueueSeparator();
}

function queueSubtitle(entry) {
    const singer = entry.singer_id === member.clientId ? t("You") : singerName(entry.singer_id);
    return entry.downloading ? `${singer} · ${t("Downloading")}` : singer;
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


function renderNormalization() {
    if (!normalizationControl) return;
    normalizationControl.hidden = !normalization;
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
        songTitles.set(song.song_id, song.title);
        const actions = [
            button(t("+ Add"), { type: "add_to_queue", song_id: song.song_id }, t("Add {title}", { title: song.title }), "add-song add"),
        ];
        if (isHost()) actions.unshift(renameButton(song), deleteButton(song));
        const item = row(song.title, "", actions, song.song_id);
        if (isHost()) {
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
    librarySummary.hidden = songs.children.length === 0;
    write(libraryCount, t("{count} songs", { count: songs.children.length }) + (nextOffset === null ? "" : "+"));
    if (page.status === "failed") write(libraryStatus, t("The latest scan failed. Previous results are still available."));
    else if (page.status === "starting") write(libraryStatus, t("Scanning the library…"));
    else if (page.status === "not_configured") write(libraryStatus, t("The host has yet to set a song folder."));
    else if (page.warning_count) write(libraryStatus, t("{count} paths skipped during the scan.", { count: page.warning_count }));
    else write(libraryStatus, songs.children.length ? "" : search.value.trim() ? t("No library match") : t("No songs found."));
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
        renderYoutube();
    } catch {
        if (!request.signal.aborted) write(libraryStatus, t("Search unavailable. Try again."));
    } finally {
        if (browseRequest === request) {
            browseRequest = null;
            more.disabled = !live;
        }
    }
}


const youtubeView = createYoutube({
    t,
    search,
    elements: {
        youtube,
        heading: youtubeHeading,
        term: youtubeTerm,
        availability: youtubeAvailability,
        searchButton: youtubeSearch,
        status: youtubeStatus,
        results: youtubeResults,
        downloadForm,
        downloadSubmit,
    },
    isLive: () => live,
    downloadsAvailable: () => downloadsAvailable,
    libraryHasResults: () => songs.children.length > 0,
    authorizationHeaders: () => session.authorizationHeaders(),
    resultRow: ({ title, url }) => row(title, "YouTube", [
        button(t("Download & queue"), { type: "download_and_queue", url }, t("Download {title} and add it to the queue", { title }), "add"),
    ]),
    afterResults: () => syncControls(),
});

function renderYoutube() {
    youtubeView.render();
    syncDownloadControls();
}

function resetYoutube() {
    youtubeView.reset();
    syncDownloadControls();
}


const lanHost = location.pathname === "/host";
const localHost = document.body.classList.contains("local-host");
const joinPrompt = lanHost || document.body.classList.contains("guest-phone") ? pick("join-prompt") : null;
const hostAccess = pick("host-access");
pick("return-guest").hidden = !lanHost;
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
        hostAccess.hidden = !live || lanHost || localHost;
        if (joinPrompt && status === "Join required" && !joinPrompt.open) joinPrompt.showModal();
        if (live && joinPrompt?.open) joinPrompt.close();
        connection.dataset.live = String(live);
        write(connection, t(status));
        if (!live) {
            instrumentals = null;
            audioSelection = null;
            seekRange = null;
            confirmedTuning = null;
            confirmedLoop = null;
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
            browseRequest?.abort();
            if (downloadJobs) downloadJobs.hidden = true;
        }
        refreshInstrumentals();
        resetYoutube();
        syncControls();
    },
    onNotice: message => showNotice(t(message)),
    onAccepted: showAccepted,
    onNewSession() {
        // Job IDs start again in a new server session.
        seenDownload = null;
        shownDownload = null;
        try {
            sessionStorage.removeItem(seenDownloadKey);
        } catch {
            // Nothing stored.
        }
        downloadProgress = null;
        downloadCopy = null;
        rejectedDownload = null;
        renderDownload();
    },
    onRejected(reason, intent) {
        if (["set_normalization_parameter", "reset_normalization"].includes(intent?.type)) renderNormalizationSettings();
        if (["seek", "set_practice_loop", "clear_practice_loop"].includes(intent?.type)) renderSeek();
        if (["select_subtitle", "set_lyric_offset"].includes(intent?.type)) renderSubtitles();
        if (intent?.type === "select_audio") renderAudio();
        if (intent?.type === "undo_skip") {
            showNotice(t("Couldn’t undo the skip. The next song has already moved on."));
            return true;
        }
        if (["set_pitch", "set_tempo", "set_video_offset"].includes(intent?.type)) renderTuning();
        if (intent?.type !== "request_download_and_queue") return false;
        rejectedDownload = {
            key: `rejected:${++rejectionCount}`,
            message: downloadRejectionMessages[reason] ?? t("Couldn’t request the download."),
            copy: { ...intent, video_id: downloadVideoId(intent.url) },
            retry: ["download_queue_full", "busy", "conflict"].includes(reason) ? intent : null,
        };
        renderDownload();
        return true;
    },
    onCatalog() {
        if (deleteSongDialog.open) {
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
            renderSeek();
        } else if (frame.type === "practice_loop") {
            confirmedLoop = frame;
            renderSeek();
        } else if (frame.play_token === confirmedTuning?.play_token) {
            showNotice(t("Couldn’t change the shared playback settings."));
        }
    },
    onSeek(frame) {
        if (frame.type === "seek_range") {
            seekRange = frame;
            renderSeek();
        } else if (frame.type === "waveform") {
            if (waveforms?.play_token !== frame.play_token) waveforms = { play_token: frame.play_token, modes: new Map() };
            waveforms.modes.set(frame.mode, frame.peaks);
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
            renderSeek();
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
                downloadsAvailable = true;
                renderYoutube();
                break;
            case "download_status":
                if (frame.job_id !== downloadProgress?.job_id || frame.status !== downloadProgress?.status) {
                    rejectedDownload = null;
                    downloadCopy = null;
                }
                downloadProgress = frame;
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
audioAutoSwitch.addEventListener("change", () => {
    if (!audioSelection || !dispatch({ type: "select_audio", mode: audioAutoSwitch.checked ? "instrumental" : "original", play_token: audioSelection.play_token })) renderAudio();
});

function setSearch(value) {
    search.value = value;
    search.dispatchEvent(new Event("input"));
}

search.addEventListener("input", () => {
    searchClear.hidden = !search.value;
    clearTimeout(searchTimer);
    browseRequest?.abort();
    nextOffset = null;
    songs.replaceChildren();
    more.hidden = true;
    findTicket.hidden = Boolean(search.value.trim()) || !view;
    write(libraryStatus, t("Searching…"));
    resetYoutube();
    searchTimer = setTimeout(() => browse(), 180);
});
// With the keyboard up, the search hides the brand row, heading and tab bar so results get the room.
// A keyboard counts as up when the visible viewport has shrunk well below its tallest height. Showing
// them again waits a moment, so the layout does not move under a finger that just left the field.
let tallestViewport = 0;
let searchingTimer = null;
function updateSearching() {
    const viewport = globalThis.visualViewport;
    const height = viewport?.height ?? innerHeight;
    tallestViewport = Math.max(tallestViewport, height);
    const keyboard = viewport ? height < tallestViewport * 0.8 : true;
    const searching = document.activeElement === search && keyboard;
    clearTimeout(searchingTimer);
    if (searching) document.body.dataset.searching = "";
    else if ("searching" in document.body.dataset) searchingTimer = setTimeout(() => delete document.body.dataset.searching, 250);
}
search.addEventListener("focus", updateSearching);
search.addEventListener("blur", updateSearching);
globalThis.visualViewport?.addEventListener("resize", updateSearching);
addEventListener("orientationchange", () => { tallestViewport = 0; });
searchClear.addEventListener("click", () => {
    setSearch("");
    search.focus();
});
pick("search-form").addEventListener("submit", event => {
    event.preventDefault();
    search.blur();
});
librarySort.addEventListener("change", () => browse());
libraryFolder.addEventListener("change", () => browse());
more.addEventListener("click", () => {
    if (nextOffset !== null) browse(nextOffset);
});

for (const choice of pictureChoices) {
    choice.addEventListener("click", () => dispatch({ type: "select_picture", picture: Number(choice.dataset.picture) }));
}
profileButton.addEventListener("click", () => sessionSheet.showModal());
nameForm.addEventListener("submit", event => {
    event.preventDefault();
    const name = nameField.value;
    if (!name.trim() || [...name].length > 80) {
        showNotice(t("Enter a name of 1–80 characters."));
        return;
    }
    dispatch({ type: "rename_self", name });
});

youtubeSearch.addEventListener("click", () => void youtubeView.search().then(syncDownloadControls));
downloadSubmit.addEventListener("click", () => {
    const link = youtubeLink(search.value);
    if (link) dispatch({ type: "download_and_queue", url: link });
});

retryDownload.addEventListener("click", () => {
    if (downloadRetryIntent && dispatch(downloadRetryIntent)) downloadDetails.close();
});

function tune(intent) {
    if (confirmedTuning && !confirmedTuning.changing && playable()) {
        dispatch({ ...intent, play_token: confirmedTuning.play_token });
    }
}
pitchDown.addEventListener("click", () => tune({ type: "set_pitch", semitones: confirmedTuning.semitones - 1 }));
pitchUp.addEventListener("click", () => tune({ type: "set_pitch", semitones: confirmedTuning.semitones + 1 }));
tempoDown.addEventListener("click", () => tune({ type: "set_tempo", percent: Math.max(75, confirmedTuning.tempo_percent - 5) }));
tempoUp.addEventListener("click", () => tune({ type: "set_tempo", percent: Math.min(125, confirmedTuning.tempo_percent + 5) }));
videoEarlier.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: confirmedTuning.video_offset_ms - 50 }));
videoLater.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: confirmedTuning.video_offset_ms + 50 }));
videoReset.addEventListener("click", () => tune({ type: "set_video_offset", offset_ms: 0 }));

openFindLyrics.addEventListener("click", () => {
    renderLyricRetrieval();
    lyricsDialog.showModal();
});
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
            track_id: confirmedLyrics.track_id, offset_ms: Math.max(-15000, Math.min(15000, offset)) });
    }
}
for (const [control, step] of lyricSteps) {
    control.addEventListener("click", () => adjustLyrics(confirmedLyrics.offset_ms + step));
}
lyricReset.addEventListener("click", () => adjustLyrics(0));

seek.addEventListener("pointerdown", () => { seekGesture = seekRange?.play_token ?? null; });
seek.addEventListener("pointercancel", () => { seekGesture = null; renderSeek(); });
seek.addEventListener("pointerup", () => {
    // Native ranges may fire change after pointerup.
    requestAnimationFrame(() => {
        if (seekGesture === null) return;
        seekGesture = null;
        renderSeek();
    });
});
seek.addEventListener("keydown", () => { seekGesture = null; });
seek.addEventListener("input", () => {
    seek.setAttribute("aria-valuetext", formatPosition(seek.valueAsNumber));
    write(time, formatPosition(seek.valueAsNumber));
    if (!seekRange) return;
    sound.style.setProperty("--head", `${100 * seek.valueAsNumber / seekRange.duration_ms}%`);
    paintWave(view?.playback.position_ms ?? 0, seek.valueAsNumber, seekRange.duration_ms);
    seekBubble.hidden = seekGesture === null;
    write(seekBubble, formatPosition(seek.valueAsNumber));
});
if (typeof ResizeObserver === "function") new ResizeObserver(() => renderSeek()).observe(sound);
seek.addEventListener("change", () => {
    const token = seekGesture ?? seekRange?.play_token;
    const target = seek.valueAsNumber;
    seekGesture = null;
    if (!seek.disabled && token === seekRange?.play_token && seekTo(target)) return;
    renderSeek();
});
seekBack.addEventListener("click", () => seekTo((view?.playback.position_ms ?? 0) - 5000));
seekForward.addEventListener("click", () => seekTo((view?.playback.position_ms ?? 0) + 5000));
loopButton.addEventListener("click", () => {
    if (!seekRange || !playable()) return;
    if (loopActive()) {
        dispatch({ type: "clear_practice_loop", play_token: seekRange.play_token });
        return;
    }
    const end = Math.max(10000, Math.floor((view.playback.position_ms ?? 0) / 1000) * 1000);
    setLoop(Math.max(0, end - 10000), Math.min(end, seekRange.duration_ms));
});
for (const slider of [loopStart, loopEnd]) {
    slider.addEventListener("input", () => {
        write(slider === loopStart ? loopStartTime : loopEndTime, formatPosition(Number(slider.value)));
    });
    slider.addEventListener("change", () => {
        if (!loopActive()) return;
        const start = slider === loopStart ? Number(slider.value) : confirmedLoop.range.start_ms;
        const end = slider === loopEnd ? Number(slider.value) : confirmedLoop.range.end_ms;
        setLoop(start, end);
    });
}

pause.addEventListener("click", () => dispatch({ type: view.playback.type === "paused" ? "resume" : "pause" }));
restart.addEventListener("click", () => dispatch({ type: "restart" }));
skip.addEventListener("click", () => {
    skippedTitle = view?.playback.entry?.title ?? "";
    dispatch({ type: "skip" });
});

entryUp.addEventListener("click", () => {
    const pending = view.pending;
    const index = pending.findIndex(entry => entry.entry_id === selectedEntry);
    if (index < 1) return;
    entryDialog.close();
    dispatch({ type: "reorder", entry: selectedEntry, after: pending[index - 2]?.entry_id ?? null }, revision);
});
entryDown.addEventListener("click", () => {
    const pending = view.pending;
    const index = pending.findIndex(entry => entry.entry_id === selectedEntry);
    if (index < 0 || index + 1 >= pending.length) return;
    entryDialog.close();
    dispatch({ type: "reorder", entry: selectedEntry, after: pending[index + 1].entry_id }, revision);
});
entryRemove.addEventListener("click", () => {
    const entry = view.pending.find(pending => pending.entry_id === selectedEntry);
    if (!entry) return;
    entryDialog.close();
    const own = entry.singer_id === member.clientId;
    dispatch({ type: own ? "remove_own_entry" : "remove_any_entry", entry: entry.entry_id });
});

pick("confirm-delete-song").addEventListener("click", () => {
    if (!live || !deleteSongDialog.open || !isHost()) return;
    deleteSongDialog.close();
    dispatch({ type: "delete_song", song_id: deleteSongDialog.dataset.songId }, revision);
});
pick("cancel-rename-song").addEventListener("click", () => renameSongDialog.close());
pick("rename-song-form").addEventListener("submit", event => {
    event.preventDefault();
    if (!live || !renameSongDialog.open || !isHost()) return;
    const title = renameSongTitle.value;
    if (!title.trim() || new TextEncoder().encode(title).length > 251) {
        renameSongTitle.setCustomValidity(t("Enter a shorter, nonempty title."));
        renameSongTitle.reportValidity();
        return;
    }
    renameSongDialog.close();
    dispatch({ type: "rename_song", song_id: renameSongDialog.dataset.songId, title });
});
renameSongTitle.addEventListener("input", () => renameSongTitle.setCustomValidity(""));
normalizationToggle.addEventListener("change", () => dispatch({ type: "set_normalization", enabled: normalizationToggle.checked }));
joinQr.addEventListener("click", () => dispatch({ type: "set_join_qr", visible: view?.join_qr !== true }));
rescan.addEventListener("click", () => dispatch({ type: "rescan_library" }));
clearQueue.addEventListener("click", () => clearQueueDialog.showModal());
pick("confirm-clear-queue").addEventListener("click", () => {
    if (!clearQueueDialog.open || clearQueue.disabled) return;
    clearQueueDialog.close();
    dispatch({ type: "clear_queue" }, revision);
});
volume.addEventListener("input", () => write(volumeValue, `${volume.value}%`));
volume.addEventListener("change", () => dispatch({ type: "set_volume", percent: Number(volume.value) }));
window.addEventListener("online", () => session.resync());

session.start();
