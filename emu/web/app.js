// The page: screen on a canvas, keyboard and on-screen keys, sound, real-time pacing, fetching the image.
import { Vpc, STOP_NAMES, VIEW_W, VIEW_H, PAPER_DOTS } from "./vpc.js";

const $ = id => document.getElementById(id);
const canvas = $("screen"), context = canvas.getContext("2d", { alpha: false });
const image = context.createImageData(VIEW_W, VIEW_H);
/** The images the page can run, chosen with ?prog=NAME or the menu in the bar (the first by default). `files`: what is
 *  fetched for it from assets/ (copy-assets.sh): its .elf file, or the dumps the stock firmware boots from. `card`: the files on its
 *  memory card, { "path on the card": "file in assets/" }; without it there is no card, nor if one of them is missing. `lab`: the
 *  emulator's bench models for it (emu/core/src/lab.rs); every image gets the paper strip, so whatever drives the printer
 *  shows its paper. `scene`: it has a picture in front of its lenses. `test`: its own test scene, "street" (one that a sweep to the
 *  right can follow) or two pictures in assets/, for the front and the selfie lens. `keyboard`: computer keys that differ from KEYBOARD below. `ladder`: how
 *  keys held together read, see README.md (default: the last one pressed). `hidden`: not in the menu, only reachable by ?prog= (and its files are only copied for the local page). */
const PAPER = "PAPER_STRIP=1";
/** The printer's bench: the camera's start state as the checks call it "stocklike", the thermistor at 812 as on the camera,
 *  paper in, timer 3: what an image needs to print. */
const PRINTER_LAB = "SPR=8000=00000280,8004=00000022,8044=0000001e,800c=0000f8f6,804c=0000dbfc,808c=0000a000,810c=0000fffc," +
    "838c=0000ffff,8868=0456da2e,8848=01014003,884c=80000001,8850=37010001,8348=00000b43,9094=00000080;ADC1=812;PAPER=present;TIMER3=1;" + PAPER;
/** pd1000 (../rust-sdk/pd1000, Pocket Dimensional 1000): the printer's bench plus the I2C controller as stock leaves it (as photo-print's
 *  checks), the two invented ID 39 sensors, the sensor input fed with the page's scene (the computer's camera, a picture or a
 *  test scene: see "scene" below) and the panel's TE line. */
