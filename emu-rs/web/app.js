// The page: screen on a canvas, keyboard and on-screen keys, sound, real-time pacing, file loading.
import { Vpc, STOP_NAMES, VIEW_W, VIEW_H } from "./vpc.js";

const $ = id => document.getElementById(id);
const canvas = $("screen"), context = canvas.getContext("2d", { alpha: false });
const image = context.createImageData(VIEW_W, VIEW_H);
const WAD_URL = "assets/doom1_e1m1.wad";
/** The images the page can run, chosen with ?prog=NAME or the menu in the bar (DOOM by default). Each is fetched from its
 *  folder under assets/ (copy-assets.sh); `wad` is the data file loaded with it, null for an image that takes none. */
const PROGRAMS = {
    doom: { label: "DOOM", dir: "assets/", manifest: "doom.manifest.json", wad: WAD_URL },
    rust: { label: "Rust hello", dir: "assets/rust/", manifest: "hello-rust.manifest.json", wad: null },
};
let programName = new URLSearchParams(location.search).get("prog");
if (!(programName in PROGRAMS)) programName = "doom";
const program = () => PROGRAMS[programName];
/** The most emulated time one animation frame may run: beyond it time is dropped, not caught up. */
const MAX_STEP = 0.05;

let vpc = null;
const files = new Map();            // name -> Uint8Array: manifest, segments, WAD
let running = false, stopShown = false;
let hostStart = 0, emuStart = 0, lag = 0;
const stats = { fps: 0, speed: 0, workMs: 0, dropped: 0, text: "" };
let statHost = 0, statEmu = 0, statFrames = 0, statWork = 0, statCount = 0;

// ---- messages
function show(message, { pick = false, restart = false } = {}) {
    $("message").textContent = message; $("pick").hidden = !pick; $("restart").hidden = !restart; $("overlay").hidden = false;
}
function hide() { $("overlay").hidden = true; }
const logLines = [];
function log(text) {
    for (const line of text.split("\n")) if (line) { logLines.push(line); if (line.startsWith("[emu")) console.info(line); }
    if (logLines.length > 400) logLines.splice(0, logLines.length - 400);
    if ($("logbox").open) { const pre = $("log"); pre.textContent = logLines.join("\n"); pre.scrollTop = pre.scrollHeight; }
}
$("logbox").addEventListener("toggle", () => log(""));

// ---- files: fetched from assets/ next to the page, or given by the user
function manifestSegments() {
    const name = [...files.keys()].find(n => n.toLowerCase().endsWith(".json"));
    if (!name) return null;
    try { return JSON.parse(new TextDecoder().decode(files.get(name))).segments.map(s => s.file); } catch { return []; }
}
function missingFiles() {
    const missing = [], segments = manifestSegments();
    if (!segments) missing.push(program().manifest);
    else for (const s of segments) if (!files.has(s)) missing.push(s);
    if (program().wad && !hasWad()) missing.push("a DOOM IWAD (doom1_e1m1.wad)");
    return missing;
}
async function fetchBytes(url) {
    const response = await fetch(url, { cache: "no-store" });
    if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
    return new Uint8Array(await response.arrayBuffer());
}
const hasWad = () => [...files.keys()].some(n => n.toLowerCase().endsWith(".wad"));
async function fetchAssets() {
    const { dir, manifest, wad } = program();
    files.set(manifest, await fetchBytes(dir + manifest));
    const segments = manifestSegments();
    const data = await Promise.all([...segments.map(s => fetchBytes(dir + s)), ...(wad ? [fetchBytes(wad)] : [])]);
    segments.forEach((s, i) => files.set(s, data[i]));
    if (wad) files.set("doom1_e1m1.wad", data[segments.length]);
}
async function addUserFiles(list) {
    for (const file of list) {
        const lower = file.name.toLowerCase(), data = new Uint8Array(await file.arrayBuffer());
        // one manifest and one WAD at a time: a new one replaces the old
        for (const suffix of [".json", ".wad"]) if (lower.endsWith(suffix)) for (const n of [...files.keys()]) if (n.toLowerCase().endsWith(suffix)) files.delete(n);
        files.set(file.name, data);
    }
    const missing = missingFiles();
    if (missing.length) show(`Still needed: ${missing.join(", ")}.\nDrop the files here or choose them (several at once is fine).`, { pick: true });
    else start();
}
const needed = () => program().wad
    ? "The image and its data file were not found next to the page (assets/).\n" +
      "Run emu-rs/copy-assets.sh, or drop these files here: doom.manifest.json, the doom.segment*.bin files it names, and a DOOM IWAD (doom1_e1m1.wad)."
    : `The image was not found next to the page (${program().dir}).\n` +
      `Run emu-rs/copy-assets.sh, or drop these files here: ${program().manifest} and the segment files it names.`;

