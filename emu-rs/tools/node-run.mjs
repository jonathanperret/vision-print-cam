#!/usr/bin/env node
// Run the scripted session of tools/session.sh through web/vpc.wasm in node (no browser) and print the same
// [trace] lines as `vpcemu-rs --trace`, so tools/compare-trace.py can check the wasm build against the native one.
//   node tools/node-run.mjs [--seconds N] [--rgba DIR]    (assets from web/assets/, see copy-assets.sh)
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Vpc, KEY_NAMES, STOP_NAMES } from "../web/vpc.js";

const here = dirname(fileURLToPath(import.meta.url)), web = join(here, "..", "web");
const session = Object.fromEntries(readFileSync(join(here, "session.sh"), "utf8").split("\n")
    .map(line => line.match(/^(\w+)="?([^"]*)"?$/)).filter(Boolean).map(m => [m[1], m[2]]));
const option = name => { const i = process.argv.indexOf(name); return i < 0 ? null : process.argv[i + 1]; };
const seconds = Number(option("--seconds") ?? session.SESSION_SECONDS), rgbaDir = option("--rgba");

const vpc = await Vpc.load(readFileSync(join(web, "vpc.wasm")));
const manifest = readFileSync(join(web, "assets", "doom.manifest.json"));
vpc.addFile("doom.manifest.json", manifest);
for (const s of JSON.parse(manifest.toString()).segments) vpc.addFile(s.file, readFileSync(join(web, "assets", s.file)));
vpc.addFile("doom1_e1m1.wad", readFileSync(join(web, "assets", "doom1_e1m1.wad")));
process.stderr.write(vpc.launch());
for (const k of session.SESSION_KEYS.split(" ")) { const [at, name, d] = k.split(":"); vpc.scriptKey(Number(at), Number(d), KEY_NAMES.indexOf(name)); }

const hex = (v, n) => v.toString(16).padStart(n, "0");
const t0 = performance.now();
let host = 0;
for (const t of [...session.SESSION_SHOTS.split(" ").map(Number).filter(t => t < seconds), seconds]) {
    const start = performance.now();
    vpc.advance(t - Number(vpc.nowPs) / 1e12);          // stops at the first millisecond slice boundary at or after t
    host += performance.now() - start;
    const log = vpc.takeLog(); if (log) process.stderr.write(log);
    vpc.takeAudio();
    console.log(`[trace] t_ps=${vpc.nowPs} cycles=${vpc.cycles} pc=${hex(vpc.pc, 8)} fb=${hex(vpc.hash(0), 16)} ram=${hex(vpc.hash(1), 16)} regs=${hex(vpc.hash(2), 16)} frames=${vpc.frames} pixels=${vpc.panelPixels}`);
    if (rgbaDir) { mkdirSync(rgbaDir, { recursive: true }); writeFileSync(join(rgbaDir, `shot-${t}.rgba`), vpc.picture()); }
    if (vpc.stopReason) break;
}
console.log(`node wasm: ${vpc.now.toFixed(3)} emulated seconds in ${(host / 1000).toFixed(3)} s of advance() (${(vpc.now / (host / 1000)).toFixed(2)}x), ` +
    `${(performance.now() - t0) / 1000 | 0} s in all, ${vpc.stopReason ? STOP_NAMES[vpc.stopReason] : "still running"}; ${vpc.frames} DMA frames; ` +
    `${vpc.counter(0)} BootROM bytes read, ${vpc.counter(1)} SPI flash bytes; node ${process.version}`);