const PD1000_LAB = PRINTER_LAB.replace("9094=00000080", "9090=0000008f,9094=00000080") + ";SENSOR=1;DVP=1;TE_MS=16.7";
const PROGRAMS = {
    camera: { label: "Camera", files: ["camera.elf"], lab: PD1000_LAB, scene: true, ladder: "own",
        card: { "APPS/camera.elf": "camera.elf", "APPS/Balade.elf": "drive.elf", "APPS/Grande Pagaille.elf": "pagaille.elf",
            "APPS/Pocket 1000.elf": "pd1000.elf", "APPS/Poste à ressort.elf": "windup.elf" },
        note: "The camera's own application, ours in place of the stock firmware's, in French (Réglages has the language): Up and Down arrows " +
              "(UP, DOWN) choose, Space (SHUTTER) opens, Left arrow (BACK) returns. Photo: Space takes a picture, Return (PRINT) switches " +
              "printing on or off, Right arrow (M) the other lens, Up and Down zoom. Voir shows the pictures and films, and Return prints one above the " +
              "camera (its darkness curve is invented). Applications starts four games; Esc (POWER) held 2 s comes back from one. The memory card " +
              "is made up by the page: what is saved on it is forgotten at a restart. The picture reaches the emulated sensor in grey." },
    doom: { label: "DOOM", files: ["doom.elf"], card: { "APPS/doom1.wad": "doom1.wad" }, lab: PAPER, ladder: "own",
        note: "DOOM, the nine levels of the shareware episode, read from the memory card: any key opens the menu, Space chooses. Up and Down arrows (UP, DOWN) walk, Left and " +
              "Right (BACK, M) turn, Space (SHUTTER) fires, Return (PRINT) opens doors, Esc (POWER) changes weapon, or opens the menu if held. " +
              "Walking, turning and firing go together." },
    rust: { label: "Rust hello", files: ["hello.elf"], lab: PAPER },
    demo: { label: "Rust demo", files: ["demo.elf"], lab: PAPER },
    pd1000: { label: "Pocket Dimensional 1000", files: ["pd1000.elf"], lab: PD1000_LAB, scene: true,
        note: "Pocket Dimensional 1000 (Julien Dorra's photographic hunt), in French or English (Right arrow, M): aim the reticle at a " +
              "detailed thing that stands out from a plainer background, and hold it there until the line at the top is full and the screen " +
              "turns green; the test scene drifts from one such place to the next by itself. Then Space (SHUTTER) takes the shot and shows " +
              "which species it holds: Space or Return (PRINT) prints the receipt above the camera, Left arrow (BACK) drops it. Held 1 s: " +
              "Right arrow, the sound; Left arrow, the other lens. The camera's picture reaches the emulated " +
              "sensor in grey; the paper's darkness curve is invented." },
    panorama: { label: "Panorama", files: ["panorama.elf"], lab: PD1000_LAB + ";LONG_PRINT=1", scene: true, test: "street",
        note: "Panorama (Julien Dorra's), in French or English (Right arrow, M): 2 to 20 shots joined into one long print. The test " +
              "scene is a street that the camera sweeps by itself, to the right and back. Space (SHUTTER) takes the first shot; when " +
              "the picture freezes with two check marks, Space keeps the next one, Left arrow (BACK) drops it. While it moves, Space " +
              "joins what is seen as it is, and Left arrow undoes the last shot. From two shots on, Return (PRINT) shows the " +
              "panorama: Up and Down arrows change the style, Return prints it above the camera, which takes half a minute for " +
              "three shots, Left arrow starts anew. The paper's darkness curve is invented." },
    "face-remix": { label: "Face Remix", files: ["face-remix.elf"], lab: PD1000_LAB, scene: true,
        test: ["hopper.png", "collins.png"],
        note: "Face Remix, or Cadavre exquis (Julien Dorra's), in French or English (Right arrow, M): two portraits mixed three ways. " +
              "When the oval is green, Space (SHUTTER) takes the partner's portrait with the front lens, then yours with the selfie " +
              "lens. Then Space changes the kind of mix, Up and Down arrows enlarge one, Left arrow (BACK) takes the selfie again, " +
              "and Return (PRINT) prints the three on one strip above the camera, with five seconds of rest between them. In the " +
              "test scene the two lenses see Grace Hopper (US Navy) and Eileen Collins (NASA). What your camera sees stays in this " +
              "page. The paper's darkness curve is invented." },
    drive: { label: "Sunday Drive", files: ["drive.elf"], lab: PRINTER_LAB, ladder: "own",
        note: "Sunday Drive, in French: any key, then ROULER with Space. Up arrow or W (UP) goes, and once more cruises faster; Down arrow " +
              "or S (DOWN) brakes, and pressed again backs up; Left and Right (BACK and M) steer, or choose the way before a " +
              "junction. Space (SHUTTER) is the horn, Esc (POWER) opens the menu: errands, night, who drives, and a postcard of the " +
              "drive (Return held for a second prints it above the camera; its darkness curve is invented)." },
    windup: { label: "Windup Post", files: ["windup.elf"], lab: PD1000_LAB, scene: true, ladder: "own",
        note: "Windup Post, in French or English (Up or Down arrow on the title), a toy town seen from above: Space starts. Up arrow or W (UP) " +
              "held goes, Down arrow or S (DOWN) brakes and backs up; Left and Right (BACK and M) turn; Return (PRINT) gets in and out of a car; Space " +
              "(SHUTTER) rolls a marble, or is the horn at the wheel; Esc (POWER) pauses. Follow the arrow to the parcel, then to its letter " +
              "box. Some parcels are pictures you take yourself; they hang on the roofs afterwards. Left arrow on the title: your portrait on " +
              "a stamp. Return held for a second after a shift prints a sheet above the camera (its darkness curve is invented)." },
    pagaille: { label: "La Grande Pagaille", files: ["pagaille.elf"], lab: PRINTER_LAB, ladder: "own",
        note: "La Grande Pagaille, in French: silly races in odd vehicles, on land, water, snow, the Moon and Mars. Any key, then Up and Down " +
              "arrows pick a line, Left and Right change it, Space starts. The vehicle accelerates by itself: Left and Right (BACK and M) steer, " +
              "Down arrow or S (DOWN) brakes and backs up, Up arrow or W (UP) is the turbo, Space (SHUTTER) the horn, Return (PRINT) the view, " +
              "Esc (POWER) pauses. Return held for a second over the results, or in the pause, prints a diploma above the camera (its " +
              "darkness curve is invented)." },
    stock: { label: "Stock firmware", files: ["stock-flash.bin"], lab: null,
        note: "The camera's own firmware, booted from its flash dump: the menu appears after about 2 seconds. Up/Down arrows move, SHUTTER " +
              "(Space) opens, Left arrow (BACK) returns, holding Esc (POWER) switches off. Settings, games and sounds work; there is " +
              "no camera picture (the photo and video modes keep the menu behind their bars), no memory card and no printing. What it " +
              "saves is forgotten at a restart." },
};
// A copy of the page made for some of the images (window.VPC_ONLY, set by its HTML: names separated by commas) offers only those,
// and starts with the first.
const only = window.VPC_ONLY ? window.VPC_ONLY.split(",") : null;
if (only) for (const name of Object.keys(PROGRAMS)) if (!only.includes(name)) delete PROGRAMS[name];
const firstName = only ? only[0] : Object.keys(PROGRAMS)[0];
let programName = new URLSearchParams(location.search).get("prog");
if (!(programName in PROGRAMS)) programName = firstName;
const program = () => PROGRAMS[programName];
/** The most emulated time one animation frame may run: beyond it time is dropped, not caught up. */
const MAX_STEP = 0.05;

