#!/usr/bin/env node
// Headless check of the page: starts serve.py and a headless Chrome with its own throw-away profile (never the
// user's browser session), loads the page, plays a few keys, takes screenshots, collects console errors, checks
// the on-screen keys, the file-input path (?pick) and the auto-reload. Needs node 22+ (built-in WebSocket) and
// Google Chrome. Nothing is left running.     node tools/browser-check.mjs OUTDIR [--port 8643]
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync, utimesSync, existsSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url)), root = resolve(here, "..");
const out = resolve(process.argv[2] ?? "browser-check"); mkdirSync(out, { recursive: true });
const portAt = process.argv.indexOf("--port"), port = portAt > 0 ? Number(process.argv[portAt + 1]) : 8643, debugPort = port + 1;
const chrome = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
if (!existsSync(chrome)) { console.log("no Chrome at", chrome, ": browser check not done"); process.exit(3); }
const sleep = ms => new Promise(r => setTimeout(r, ms));
const children = [];
const cleanup = () => { for (const c of children) try { c.kill("SIGTERM"); } catch {} };
process.on("exit", cleanup);

const server = spawn("python3", [join(root, "serve.py"), "--port", String(port)], { stdio: ["ignore", "ignore", "pipe"] });
children.push(server);
const profile = join(out, "chrome-profile"); rmSync(profile, { recursive: true, force: true });
const browser = spawn(chrome, ["--headless=new", `--remote-debugging-port=${debugPort}`, `--user-data-dir=${profile}`, "--no-first-run",
    "--no-default-browser-check", "--mute-audio", "--window-size=1000,900", "--disable-extensions", "about:blank"], { stdio: "ignore" });
children.push(browser);

async function retry(what, f, seconds = 20) {
    for (let i = 0; i < seconds * 5; ++i) { try { return await f(); } catch { await sleep(200); } }
    throw new Error("timeout: " + what);
}
await retry("server", async () => { const r = await fetch(`http://127.0.0.1:${port}/index.html`); if (!r.ok) throw 0; });
const target = await retry("chrome", async () => (await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json()).find(t => t.type === "page"));
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok, bad) => { socket.onopen = ok; socket.onerror = bad; });
let nextId = 1; const waiting = new Map(), problems = [], consoleLines = []; let navigations = 0;
socket.onmessage = event => {
    const m = JSON.parse(event.data);
    if (m.id && waiting.has(m.id)) { const { ok, bad } = waiting.get(m.id); waiting.delete(m.id); m.error ? bad(new Error(m.error.message)) : ok(m.result); return; }
    if (m.method === "Runtime.consoleAPICalled") {
        const text = m.params.args.map(a => a.value ?? a.description ?? "").join(" ");
        consoleLines.push(`${m.params.type}: ${text}`);
        if (m.params.type === "error" || m.params.type === "warning") problems.push(`console.${m.params.type}: ${text}`);
    } else if (m.method === "Runtime.exceptionThrown") problems.push("exception: " + (m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text));
    else if (m.method === "Log.entryAdded" && (m.params.entry.level === "error" || m.params.entry.level === "warning")) problems.push(`log ${m.params.entry.level}: ${m.params.entry.text} ${m.params.entry.url ?? ""}`);
    else if (m.method === "Page.frameNavigated" && !m.params.frame.parentId) ++navigations;
};
const send = (method, params = {}) => new Promise((ok, bad) => { const id = nextId++; waiting.set(id, { ok, bad }); socket.send(JSON.stringify({ id, method, params })); });
const evaluate = async expression => {
    const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error("evaluate: " + (r.exceptionDetails.exception?.description ?? r.exceptionDetails.text));
    return r.result.value;
};
const shot = async name => { const r = await send("Page.captureScreenshot", { format: "png" }); const path = join(out, name); writeFileSync(path, Buffer.from(r.data, "base64")); console.log("screenshot", path); };
const KEYS = { Enter: 13, Space: 32, ArrowUp: 38, ArrowRight: 39, Escape: 27 };
const key = async (code, ms) => {
    const base = { code, key: code === "Space" ? " " : code, windowsVirtualKeyCode: KEYS[code], nativeVirtualKeyCode: KEYS[code] };
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...base }); await sleep(ms); await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
};
const state = () => evaluate(`(() => { const v = window.vpcemu?.vpc; return { now: v ? v.now : null, frames: v ? v.frames : null, stop: v ? v.stopReason : null,
    stats: document.getElementById("stats").textContent, speed: window.vpcemu?.stats.speed, workMs: window.vpcemu?.stats.workMs, dropped: window.vpcemu?.stats.dropped,
    overlay: document.getElementById("overlay").hidden ? null : document.getElementById("message").textContent, mute: document.getElementById("mute").textContent,
    canvasCss: (r => [Math.round(r.width), Math.round(r.height)])(document.getElementById("screen").getBoundingClientRect()),
    rendering: getComputedStyle(document.getElementById("screen")).imageRendering,
    lit: (() => { const copy = new OffscreenCanvas(320, 240).getContext("2d", { willReadFrequently: true }); copy.drawImage(document.getElementById("screen"), 0, 0);
        const d = copy.getImageData(0, 0, 320, 240).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] | d[i + 1] | d[i + 2]) ++n; return n; })() }; })()`);
const report = async label => { const s = await state(); console.log(label, JSON.stringify(s)); return s; };

await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1000, height: 900, deviceScaleFactor: 1, mobile: false });
let failures = 0; const check = (ok, what) => { console.log(ok ? "ok  " : "FAIL", what); if (!ok) ++failures; };

