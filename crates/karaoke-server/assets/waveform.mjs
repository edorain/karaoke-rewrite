// Seek-track waveform: fits the server's loudness outline to the bars that fit.

export const BAR_PITCH = 5;

// Each bar keeps the loudest point it covers; a short outline repeats points.
export function resamplePeaks(peaks, count) {
    if (!Array.isArray(peaks) || peaks.length === 0 || count < 1) return [];
    return Array.from({ length: count }, (_, index) => {
        const start = Math.floor(index * peaks.length / count);
        const end = Math.max(start + 1, Math.floor((index + 1) * peaks.length / count));
        return Math.max(...peaks.slice(start, end));
    });
}

export function barCount(width) {
    return Math.max(24, Math.floor((width + 2) / BAR_PITCH));
}