// ---- launch and pacing
function start() {
    try {
        vpc.reset(); vpc.clearFiles();
        for (const [name, data] of files) vpc.addFile(name, data);
        log(vpc.launch(hasWad()));
    } catch (error) {
        running = false; show(`Cannot launch: ${error.message}`, { pick: true }); return;
    }
    hide(); held.length = 0; applyKeys();
    running = true; stopShown = false; lag = 0; stats.dropped = 0;
    hostStart = statHost = performance.now(); emuStart = statEmu = vpc.now; statFrames = vpc.frames; statWork = 0; statCount = 0;
}
function frame() {
    requestAnimationFrame(frame);
    if (!vpc || !running) return;
    const now = performance.now();
    // Follow the wall clock; if the tab cannot keep up (or was hidden), lose time instead of spiralling.
    let behind = (now - hostStart) / 1000 - (vpc.now - emuStart + lag);
    if (behind > MAX_STEP) { lag += behind - MAX_STEP; stats.dropped += behind - MAX_STEP; behind = MAX_STEP; }
    let stop = vpc.stopReason;
    if (behind > 0 && !stop) { stop = vpc.advance(behind); statWork += performance.now() - now; ++statCount; }
    image.data.set(vpc.picture()); context.putImageData(image, 0, 0);
    const audio = vpc.takeAudio();
    if (dac && audio.samples.length) dac.port.postMessage(audio, [audio.samples.buffer]);
    const text = vpc.takeLog(); if (text) log(text);
    if (stop && !stopShown) { stopShown = true; show(`Stopped: ${STOP_NAMES[stop]}.`, { restart: true }); }
    if (now - statHost >= 1000) {
        const emu = vpc.now, frames = vpc.frames;
        stats.fps = (frames - statFrames) / (emu - statEmu + 1e-9); stats.speed = 100 * (emu - statEmu) / ((now - statHost) / 1000);
        stats.workMs = statCount ? statWork / statCount : 0;
        stats.text = `${stop ? "STOPPED · " : ""}${stats.fps.toFixed(1)} frames/s · ${stats.speed.toFixed(0)}% speed · ${(vpc.cpuHz / 1e6).toFixed(0)} MHz · ` +
            `${stats.workMs.toFixed(1)} ms of emulation per screen refresh · ${emu.toFixed(0)} s emulated`;
        $("stats").textContent = stats.text;
        statHost = now; statEmu = emu; statFrames = frames; statWork = 0; statCount = 0;
    }
}

// ---- keys: POWER 0, UP 1, SHUTTER 2, BACK 3, M 4, PRINT 5, DOWN 6 (the same keyboard mapping as the C emulator's window)
const KEYBOARD = {
    ArrowUp: 1, KeyW: 1, ArrowDown: 6, KeyS: 6, ArrowLeft: 3, KeyA: 3, ArrowRight: 4, KeyD: 4,
    Space: 2, ControlLeft: 2, ControlRight: 2, Enter: 5, NumpadEnter: 5, KeyE: 5, Escape: 0, KeyP: 0, Tab: 0,
};
const held = [];                    // sources holding a key, e.g. "kb:ArrowUp" or "ptr:3"; the wasm side keeps "last pressed wins"
const buttons = [...document.querySelectorAll(".key")];
function applyKeys() {
    const down = new Set(held.map(h => h.key));
    for (const b of buttons) b.classList.toggle("down", down.has(Number(b.dataset.key)));
}
function press(source, key) {
    if (held.some(h => h.source === source)) return;
    held.push({ source, key });
    if (vpc) vpc.key(key, true);
    applyKeys(); startAudio();
}
function release(source) {
    const i = held.findIndex(h => h.source === source);
    if (i < 0) return;
    const [{ key }] = held.splice(i, 1);
    if (vpc && !held.some(h => h.key === key)) vpc.key(key, false);
    applyKeys();
}
function releaseAll() { held.length = 0; if (vpc) vpc.releaseAll(); applyKeys(); }
window.addEventListener("keydown", event => {
    if (event.metaKey || event.altKey || !(event.code in KEYBOARD)) return;
    if (event.target instanceof HTMLButtonElement && !event.target.classList.contains("key") && (event.code === "Space" || event.code === "Enter")) return;
    event.preventDefault();
    if (!event.repeat) press("kb:" + event.code, KEYBOARD[event.code]);
});
window.addEventListener("keyup", event => { if (event.code in KEYBOARD) { event.preventDefault(); release("kb:" + event.code); } });
window.addEventListener("blur", releaseAll);
document.addEventListener("visibilitychange", () => { if (document.hidden) releaseAll(); });
for (const button of buttons) {
    const key = Number(button.dataset.key);
    button.addEventListener("pointerdown", event => { event.preventDefault(); button.setPointerCapture(event.pointerId); press("ptr:" + event.pointerId, key); });
    for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) button.addEventListener(type, event => release("ptr:" + event.pointerId));
    button.addEventListener("contextmenu", event => event.preventDefault());
    button.addEventListener("click", event => event.preventDefault());
    button.tabIndex = -1;           // the keyboard drives the camera keys, not focus + Space
}

