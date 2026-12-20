// The page: screen on a canvas, keyboard and on-screen keys, sound, real-time pacing, fetching the image.
import { Vpc, STOP_NAMES, VIEW_W, VIEW_H, PAPER_DOTS } from "./vpc.js";

const $ = id => document.getElementById(id);
const canvas = $("screen"), context = canvas.getContext("2d", { alpha: false });
const image = context.createImageData(VIEW_W, VIEW_H);
const WAD_URL = "assets/doom1_e1m1.wad";
/** The images the page can run, chosen with ?prog=NAME or the menu in the bar (DOOM by default). Each is fetched from its
 *  folder under assets/ (copy-assets.sh); `wad` is the data file loaded with it, null for an image that takes none. `lab`: the
 *  emulator's bench models for it (emu-rs/core/src/lab.rs); every image gets the paper strip, so whatever drives the printer
 *  shows its paper. `hidden`: not in the menu, only reachable by ?prog= (and its files are only copied for the local page). */
const PAPER = "PAPER_STRIP=1";
/** printer4 (../printer4): the camera's start state as its checks call it "stocklike", the thermistor at 812 as on the camera,
 *  paper in, timer 3: what its image needs to print its test pattern. */
const PRINTER4_LAB = "SPR=8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc," +
    "838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9094=00000080;ADC1=812;PAPER=present;TIMER3=1;" + PAPER;
const PROGRAMS = {
    doom: { label: "DOOM", dir: "assets/", manifest: "doom.manifest.json", wad: WAD_URL, lab: PAPER },
    rust: { label: "Rust hello", dir: "assets/rust/", manifest: "hello-rust.manifest.json", wad: null, lab: PAPER },
    demo: { label: "Rust demo", dir: "assets/rust-demo/", manifest: "vpc-demo.manifest.json", wad: null, lab: PAPER },
    printer4: { label: "printer4 (PRINTER TEST)", dir: "assets/printer4/", manifest: "printer4.manifest.json", wad: null, lab: PRINTER4_LAB, hidden: true,
        note: "Printer test image (printer4), not a game: hold PRINT (Return) for 1.3 s to print its 48-line test pattern; " +
              "DOWN held 1.3 s feeds 160 lines. The paper and the head are emulator models: the heat-to-darkness curve is invented." },
};
let programName = new URLSearchParams(location.search).get("prog");
if (!(programName in PROGRAMS)) programName = "doom";
const program = () => PROGRAMS[programName];
/** The most emulated time one animation frame may run: beyond it time is dropped, not caught up. */
const MAX_STEP = 0.05;

let vpc = null;
const files = new Map();            // name -> Uint8Array: manifest, segments, WAD, as fetched from assets/
let running = false, stopShown = false;
let hostStart = 0, emuStart = 0, lag = 0;
const stats = { fps: 0, speed: 0, workMs: 0, dropped: 0, text: "" };
let statHost = 0, statEmu = 0, statFrames = 0, statWork = 0, statCount = 0;

// ---- messages
function show(message, { restart = false } = {}) {
    $("message").textContent = message; $("restart").hidden = !restart; $("overlay").hidden = false;
}
function hide() { $("overlay").hidden = true; }
const logLines = [];
function log(text) {
    for (const line of text.split("\n")) if (line) { logLines.push(line); if (line.startsWith("[emu")) console.info(line); }
    if (logLines.length > 400) logLines.splice(0, logLines.length - 400);
    if ($("logbox").open) { const pre = $("log"); pre.textContent = logLines.join("\n"); pre.scrollTop = pre.scrollHeight; }
}
$("logbox").addEventListener("toggle", () => log(""));

// ---- files: fetched from assets/ next to the page
async function fetchBytes(url) {
    const response = await fetch(url, { cache: "no-store" });
    if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
    return new Uint8Array(await response.arrayBuffer());
}
async function fetchAssets() {
    const { dir, manifest, wad } = program();
    const json = await fetchBytes(dir + manifest);
    files.set(manifest, json);
    const segments = JSON.parse(new TextDecoder().decode(json)).segments.map(s => s.file);
    const data = await Promise.all([...segments.map(s => fetchBytes(dir + s)), ...(wad ? [fetchBytes(wad)] : [])]);
    segments.forEach((s, i) => files.set(s, data[i]));
    if (wad) files.set("doom1_e1m1.wad", data[segments.length]);
}
const needed = () => `${program().wad ? "The image and its data file were" : "The image was"} not found next to the page (${program().dir}).\n` +
    "Run emu-rs/copy-assets.sh, then reload.";

// ---- launch and pacing
function start() {
    try {
        vpc.reset(); vpc.clearFiles();
        if (program().lab) vpc.setLab(program().lab);
        for (const [name, data] of files) vpc.addFile(name, data);
        log(vpc.launch(!!program().wad));
    } catch (error) {
        running = false; show(`Cannot launch: ${error.message}`); return;
    }
    hide(); held.length = 0; applyKeys(); drawPaper(0);
    $("note").textContent = program().note ?? ""; $("note").hidden = !program().note;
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
    const dirty = vpc.paperDirty(); if (dirty >= 0) drawPaper(dirty);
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

// ---- the printed paper: a strip growing out of the top of the camera, row 0 (printed first) farthest from it. Where the paper
// leaves the real camera is not established; the top edge is this page's choice.
const paperCanvas = $("paper"), paperContext = paperCanvas.getContext("2d", { willReadFrequently: true });
function drawPaper(from) {
    const rows = vpc ? vpc.paperRows : 0;
    $("paperbox").hidden = rows === 0;
    if (!rows) return;
    if (paperCanvas.height !== rows) { paperCanvas.height = rows; from = 0; }   // resizing clears the canvas: draw it all again
    from = Math.min(from, rows - 1);
    paperContext.putImageData(new ImageData(vpc.paperRgba(from, rows - from), PAPER_DOTS, rows - from), 0, from);
    const scroller = $("paperscroll"); scroller.scrollTop = scroller.scrollHeight;
    $("paperinfo").textContent = `${rows} dot rows, ${(rows / 8).toFixed(1)} mm`;
}
$("tear").addEventListener("click", () => { if (vpc) { vpc.paperClear(); drawPaper(0); } });
$("savepaper").addEventListener("click", () => paperCanvas.toBlob(blob => {
    const a = document.createElement("a"); a.href = URL.createObjectURL(blob);
    a.download = `paper-${programName}-${new Date().toISOString().replace(/[:.]/g, "-")}.png`; a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}, "image/png"));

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

// ---- buttons
for (const id of ["restart", "restart2"]) $(id).addEventListener("click", () => { if (vpc && files.size) start(); });

// ---- reload when a served file changes (serve.py); does nothing on a server without the endpoint
try {
    const events = new EventSource("/__reload");
    let first = null;
    events.onmessage = event => { if (first === null) first = event.data; else if (event.data !== first) location.reload(); };
    events.onerror = () => { if (first === null) events.close(); };
} catch { /* no EventSource: no auto-reload */ }

// ---- program choice: the menu in the bar switches without reloading and keeps ?prog= in the address
const choice = $("prog");
for (const [name, { label, hidden }] of Object.entries(PROGRAMS)) if (!hidden || name === programName) choice.add(new Option(label, name, false, name === programName));
let loads = 0;                      // a later choice wins over a fetch still in flight
async function load() {
    const mine = ++loads;
    running = false; files.clear(); releaseAll(); logLines.length = 0; log("");
    try { await fetchAssets(); }
    catch (error) {
        if (mine !== loads) return;
        console.info("assets not fetched:", error.message); files.clear(); show(needed()); $("stats").textContent = "image not found"; return;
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
