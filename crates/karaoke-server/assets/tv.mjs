import { createSessionClient } from "./session.mjs";

const connection = document.getElementById("connection");
const join = document.getElementById("join");
const joinHeading = document.getElementById("join-heading");
const track = document.getElementById("track");
const phase = document.getElementById("phase");
const title = document.getElementById("title");
const singer = document.getElementById("singer");
const exit = document.getElementById("exit");
const exitStatus = document.getElementById("exit-status");
let playbackActive = true;
let live = false;

async function exitSession() {
    if (exit.disabled) return;
    if ((!live || playbackActive) && !window.confirm("End the karaoke session?")) return;
    exit.disabled = true;
    write(exitStatus, "Ending session…");
    try {
        const response = await fetch("/tv/exit", { method: "POST" });
        if (!response.ok) throw new Error("Exit request rejected");
        write(exitStatus, "Session ended");
    } catch {
        write(exitStatus, "Could not confirm shutdown. Try again if the session is still running.");
        exit.disabled = false;
    }
}

exit.addEventListener("click", exitSession);
document.addEventListener("keydown", event => {
    if (event.key !== "Escape" || event.repeat) return;
    event.preventDefault();
    exitSession();
});

function write(element, value) {
    if (element.textContent !== value) element.textContent = value;
}

const session = createSessionClient({
    onStatus(status) {
        live = status === "Live";
        connection.hidden = live;
        write(connection, status);
    },
    onState({ state }) {
        const { type, entry } = state.playback;
        playbackActive = Boolean(entry);
        join.hidden = Boolean(entry) && !state.join_qr;
        write(joinHeading, entry ? "Scan to join karaoke" : "Add a song to get started");
        track.hidden = !entry;
        if (!entry) return;
        write(phase, { loading: "Up next", playing: "Now playing", paused: "Paused" }[type]);
        write(title, entry.title);
        write(singer, state.singers.find(member => member.client_id === entry.singer_id)?.name ?? "");
    },
});

session.start();
