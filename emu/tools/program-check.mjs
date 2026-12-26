#!/usr/bin/env node
// Runs small programs of ours in web/vpc.wasm under node, with scripted keys, and checks what they say on the UART console and that
// they draw. No browser: every wait is emulated time, so a run gives the same result on any machine. (That the wasm build behaves
// exactly as the native one is node-run.mjs's check; the page around it is browser-check.mjs's.)
//   ./build-web.sh && node tools/program-check.mjs
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Vpc, KEY_NAMES, STOP_NAMES } from "../web/vpc.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const wasm = readFileSync(join(root, "emu", "web", "vpc.wasm"));
// steps: at `at` emulated seconds the console has said `says` since the step before, and the picture is a new one with more than `lit`
// pixels that are not black. keys: at:NAME:seconds, as vpcemu's --key. values: whose keys (setKeys in vpc.js). card: path on the memory card -> file (none: no card).
const RUNS = [
    { name: "Rust example", file: "rust-sdk/example/build/hello.elf", keys: "3:SHUTTER:0.3", steps: [
        { at: 2.9, says: "HELLO-RUST: idle", lit: 20000, what: "runs and draws its picture" },
        { at: 5, says: "RUST PANIC: panicked at", lit: 0, what: "SHUTTER makes it panic (message on the console, panic screen)" }] },
    { name: "Rust demo", file: "rust-sdk/demo/build/demo.elf", keys: "3:SHUTTER:0.3", steps: [
        { at: 2.9, says: "VPC-DEMO: MENU", lit: 20000, what: "shows its menu" },
        { at: 6, says: "VPC-DEMO: FIRE", lit: 20000, what: "SHUTTER opens its FIRE screen" }] },
    { name: "Launcher, with a card", file: "rust-sdk/launcher/build/launcher.elf", keys: "4:SHUTTER:0.3",
        card: { "APPS/demo.elf": "rust-sdk/demo/build/demo.elf", "APPS/hello.elf": "rust-sdk/example/build/hello.elf" }, steps: [
        { at: 3.9, says: "launcher: card Ok(()), 2 programs", lit: 5000, what: "lists the two programs of its card" },
        { at: 9, says: "VPC-DEMO: MENU", lit: 20000, what: "SHUTTER starts the first of them" }] },
    { name: "Camera, with a card", file: "rust-sdk/camera-app/build/camera.elf",
        keys: "3:DOWN:0.15 3.5:DOWN:0.15 4:DOWN:0.15 4.6:SHUTTER:0.2 7:DOWN:0.15 7.5:UP:0.15 8.5:SHUTTER:0.2 15:POWER:3.5",
        card: { "APPS/camera.elf": "rust-sdk/camera-app/build/camera.elf", "APPS/Balade.elf": "rust-sdk/drive/build/drive.elf",
            "APPS/Poste à ressort.elf": "rust-sdk/windup/build/windup.elf" }, steps: [
        { at: 2.9, says: "camera: build", lit: 20000, what: "shows its menu" },
        { at: 6.5, says: "camera: 2 applications", lit: 20000, what: "Applications lists the two games of its card" },
        { at: 14, says: "DRIVE: build", lit: 20000, what: "SHUTTER starts the first of them" },
        { at: 25, says: "camera: build", lit: 20000, what: "POWER held comes back to the camera" }] },
    { name: "Key measurement, the second camera's keys", file: "rust-sdk/keymeasure/build/keys.elf", keys: "1:UP:6", values: "second", steps: [
        { at: 6, says: "KM NOTHING 133 133", lit: 1000, what: "reads UP as on that camera (it asks for no key: UP is what it finds)" }] },
    { name: "DOOM", file: "doom/image/build/doom.elf", keys: "4:SHUTTER:0.2 5:SHUTTER:0.2 6:SHUTTER:0.2 7:SHUTTER:0.2",
        card: { "APPS/doom1.wad": "doom/image/build/doom1.wad" }, steps: [
        { at: 3.9, says: "bytes always loaded", lit: 20000, what: "reads its data from the card and shows the title" },
        { at: 11, says: "E1M1: ", lit: 20000, what: "a new game loads the first level" }] },
];

let failures = 0;
for (const { name, file, card = {}, keys, values, steps } of RUNS) {
    const vpc = await Vpc.load(wasm);
    vpc.addFile("program.elf", readFileSync(join(root, file)));
    for (const [path, source] of Object.entries(card)) vpc.addCardFile(path, readFileSync(join(root, source)));
    if (values) { vpc.setLadder("own"); vpc.setKeys(values); }
    vpc.launch();
    for (const k of keys.split(" ")) { const [at, key, d] = k.split(":"); vpc.scriptKey(Number(at), Number(d), KEY_NAMES.indexOf(key)); }
    let before = vpc.hash(0);
    for (const { at, says, lit, what } of steps) {
        vpc.advance(at - vpc.now); vpc.takeAudio();
        const text = vpc.takeLog(), picture = vpc.picture(), wrong = [];
        let n = 0; for (let i = 0; i < picture.length; i += 4) if (picture[i] | picture[i + 1] | picture[i + 2]) ++n;
        const now = vpc.hash(0);
        if (vpc.stopReason) wrong.push(`stopped at ${vpc.now.toFixed(3)} s: ${STOP_NAMES[vpc.stopReason]}`);
        if (!text.split("\n").some(line => line.startsWith("[uart") && line.includes(says))) wrong.push(`the console did not say "${says}"`);
        if (n <= lit) wrong.push(`${n} pixels lit, not more than ${lit}`);
        if (now === before) wrong.push("the picture has not changed");
        before = now;
        console.log(`${wrong.length ? "FAIL" : "ok  "} ${name}, ${at} s: ${what}${wrong.length ? ": " + wrong.join("; ") : ` (${n} pixels lit)`}`);
        if (wrong.length) { ++failures; console.log(text.split("\n").filter(line => line.startsWith("[uart")).slice(-10).join("\n")); }
    }
}
console.log(failures ? `RESULT: ${failures} problems` : "RESULT: all program checks passed");
process.exit(failures ? 1 : 0);