// 1. the page with the fetched assets
await send("Page.navigate", { url: `http://127.0.0.1:${port}/` });
await sleep(5000);
let s = await report("after 5 s:");
check(s.now > 1 && s.overlay === null, "the image runs without any input (emulated time advances, no message shown)");
check(s.rendering === "pixelated", "canvas scaled with image-rendering: pixelated");
await shot("browser-1-title.png");
await key("Enter", 200); await sleep(1000);
s = await report("after the first key:");
check(s.mute === "Sound: on", "sound started by the first key press (the AudioWorklet loaded and is connected)");
for (let i = 0; i < 3; ++i) { await key("Space", 200); await sleep(1000); }
await sleep(3500);
await key("ArrowUp", 1000); await key("ArrowRight", 400); await key("Space", 300); await sleep(400);
s = await report("after menu keys, walking, turning and firing:");
await shot("browser-2-game.png");
await sleep(3000);
s = await report("3 s later (speed figures of a full second of play):");
check(s.frames > 100 && s.lit > 60000, "frames are being drawn on the canvas");

// 2. an on-screen key by pointer
const box = await evaluate(`(r => ({ x: r.x + r.width / 2, y: r.y + r.height / 2 }))(document.querySelector('.key[data-key="1"]').getBoundingClientRect())`);
await send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
await sleep(300);
const down = await evaluate(`document.querySelector('.key[data-key="1"]').classList.contains("down")`);
await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x, y: box.y, button: "left", clickCount: 1 });
await sleep(100);
const up = await evaluate(`!document.querySelector('.key[data-key="1"]').classList.contains("down")`);
check(down && up, "the on-screen UP key goes down with the mouse button and up at release");

// 3. auto-reload: touch a served file, the page must navigate again by itself
const before = navigations, origin = await evaluate("performance.timeOrigin");
const now = new Date(); utimesSync(join(root, "web", "style.css"), now, now);
await sleep(2500);
const origin2 = await evaluate("performance.timeOrigin");
check(navigations > before && origin2 !== origin, `touching web/style.css reloaded the page (navigations ${before} -> ${navigations})`);

// 4. the file-input path: assets not fetched, files given through the file input
await send("Page.navigate", { url: `http://127.0.0.1:${port}/?pick` });
await sleep(1500);
s = await report("?pick, before giving files:");
check(typeof s.overlay === "string" && s.overlay.includes("doom.manifest.json"), "without assets the page asks for the files");
await shot("browser-3-needs-files.png");
const { root: { nodeId } } = await send("DOM.getDocument");
const { nodeId: input } = await send("DOM.querySelector", { nodeId, selector: "#files" });
const assets = join(root, "web", "assets");
await send("DOM.setFileInputFiles", { nodeId: input, files: ["doom.manifest.json", "doom.segment0.bin", "doom.segment3.bin", "doom1_e1m1.wad"].map(f => join(assets, f)) });
await sleep(4500);
s = await report("?pick, 4.5 s after giving the four files:");
check(s.now > 1 && s.overlay === null && s.lit > 60000, "the image runs from files given through the file input");
await shot("browser-4-from-file-input.png");

// 5. the Rust example (?prog=rust): runs without a WAD, SHUTTER makes it panic; then back to DOOM through the menu, without a reload
if (existsSync(join(root, "web", "assets", "rust", "hello-rust.manifest.json"))) {
    await send("Page.navigate", { url: `http://127.0.0.1:${port}/?prog=rust` });
    await sleep(3000);
    s = await report("?prog=rust after 3 s:");
    const uart = () => evaluate(`window.vpcemu.logLines.filter(l => l.startsWith("[uart")).join("\\n")`);
    let text = await uart();
    check(s.now > 1 && s.overlay === null && s.lit > 20000 && text.includes("HELLO-RUST: idle"), "the Rust example runs without a WAD and draws its picture");
    await shot("browser-5-rust.png");
    await key("Space", 300); await sleep(1500);
    text = await uart(); s = await report("?prog=rust after SHUTTER:");
    check(text.includes("RUST PANIC: panicked at"), "SHUTTER makes the Rust example panic (message on the UART console)");
    await shot("browser-6-rust-panic.png");
    const before5 = navigations;
    await evaluate(`(c => { c.value = "doom"; c.dispatchEvent(new Event("change")); })(document.getElementById("prog"))`);
    await sleep(5000);
    s = await report("menu set to DOOM, 5 s later:");
    const address = await evaluate("location.search");
    text = await uart();
    check(navigations === before5 && address === "" && s.overlay === null && s.frames > 100 && s.now < 6 && await evaluate("window.vpcemu.program") === "doom" &&
        !text.includes("HELLO-RUST"),
        "the menu switches back to DOOM without reloading the page (and drops ?prog from the address)");
    await shot("browser-7-doom-from-menu.png");
} else console.log("skip the Rust example: web/assets/rust/ not there (copy-assets.sh)");

console.log(problems.length ? "console problems:\n  " + problems.join("\n  ") : "console: no errors, no warnings, no exceptions");
console.log("console.info lines:", consoleLines.filter(l => l.startsWith("info")).length);
failures += problems.length;
try { await send("Browser.close"); } catch {}
await sleep(300); cleanup();
console.log(failures ? `RESULT: ${failures} problems` : "RESULT: all browser checks passed (headless; nobody has looked at or played the live page)");
process.exit(failures ? 1 : 0);