// ---- sound: starts at the first key press or click (browsers require a user gesture), with a mute control
let audioContext = null, dac = null, gain = null, audioFailed = false;
let muted = localStorage.getItem("vpc-muted") === "1";
function showMute() {
    const button = $("mute");
    button.textContent = audioFailed ? "Sound: not available" : muted ? "Sound: off" : dac ? "Sound: on" : "Sound: waiting for a key";
    button.setAttribute("aria-pressed", String(muted));
}
async function startAudio() {
    if (audioContext) { if (audioContext.state === "suspended") audioContext.resume(); return; }
    try {
        audioContext = new AudioContext({ latencyHint: "interactive" });
        await audioContext.audioWorklet.addModule("audio-worklet.js");
        const node = new AudioWorkletNode(audioContext, "vpc-dac", { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [1] });
        gain = audioContext.createGain(); gain.gain.value = muted ? 0 : 1;
        node.connect(gain).connect(audioContext.destination);
        dac = node;
    } catch (error) { audioFailed = true; console.warn("sound not available:", error); }
    showMute();
}
$("mute").addEventListener("click", () => {
    muted = !muted; localStorage.setItem("vpc-muted", muted ? "1" : "0");
    if (gain) gain.gain.value = muted ? 0 : 1;
    startAudio(); showMute();
});
window.addEventListener("pointerdown", startAudio);
showMute();

// ---- buttons, file input, drag and drop
for (const id of ["restart", "restart2"]) $(id).addEventListener("click", () => { if (vpc && !missingFiles().length) start(); });
for (const id of ["pick", "pick2"]) $(id).addEventListener("click", () => $("files").click());
$("files").addEventListener("change", event => { const list = [...event.target.files]; event.target.value = ""; addUserFiles(list); });
const camera = $("camera");
window.addEventListener("dragover", event => { event.preventDefault(); camera.classList.add("dragging"); });
window.addEventListener("dragleave", () => camera.classList.remove("dragging"));
window.addEventListener("drop", event => { event.preventDefault(); camera.classList.remove("dragging"); if (event.dataTransfer?.files.length) addUserFiles([...event.dataTransfer.files]); });

// ---- reload when a served file changes (serve.py); does nothing on a server without the endpoint
try {
    const events = new EventSource("/__reload");
    let first = null;
    events.onmessage = event => { if (first === null) first = event.data; else if (event.data !== first) location.reload(); };
    events.onerror = () => { if (first === null) events.close(); };
} catch { /* no EventSource: no auto-reload */ }

// ---- program choice: the menu in the bar switches without reloading and keeps ?prog= in the address
const choice = $("prog");
for (const [name, { label }] of Object.entries(PROGRAMS)) choice.add(new Option(label, name, false, name === programName));
let loads = 0;                      // a later choice wins over a fetch still in flight
async function load() {
    const mine = ++loads;
    running = false; files.clear(); releaseAll(); logLines.length = 0; log("");
    try {
        if (new URLSearchParams(location.search).has("pick")) throw new Error("?pick given: assets/ not used");
        await fetchAssets();
    }
    catch (error) {
        if (mine !== loads) return;
        console.info("assets not fetched:", error.message); files.clear(); show(needed(), { pick: true }); $("stats").textContent = "waiting for files"; return;
    }
    if (mine === loads) start();
}
choice.addEventListener("change", () => {
    programName = choice.value;
    const url = new URL(location.href);
    if (programName === "doom") url.searchParams.delete("prog"); else url.searchParams.set("prog", programName);
    history.replaceState(null, "", url);
    choice.blur();                  // the keyboard drives the camera, not the menu
    if (vpc) load();
});

// ---- go
window.vpcemu = { get vpc() { return vpc; }, stats, files, logLines, get program() { return programName; } };    // for the console and the headless check
(async () => {
    try { vpc = await Vpc.load(fetch("vpc.wasm", { cache: "no-store" })); }
    catch (error) { show(`Cannot load vpc.wasm (${error.message}). Build it with emu-rs/build-web.sh.`); $("stats").textContent = "not loaded"; return; }
    requestAnimationFrame(frame);
    await load();
})();

// ---- photo frame: if camera.png sits next to the page, lay the screen and the keys over it (style.css, .camera.photo)
{
    const picture = new Image();
    picture.onload = () => document.getElementById("camera").classList.add("photo");
    picture.src = "camera.png";
}
