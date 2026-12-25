// Pure formatting helpers shared by the phone page.

export function formatPosition(milliseconds) {
    if (!Number.isFinite(milliseconds) || milliseconds < 0) return "";
    const seconds = Math.floor(milliseconds / 1000);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export function describeOffset(offset, t) {
    if (offset === 0) return t("0 ms");
    const size = Math.abs(offset);
    const amount = size % 1000 === 0 ? t("{seconds} s", { seconds: size / 1000 }) : t("{offset} ms", { offset: size });
    return offset < 0 ? t("{amount} earlier", { amount }) : t("{amount} later", { amount });
}

export function downloadVideoId(url) {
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
