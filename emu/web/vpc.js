// Glue between JavaScript and vpc.wasm (the emulator core). Used by the page (app.js) and by the node check
// (tools/node-run.mjs). The module has no imports; everything goes through its exports and its memory.
export const KEY_NAMES = ["POWER", "UP", "SHUTTER", "BACK", "M", "PRINT", "DOWN"];
export const STOP_NAMES = ["running", "the payload returned to the BootROM loader", "the image jumped to the BootROM loader entry",
    "execution entered the BootROM, and there is none", "CPU fault without a handler", "watchdog reset requested",
    "power-off sequence sent to the PMIC", "quit", "the watchdog expired: the camera would restart here",
    "the emulator refused a write that could damage the camera", "the CPU went to run code in the PSRAM, which nothing has started",
    "the CPU stopped, as the camera's does until its watchdog restarts it"];
export const VIEW_W = 320, VIEW_H = 240, PAPER_DOTS = 384;

export class Vpc {
    /** source: a Response (or a promise of one) for vpc.wasm, or its bytes. */
    static async load(source) {
        let result;
        if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) result = await WebAssembly.instantiate(source, {});
        else {
            const response = await source;
            if (!response.ok) throw new Error(`vpc.wasm: HTTP ${response.status}`);
            // instantiateStreaming needs the application/wasm type; fall back to the bytes when a server lacks it
            if (WebAssembly.instantiateStreaming && (response.headers.get("content-type") || "").startsWith("application/wasm"))
                result = await WebAssembly.instantiateStreaming(response, {});
            else result = await WebAssembly.instantiate(await response.arrayBuffer(), {});
        }
        return new Vpc(result.instance.exports);
    }
    constructor(exports) { this.x = exports; this.encoder = new TextEncoder(); this.decoder = new TextDecoder(); }
    bytes(pointer, length) { return new Uint8Array(this.x.memory.buffer, pointer, length); }   // a view: use before the next call
    give(data) {
        const pointer = this.x.vpc_alloc(data.length);
        this.bytes(pointer, data.length).set(data);
        return pointer;
    }
    /** A program (*.elf), or bootrom.bin, bootrom-hidden.bin and *flash.bin to boot from the flash. */
    addFile(name, data) {
        const n = this.encoder.encode(name), np = this.give(n), dp = this.give(data);
        this.x.vpc_add_file(np, n.length, dp, data.length);
        this.x.vpc_free(np, n.length); this.x.vpc_free(dp, data.length);
    }
    /** A file for the memory card, by its path there: launch() then starts with a card holding the files given. */
    addCardFile(path, data) {
        const n = this.encoder.encode(path), np = this.give(n), dp = this.give(data);
        this.x.vpc_add_card_file(np, n.length, dp, data.length);
        this.x.vpc_free(np, n.length); this.x.vpc_free(dp, data.length);
    }
    reset() { this.x.vpc_reset(); }
    /** Forgets the files given so far, the card's too (reset() keeps them). */
    clearFiles() { this.x.vpc_clear_files(); }
    /** Starts the program given, or without one boots from the flash; returns the loader's notes, throws with its message on an error. */
    launch() { return this.started(this.x.vpc_launch()); }
    started(failed) {
        const text = this.decoder.decode(this.bytes(this.x.vpc_message_ptr(), this.x.vpc_message_len()).slice());
        if (failed) throw new Error(text);
        return text;
    }
    /** Bench models for the next launch (emu/core/src/lab.rs), "NAME=value;..."; call after reset(), before launch(). */
    setLab(text) {
        const t = this.encoder.encode(text), p = this.give(t);
        const failed = this.x.vpc_set_lab(p, t.length); this.x.vpc_free(p, t.length);
        if (failed) throw new Error(this.decoder.decode(this.bytes(this.x.vpc_message_ptr(), this.x.vpc_message_len()).slice()));
    }
    /** The sensor input's scene: 640 x 480 bytes of luma (lab.rs; only with DVP in the bench models). */
    setScene(luma) { const p = this.give(luma); const failed = this.x.vpc_set_scene(p, luma.length); this.x.vpc_free(p, luma.length); return !failed; }
    /** The same for the selfie lens alone; null: it sees the other lens's scene again. */
    setSelfie(luma) {
        const n = luma ? luma.length : 0, p = luma ? this.give(luma) : 0;
        const failed = this.x.vpc_set_selfie(p, n); if (n) this.x.vpc_free(p, n); return !failed;
    }
    /** Printed paper: rows so far, lowest changed row since the last call (-1: none), RGBA rows (a copy), tear-off. */
    get paperRows() { return this.x.vpc_paper_rows(); }
    paperDirty() { return this.x.vpc_paper_dirty(); }
    paperRgba(first, count) { const p = this.x.vpc_paper_rgba(first, count); return new Uint8ClampedArray(this.x.memory.buffer, p, PAPER_DOTS * count * 4).slice(); }
    paperClear() { this.x.vpc_paper_clear(); }
    key(index, pressed) { this.x.vpc_key(index, pressed ? 1 : 0); }
    releaseAll() { this.x.vpc_release_all(); }
    /** "last" (one key at a time), or two guesses at what several keys read together: "own", "chain". */
    setLadder(name) { this.x.vpc_set_ladder(Math.max(0, ["last", "own", "chain"].indexOf(name))); }
    /** The keys' own values: "first" or "second" (the two cameras measured), or "UP=133,M=705" for some of them. */
    setKeys(text) {
        if (text === "first" || text === "second") return this.x.vpc_set_key_camera(text === "second" ? 1 : 0);
        for (const [name, value] of text.split(",").map(part => part.split("="))) {
            const key = KEY_NAMES.indexOf(name.toUpperCase());
            if (key >= 0) this.x.vpc_set_key_value(key, Number(value));
        }
    }
    scriptKey(at, duration, index) { this.x.vpc_script_key(at, duration, index); }
    /** Runs `seconds` of emulated time; returns the stop reason (0 = still running). */
    advance(seconds) { return this.x.vpc_advance(seconds); }
    /** The picture, 320 x 240 RGBA: a view into the module's memory, valid until the next call. */
    picture() { const p = this.x.vpc_render(); return new Uint8ClampedArray(this.x.memory.buffer, p, VIEW_W * VIEW_H * 4); }
    /** The DAC samples produced since the last call (a copy) and their rate. */
    takeAudio() {
        const n = this.x.vpc_audio_len();
        const samples = new Int16Array(this.x.memory.buffer, this.x.vpc_audio_ptr(), n).slice();
        const rate = this.x.vpc_audio_rate();
        this.x.vpc_audio_clear();
        return { samples, rate };
    }
    /** Emulator log and UART console text produced since the last call. */
    takeLog() {
        const n = this.x.vpc_log_len();
        if (!n) return "";
        const text = this.decoder.decode(this.bytes(this.x.vpc_log_ptr(), n).slice());
        this.x.vpc_log_clear();
        return text;
    }
    get now() { return this.x.vpc_now(); }
    get nowPs() { return this.x.vpc_now_ps(); }             // BigInt
    get cycles() { return this.x.vpc_cycles(); }            // BigInt
    get pc() { return this.x.vpc_pc() >>> 0; }
    get cpuHz() { return this.x.vpc_cpu_hz() >>> 0; }
    get stopReason() { return this.x.vpc_stop_reason(); }
    get frames() { return Number(this.x.vpc_frames()); }
    get panelPixels() { return this.x.vpc_panel_pixels(); } // BigInt
    hash(what) { return BigInt.asUintN(64, this.x.vpc_hash(what)); }    // 0 picture, 1 RAM, 2 registers
    counter(what) { return this.x.vpc_counter(what); }      // 0 BootROM bytes read, 1 SPI flash bytes
}