let vpc = null;
const files = new Map();            // name -> Uint8Array: the program's, as fetched from assets/
const cardFiles = new Map();        // path on the memory card -> Uint8Array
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
/** The program's files and its card's, as [name, bytes] pairs. */
async function fetchAssets() {
    const { files, card = {} } = program();
    const all = pairs => Promise.all(pairs.map(async ([name, asset]) => [name, await fetchBytes("assets/" + asset)]));
    return Promise.all([all(files.map(name => [name, name])),
        all(Object.entries(card)).catch(error => { log(`(no memory card: ${error.message})`); return []; })]);
}
const needed = () => `Not found next to the page: ${program().files.map(name => "assets/" + name).join(", ")}.\n` +
    "Build it (cargo vpc build; DOOM: make -C doom/image), run emu/copy-assets.sh, then reload.";

// ---- launch and pacing
function start() {
    try {
        vpc.reset(); vpc.clearFiles();
        if (program().lab) vpc.setLab(program().lab);
        vpc.setLadder(new URLSearchParams(location.search).get("ladder") ?? program().ladder ?? "last");
        vpc.setKeys(new URLSearchParams(location.search).get("keys") ?? "first");
        for (const [name, data] of files) vpc.addFile(name, data);
        for (const [path, data] of cardFiles) vpc.addCardFile(path, data);
        log(vpc.launch());
    } catch (error) {
        running = false; show(`Cannot launch: ${error.message}`); return;
    }
    hide(); held.length = 0; applyKeys(); drawPaper(0); sceneSetup(); sceneFeed(true);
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
    sceneFeed(false);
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

// ---- the scene in front of the emulated sensors (programs with `scene`): 640 x 480 grey, from the computer's camera, a picture
// chosen by the user, or a made-up test scene; fed to the sensor input (lab.rs) about 15 times a second
const sceneCanvas = document.createElement("canvas"); sceneCanvas.width = 640; sceneCanvas.height = 480;
const sceneContext = sceneCanvas.getContext("2d", { willReadFrequently: true });
const sceneVideo = document.createElement("video"); sceneVideo.muted = true; sceneVideo.playsInline = true;
let sceneSource = "test", sceneStream = null, scenePicture = null, sceneSelfie = null, sceneLast = 0, sceneTried = false;
// The test scene is animated: a made-up world of 1600 x 1200, drawn once from a fixed seed, seen through a 640 x 480 view that drifts
// from place to place like a hand-held camera (a slow glide, a pause, a slight shake). Its places: a striped board (as
// rust-sdk/pd1000/tools/gen_scene.py's), a bush of short strokes, a page of print, a knot of cables, each alone on a plain wall; and
// a stretch of fine fabric that fills the whole view (detail everywhere, nothing standing out). Between them, soft boxes and the
// edges of the world. The pauses last long enough for pd1000's 1 s lock.
const SCENE_W = 1600, SCENE_H = 1200;
let sceneWorld = null;
function sceneWorldDraw() {
    const c = document.createElement("canvas"); c.width = SCENE_W; c.height = SCENE_H;
    const g = c.getContext("2d");
    let seed = 1000; const rnd = n => { seed = (seed * 1103515245 + 12345) >>> 0; return (seed >>> 8) % n; };
    const grey = v => `rgb(${v},${v},${v})`;
    const wall = g.createLinearGradient(0, 0, SCENE_W, SCENE_H); wall.addColorStop(0, "#5a5a5a"); wall.addColorStop(1, "#a8a8a8");
    g.fillStyle = wall; g.fillRect(0, 0, SCENE_W, SCENE_H);
    for (let i = 0; i < 18; ++i) { g.fillStyle = grey(70 + rnd(110)); g.fillRect(rnd(SCENE_W), rnd(SCENE_H), 60 + rnd(260), 40 + rnd(200)); }
    // the fabric, bottom right: a fine weave with noise, larger than the view
    for (let y = 700; y < 1200; y += 6) for (let x = 860; x < 1600; x += 6) {
        g.fillStyle = grey(((x - 860) / 6 + (y - 700) / 6) % 2 ? 150 + rnd(70) : 40 + rnd(60)); g.fillRect(x, y, 6, 6);
    }
    // a plain wall behind each place, then the place
    const plain = (x, y, w, h) => { g.fillStyle = grey(140 + rnd(30)); g.fillRect(x - w / 2, y - h / 2, w, h); };
    plain(330, 250, 560, 420);                                           // the striped board, top left
    for (let y = 200; y < 300; y += 9) for (let x = 240; x < 420; x += 6) {
        g.fillStyle = ((x - 240) / 6 + (y - 200) / 9) % 2 ? "#e6e6e6" : "#232323"; g.fillRect(x, y, 6, 9);
    }
    plain(1180, 260, 560, 420);                                          // the bush, top right
    g.lineWidth = 3;
    for (let i = 0; i < 260; ++i) {
        const a = rnd(628) / 100, r = rnd(85), x = 1180 + r * Math.cos(a), y = 260 + r * Math.sin(a) * 0.8, l = 8 + rnd(18), b = rnd(628) / 100;
        g.strokeStyle = rnd(2) ? "#1c1c1c" : "#ececec"; g.beginPath(); g.moveTo(x, y); g.lineTo(x + l * Math.cos(b), y + l * Math.sin(b)); g.stroke();
    }
    plain(330, 920, 560, 420);                                           // the page of print, bottom left
    g.fillStyle = "#f2f2f2"; g.fillRect(250, 850, 160, 140);
    for (let y = 862; y < 980; y += 11) for (let x = 262; x < 398;) {
        const w = 3 + rnd(14); if (x + w > 398) break;
        g.fillStyle = "#202020"; g.fillRect(x, y, w, 6); x += w + 3 + rnd(4);
    }
    plain(800, 600, 360, 300);                                           // the knot of cables, in the middle
    g.lineWidth = 5;
    for (let i = 0; i < 7; ++i) {
        const a = 20 + rnd(40), f = 0.03 + rnd(40) / 1000, ph = rnd(628) / 100, dy = rnd(60) - 30;
        g.strokeStyle = rnd(2) ? "#f0f0f0" : "#101010"; g.beginPath();
        for (let x = 720; x <= 880; x += 4) g.lineTo(x, 600 + dy + a * Math.sin(f * x + ph) * Math.cos((x - 800) / 50));
        g.stroke();
    }
    return c;
}
// where the view's centre goes: each stop is held `dwell` ms, the glide to the next takes `glide` ms
const SCENE_STOPS = [
    { x: 330, y: 250, dwell: 3500 }, { x: 640, y: 420, dwell: 600 }, { x: 1180, y: 260, dwell: 3500 },
    { x: 1250, y: 980, dwell: 3000 }, { x: 800, y: 600, dwell: 3500 }, { x: 330, y: 920, dwell: 3500 }, { x: 560, y: 700, dwell: 600 },
];
const SCENE_GLIDE = 2600;
function sceneViewAt(t) {
    const cycle = SCENE_STOPS.reduce((n, s) => n + s.dwell + SCENE_GLIDE, 0);
    t %= cycle;
    for (let i = 0; i < SCENE_STOPS.length; ++i) {
        const a = SCENE_STOPS[i], b = SCENE_STOPS[(i + 1) % SCENE_STOPS.length];
        if (t < a.dwell) return [a.x, a.y];
        t -= a.dwell;
        if (t < SCENE_GLIDE) { const u = t / SCENE_GLIDE, e = u * u * (3 - 2 * u); return [a.x + (b.x - a.x) * e, a.y + (b.y - a.y) * e]; }
        t -= SCENE_GLIDE;
    }
    return [SCENE_STOPS[0].x, SCENE_STOPS[0].y];
}
// Panorama's: a street 2000 wide, no two houses alike, swept to the right and back at a steady pace, so that a place gone past comes
// again. Three shots with 40 % in common take 1410.
const STREET_W = 2000, STREET_SPEED = 0.06;     // pixels a millisecond
let sceneStreet = null;
function sceneStreetDraw() {
    const c = document.createElement("canvas"); c.width = STREET_W; c.height = 500;
    const g = c.getContext("2d");
    let seed = 7; const rnd = n => { seed = (seed * 1103515245 + 12345) >>> 0; return (seed >>> 8) % n; };
    const box = (v, x, y, w, h) => { g.fillStyle = `rgb(${v},${v},${v})`; g.fillRect(x, y, w, h); };
    const sky = g.createLinearGradient(0, 0, 0, 420); sky.addColorStop(0, "#9a9a9a"); sky.addColorStop(1, "#dcdcdc");
    g.fillStyle = sky; g.fillRect(0, 0, STREET_W, 500);
    for (let x = -20; x < STREET_W;) {
        const w = 110 + rnd(120), h = 170 + rnd(190), top = 420 - h, wall = 95 + rnd(110);
        box(wall, x, top, w, h);
        g.fillStyle = "#3a3a3a"; g.beginPath(); g.moveTo(x - 8, top); g.lineTo(x + 20 + rnd(w - 40), top - 25 - rnd(45)); g.lineTo(x + w + 8, top); g.fill();
        box(60, x + 12 + rnd(w - 40), top - 38, 16, 38);
        const across = 2 + rnd(3), step = w / across;
        for (let y = top + 18; y < 350; y += 48 + rnd(16)) for (let i = 0; i < across; ++i) {
            const u = x + i * step + 8 + rnd(8), a = 18 + rnd(12), b = 24 + rnd(12), dark = 25 + rnd(60);
            box(235, u - 3, y - 3, a + 6, b + 6); box(dark, u, y, a, b);
            if (rnd(2)) box(235, u + a / 2 - 1, y, 2, b); else box(wall - 45, u - 9, y - 3, 6, b + 6);
        }
        box(30 + rnd(50), x + 14 + rnd(w - 60), 368, 28, 52);
        x += w + rnd(3) * 14;
    }
    box(120, 0, 420, STREET_W, 80); box(190, 0, 420, STREET_W, 7);
    for (let x = 30; x < STREET_W; x += 150 + rnd(120)) {        // trees and lamps in front
        if (rnd(3)) {
            box(45, x - 4, 330, 8, 95);
            for (let i = 0; i < 60; ++i) { const v = 30 + rnd(90); g.fillStyle = `rgb(${v},${v},${v})`; g.beginPath(); g.arc(x + rnd(80) - 40, 300 + rnd(80) - 40, 4 + rnd(9), 0, 7); g.fill(); }
        } else { box(20, x - 2, 250, 5, 175); box(245, x - 10, 238, 21, 14); }
    }
    return c;
}
function sceneStreetTest(now) {
    sceneStreet ??= sceneStreetDraw();
    const range = STREET_W - 640, t = now * STREET_SPEED % (2 * range), y = 8 + 4 * Math.sin(now / 900);
    sceneContext.drawImage(sceneStreet, t < range ? t : 2 * range - t, y, 640, 480, 0, 0, 640, 480);
}
/** The pictures of `test`, by program: fetched once. */
const sceneTests = {};
function scenePortrait(which) {
    const name = programName, all = sceneTests[name];
    if (all === undefined) {
        sceneTests[name] = null;
        Promise.all(program().test.map(async file => createImageBitmap(new Blob([await fetchBytes("assets/" + file)]))))
            .then(pictures => { sceneTests[name] = pictures; if (programName === name) sceneSelfieFeed(); })
            .catch(error => log(`(scene: ${error.message})`));
    }
    if (all) sceneCover(all[which], all[which].width, all[which].height, false);
    else { sceneContext.fillStyle = "#888"; sceneContext.fillRect(0, 0, 640, 480); }
}
function sceneTest(now) {
    if (program().test === "street") return sceneStreetTest(now);
    if (program().test) return scenePortrait(0);
    if (!sceneWorld) sceneWorld = sceneWorldDraw();
    const [cx, cy] = sceneViewAt(now);
    const sx = 3 * Math.sin(now / 370) + 2 * Math.sin(now / 157), sy = 3 * Math.sin(now / 410 + 1) + 2 * Math.sin(now / 193);   // the hand
    const ox = Math.max(0, Math.min(SCENE_W - 640, cx + sx - 320)), oy = Math.max(0, Math.min(SCENE_H - 480, cy + sy - 240));
    sceneContext.drawImage(sceneWorld, ox, oy, 640, 480, 0, 0, 640, 480);
}
// What the selfie lens sees: a made-up face with the test scene, the second picture if two were chosen, else the same as the front lens.
function sceneFace() {
    const g = sceneContext, wall = g.createLinearGradient(0, 0, 640, 480); wall.addColorStop(0, "#777"); wall.addColorStop(1, "#bbb");
    const oval = (x, y, a, b, colour) => { g.fillStyle = colour; g.beginPath(); g.ellipse(x, y, a, b, 0, 0, 7); g.fill(); };
    g.fillStyle = wall; g.fillRect(0, 0, 640, 480);
    oval(320, 520, 230, 130, "#444"); oval(320, 215, 142, 165, "#2a2a2a"); oval(320, 245, 120, 150, "#d8d8d8");
    for (const x of [272, 368]) { oval(x, 225, 22, 14, "#fff"); oval(x, 225, 9, 9, "#111"); g.fillStyle = "#333"; g.fillRect(x - 26, 196, 52, 7); }
    g.strokeStyle = "#555"; g.lineWidth = 6; g.beginPath(); g.moveTo(322, 235); g.lineTo(308, 285); g.lineTo(328, 288); g.stroke();
    g.beginPath(); g.arc(320, 295, 52, 0.35, Math.PI - 0.35); g.stroke();
    oval(425, 330, 8, 8, "#333");       // a mole on one cheek only: shows that the selfie lens mirrors
}
function sceneSelfieFeed() {
    if (!program().scene || !vpc) return;
    if (sceneSource === "test") Array.isArray(program().test) ? scenePortrait(1) : sceneFace();
    else if (sceneSource === "picture" && sceneSelfie) sceneCover(sceneSelfie, sceneSelfie.width, sceneSelfie.height, false);
    else { vpc.setSelfie(null); return; }
    vpc.setSelfie(sceneLuma());
}
function sceneLuma() {
    const rgba = sceneContext.getImageData(0, 0, 640, 480).data, luma = new Uint8Array(640 * 480);
    for (let i = 0, j = 0; i < luma.length; ++i, j += 4) luma[i] = (77 * rgba[j] + 150 * rgba[j + 1] + 29 * rgba[j + 2]) >> 8;
    return luma;
}
function sceneCover(source, w, h, mirror) {     // fill the 4:3 frame, cropping the longer side
    const scale = Math.max(640 / w, 480 / h), dw = w * scale, dh = h * scale;
    sceneContext.save();
    if (mirror) { sceneContext.translate(640, 0); sceneContext.scale(-1, 1); }
    sceneContext.drawImage(source, (640 - dw) / 2, (480 - dh) / 2, dw, dh);
    sceneContext.restore();
}
async function sceneCamera() {
    try {
        sceneStream = await navigator.mediaDevices.getUserMedia({ video: { width: { ideal: 640 }, height: { ideal: 480 }, facingMode: "environment" }, audio: false });
        sceneVideo.srcObject = sceneStream; await sceneVideo.play(); sceneSource = "camera"; sceneSay("");
    } catch (error) {
        console.info("no camera for the scene:", error.message); sceneSource = "test";
        const why = !navigator.mediaDevices ? "this page has no access to cameras" :
            error.name === "NotAllowedError" ? "camera access was refused (by you, the browser or the page's host)" :
            error.name === "NotFoundError" ? "no camera was found" : error.message;
        sceneSay(`Your camera is not available: ${why}. Using the test scene. The page served by emu/serve.py on your computer can use it.`);
        log(`(scene: no camera: ${error.name}: ${error.message})\n`);
    }
    sceneShow();
}
function sceneSay(text) { $("scenemsg").textContent = text; $("scenemsg").hidden = !text; }
function sceneStop() { if (sceneStream) { for (const t of sceneStream.getTracks()) t.stop(); sceneStream = null; } }
function sceneSetup() {
    $("scenebar").hidden = !program().scene;
    if (!program().scene) { sceneStop(); if (sceneSource === "camera") sceneSource = "test"; return; }
    if (!sceneTried) { sceneTried = true; sceneCamera(); }       // asked once; afterwards the user picks with the buttons
    sceneShow();
}
function sceneShow() {
    for (const [id, name] of [["scenecam", "camera"], ["scenetest", "test"], ["scenepic", "picture"]]) $(id).setAttribute("aria-pressed", sceneSource === name);
    sceneSelfieFeed();
}
function sceneFeed(force) {
    if (!program().scene || !vpc || !running) return;
    const now = performance.now();
    if (!force && now - sceneLast < 66) return;
    if (sceneSource === "camera" && !(sceneVideo.readyState >= 2)) return;
    sceneLast = now;
    if (sceneSource === "camera") sceneCover(sceneVideo, sceneVideo.videoWidth, sceneVideo.videoHeight, true);
    else if (sceneSource === "picture" && scenePicture) sceneCover(scenePicture, scenePicture.width, scenePicture.height, false);
    else sceneTest(now);
    vpc.setScene(sceneLuma());
}
$("scenecam").addEventListener("click", () => { $("scenecam").blur(); if (sceneStream) { sceneSource = "camera"; sceneShow(); } else sceneCamera(); });
$("scenetest").addEventListener("click", () => { $("scenetest").blur(); sceneStop(); sceneSource = "test"; sceneSay(""); sceneShow(); });
$("scenepic").addEventListener("click", () => { $("scenepic").blur(); $("scenefile").click(); });
$("scenefile").addEventListener("change", async () => {
    const [file, second] = $("scenefile").files; if (!file) return;
    try { const front = await createImageBitmap(file); sceneSelfie = second ? await createImageBitmap(second) : null; scenePicture = front; sceneStop(); sceneSource = "picture"; sceneSay(""); } catch (error) { log(`(scene: cannot read ${file.name}${second ? ` or ${second.name}` : ""})\n`); }
    sceneShow();
});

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
const keyOf = code => program().keyboard?.[code] ?? KEYBOARD[code];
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
    if (!event.repeat) press("kb:" + event.code, keyOf(event.code));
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
    running = false; files.clear(); cardFiles.clear(); releaseAll(); logLines.length = 0; log("");
    let fetched;
    try { fetched = await fetchAssets(); }
    catch (error) {
        if (mine !== loads) return;
        console.info("assets not fetched:", error.message); files.clear(); show(needed()); $("stats").textContent = "image not found"; return;
    }
    if (mine !== loads) return;
    for (const [name, data] of fetched[0]) files.set(name, data);
    for (const [path, data] of fetched[1]) cardFiles.set(path, data);
    start();
}
choice.addEventListener("change", () => {
    programName = choice.value;
    const url = new URL(location.href);
    if (programName === firstName) url.searchParams.delete("prog"); else url.searchParams.set("prog", programName);
    try { history.replaceState(null, "", url); } catch { /* a sandboxed copy of the page */ }
    choice.blur();                  // the keyboard drives the camera, not the menu
    if (vpc) load();
});

// ---- go
window.vpcemu = { get vpc() { return vpc; }, stats, files, logLines, get program() { return programName; } };    // for the console and the headless check
(async () => {
    try { vpc = await Vpc.load(fetch("vpc.wasm", { cache: "no-store" })); }
    catch (error) { show(`Cannot load vpc.wasm (${error.message}). Build it with emu/build-web.sh.`); $("stats").textContent = "not loaded"; return; }
    requestAnimationFrame(frame);
    await load();
})();

// ---- photo frame: if camera.png sits next to the page, lay the screen and the keys over it (style.css, .camera.photo)
{
    const picture = new Image();
    picture.onload = () => document.getElementById("camera").classList.add("photo");
    picture.src = "camera.png";
}
