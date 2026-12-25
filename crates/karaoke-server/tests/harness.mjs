// Chromium over the DevTools pipe, with taps, keys and touch gestures that go through hit testing.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { setTimeout as delay } from "node:timers/promises";

export const errors = [];
export const remoteRequests = [];
export const closedSockets = new Set();
const stopped = [];

export function start(command, args, options) {
    const child = spawn(command, args, options);
    const done = new Promise((resolve, reject) => {
        child.once("error", reject);
        child.once("close", resolve);
    });
    // Report startup failures through the waits below and reap the process on exit.
    done.catch(() => {});
    const stop = async () => {
        if (child.exitCode === null && child.signalCode === null) child.kill();
        await done;
    };
    stopped.push(stop);
    return { child, stop };
}

export async function stopAll() {
    for (const stop of stopped.reverse()) await stop();
}

export async function until(payload, label, timeout = 10000) {
    const deadline = Date.now() + timeout;
    while (Date.now() < deadline) {
        if (await payload()) return;
        await delay(25);
    }
    assert.fail(label);
}

const keys = {
    Tab: 9, Enter: 13, Escape: 27, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40,
};

export function browser(chrome) {
    let buffer = "";
    let id = 0;
    const pending = new Map();
    chrome.stdio[4].setEncoding("utf8");
    chrome.stdio[4].on("data", chunk => {
        buffer += chunk;
        let end;
        while ((end = buffer.indexOf("\0")) !== -1) {
            const message = JSON.parse(buffer.slice(0, end));
            buffer = buffer.slice(end + 1);
            pending.get(message.id)?.(message);
            if (message.method === "Runtime.exceptionThrown") errors.push(message.params);
            if (message.method === "Network.webSocketClosed") closedSockets.add(message.sessionId);
            if (message.method === "Network.requestWillBeSent" &&
                !message.params.request.url.startsWith("http://127.0.0.1:")) {
                remoteRequests.push(message.params.request.url);
            }
            if (message.method === "Network.webSocketCreated" &&
                !message.params.url.startsWith("ws://127.0.0.1:")) {
                remoteRequests.push(message.params.url);
            }
        }
    });

    function send(method, params = {}, sessionId) {
        return new Promise((resolve, reject) => {
            const requestId = ++id;
            const timer = setTimeout(() => {
                pending.delete(requestId);
                reject(Error(`Chromium did not respond to ${method}`));
            }, 20000);
            pending.set(requestId, message => {
                clearTimeout(timer);
                pending.delete(requestId);
                if (message.error) reject(Error(`${method}: ${JSON.stringify(message.error)}`));
                else resolve(message.result);
            });
            chrome.stdio[3].write(JSON.stringify({ id: requestId, method, params, sessionId }) + "\0");
        });
    }

    return async function open(url, context) {
        const { browserContextId } = context ?? await send("Target.createBrowserContext");
        // A window of its own keeps every tab visible, so input and animation frames are not throttled.
        const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId, newWindow: true });
        const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
        const call = (method, params) => send(method, params, sessionId);
        await call("Runtime.enable");
        await call("Network.enable");
        await call("Page.navigate", { url });

        async function js(expression) {
            const response = await call("Runtime.evaluate", { expression, returnByValue: true });
            assert.equal(response.exceptionDetails, undefined,
                `${expression}\n${JSON.stringify(response.exceptionDetails)}`);
            return response.result.value;
        }
        const wait = (expression, label = expression, timeout) => until(async () => {
            assert.deepEqual(errors, []);
            return js(expression);
        }, `${url}: ${label}`, timeout);

        // The point a finger would land on, or null while the element is covered, inert or moving.
        const target = selector => js(`(() => {
            const element = document.querySelector(${JSON.stringify(selector)});
            if (!element || element.disabled || element.closest('[inert]') || !element.getClientRects().length) return null;
            let rect = element.getBoundingClientRect();
            const hit = () => {
                const found = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
                return element === found || element.contains(found);
            };
            if (!hit()) {
                element.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
                rect = element.getBoundingClientRect();
                if (!hit()) return null;
            }
            return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
        })()`);
        async function point(selector) {
            let previous = null;
            let found = null;
            await until(async () => {
                assert.deepEqual(errors, []);
                previous = found;
                found = await target(selector);
                return found && previous && Math.abs(found.x - previous.x) < 1 && Math.abs(found.y - previous.y) < 1;
            }, `${url}: ${selector} is reachable`);
            return found;
        }
        const mouse = (type, { x, y }, extra = {}) => call("Input.dispatchMouseEvent", {
            type, x, y, button: "left", clickCount: 1, ...extra,
        });
        async function tap(selector) {
            const at = await point(selector);
            await mouse("mousePressed", at);
            await mouse("mouseReleased", at);
        }
        async function press(key) {
            const params = { key, code: key, windowsVirtualKeyCode: keys[key] };
            await call("Input.dispatchKeyEvent", { type: "rawKeyDown", ...params });
            if (key === "Enter") await call("Input.dispatchKeyEvent", { type: "char", text: "\r", ...params });
            await call("Input.dispatchKeyEvent", { type: "keyUp", ...params });
        }
        // One finger from `from`, moved by dx and dy in small steps.
        async function swipe(from, dx, dy) {
            const touch = (type, points) => call("Input.dispatchTouchEvent", { type, touchPoints: points });
            await touch("touchStart", [from]);
            for (let step = 1; step <= 10; step++) {
                await touch("touchMove", [{ x: from.x + dx * step / 10, y: from.y + dy * step / 10 }]);
            }
            await touch("touchEnd", []);
        }
        async function drag(from, dx, dy) {
            await mouse("mousePressed", from);
            for (let step = 1; step <= 10; step++) {
                await mouse("mouseMoved", { x: from.x + dx * step / 10, y: from.y + dy * step / 10 }, { buttons: 1 });
            }
            await mouse("mouseReleased", { x: from.x + dx, y: from.y + dy });
        }

        return {
            call,
            js,
            wait,
            tap,
            point,
            press,
            swipe,
            drag,
            sessionId,
            openTab: url => open(url, { browserContextId }),
            viewport: (width, height, mobile = width < 500) => call("Emulation.setDeviceMetricsOverride",
                { width, height, deviceScaleFactor: 1, mobile }),
            motion: value => call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value }] }),
            fill: (selector, value) => js(`{
                const input = document.querySelector(${JSON.stringify(selector)});
                input.value = ${JSON.stringify(value)};
                input.dispatchEvent(new Event('input', { bubbles: true }));
            }`),
            // Native pickers and sliders cannot be driven by pointer in headless mode.
            choose: (selector, value) => js(`{
                const control = document.querySelector(${JSON.stringify(selector)});
                if (control.disabled || control.closest('[inert]')) throw new Error('unavailable control');
                control.value = ${JSON.stringify(String(value))};
                control.dispatchEvent(new Event('input', { bubbles: true }));
                control.dispatchEvent(new Event('change', { bubbles: true }));
            }`),
        };
    };
}
