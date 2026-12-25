// The host's advanced loudness normalization settings (D15): one row per parameter, with its
// name and value above a − slider + line. Values are tenths, except smoothing in seconds.

const FIELDS = [
    ["target", "Target loudness", -240, -120, 5, "LUFS"],
    ["boost", "Maximum boost", 0, 120, 5, "dB"],
    ["reduction", "Maximum reduction", 0, 240, 5, "dB"],
    ["quiet", "Quiet-section threshold", -600, -300, 5, "LUFS"],
    ["peak", "True peak ceiling", -60, -10, 5, "dBTP"],
    ["smoothing", "Smoothing", 1, 21, 2, "s"],
];

export function buildNormalizationRows(container, { t, send }) {
    const rows = new Map();
    if (!container) return rows;
    for (const [parameter, name, min, max, step, unit] of FIELDS) {
        const label = t(name);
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
        const commit = () => send(parameter, Number(slider.value));
        slider.addEventListener("input", show);
        slider.addEventListener("change", commit);
        minus.addEventListener("click", () => { slider.stepDown(); show(); commit(); });
        plus.addEventListener("click", () => { slider.stepUp(); show(); commit(); });
        const heading = document.createElement("div");
        heading.className = "normalization-heading";
        heading.append(title, value);
        row.append(heading, minus, slider, plus);
        container.append(row);
        rows.set(parameter, { slider, show });
    }
    return rows;
}
