import { createSessionClient } from "./session.mjs";

const connection = document.getElementById("connection");
const join = document.getElementById("join");
const track = document.getElementById("track");
const phase = document.getElementById("phase");
const title = document.getElementById("title");
const singer = document.getElementById("singer");

function write(element, value) {
    if (element.textContent !== value) element.textContent = value;
}

const session = createSessionClient({
    onStatus(status) {
        connection.hidden = status === "Live";
        write(connection, status);
    },
    onState({ state }) {
        const { type, entry } = state.playback;
        join.hidden = Boolean(entry);
        track.hidden = !entry;
        if (!entry) return;
        write(phase, { loading: "Up next", playing: "Now playing", paused: "Paused" }[type]);
        write(title, entry.title);
        write(singer, state.singers.find(member => member.client_id === entry.singer_id)?.name ?? "");
    },
});

session.start();
