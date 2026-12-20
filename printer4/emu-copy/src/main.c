/* vpcemu: command line, RAM launch as tools/doomlaunch.py does it, key and screenshot schedule, SDL window, loader pipe. */
#include "emu.h"
#include <stdlib.h>
#include <stdarg.h>
#include <ctype.h>
#include <libgen.h>
#include <limits.h>
#include <unistd.h>
#include <time.h>
#ifdef HAVE_SDL
#include <SDL.h>
#endif

static char root[PATH_MAX];
static void die(const char *format, ...) { va_list ap; va_start(ap, format); fprintf(stderr, "vpcemu: "); vfprintf(stderr, format, ap); fputc('\n', stderr); va_end(ap); exit(2); }
static uint8_t *slurp(const char *path, size_t *size) {
    FILE *f = fopen(path, "rb"); if (!f) die("cannot open %s", path);
    fseek(f, 0, SEEK_END); long n = ftell(f); fseek(f, 0, SEEK_SET);
    uint8_t *p = malloc((size_t)n + 1); if (fread(p, 1, (size_t)n, f) != (size_t)n) die("cannot read %s", path);
    fclose(f); p[n] = 0; *size = (size_t)n; return p;
}
static void put(uint32_t address, const void *data, size_t length, const char *what) {
    uint8_t *p = mem_ptr(address, (uint32_t)length, 1); if (!p) die("%s at %08x + %zu is outside memory", what, address, length);
    if (data) memcpy(p, data, length); else memset(p, 0, length);
}

/* ---- keys: the ladder values a running image read on the real camera (AGENTS.md, logs/keys-165958.log) */
static const struct { const char *name; unsigned adc; } keys[] = {
    {"POWER", 6}, {"UP", 131}, {"SHUTTER", 240}, {"BACK", 514}, {"M", 705}, {"PRINT", 788}, {"DOWN", 916} };
#define NKEYS 7
#define ADC_IDLE 1023
static int key_index(const char *name) { for (int i = 0; i < NKEYS; ++i) if (!strcasecmp(name, keys[i].name)) return i; return -1; }

static struct { double at, until; int key; } script[256]; static unsigned script_n;
static struct { double at; char path[PATH_MAX]; int done; } shots[256]; static unsigned shots_n;
static double shot_every; static char shot_prefix[PATH_MAX]; static unsigned shot_seq; static double shot_next;
static unsigned scale = 1;
static int held[NKEYS + 1], held_n;            /* keyboard: the key pressed last wins (one ladder, one value) */

static void screenshot(const char *path) {
    static uint32_t image[VIEW_W * VIEW_H];
    panel_render(image, soc_backlight());
    if (png_write(path, image, VIEW_W, VIEW_H, scale)) fprintf(stderr, "vpcemu: cannot write %s\n", path);
    else fprintf(stderr, "[shot %9.4fs] %s\n", (double)now_ps() / 1e12, path);
}
static void schedule(double t) {
    int key = -1;
    for (unsigned i = 0; i < script_n; ++i) if (t >= script[i].at && t < script[i].until) key = script[i].key;
    if (key < 0 && held_n) key = held[held_n - 1];
    soc_set_key_adc(key < 0 ? ADC_IDLE : keys[key].adc);
    for (unsigned i = 0; i < shots_n; ++i) if (!shots[i].done && t >= shots[i].at) { shots[i].done = 1; screenshot(shots[i].path); }
    if (shot_every > 0 && t >= shot_next) { char path[PATH_MAX + 32]; snprintf(path, sizeof path, "%s%04u.png", shot_prefix, shot_seq++); screenshot(path); shot_next += shot_every; }
}
/* Run the CPU for the given emulated time, in one-millisecond slices. */
static void advance(double seconds) {
    uint64_t end = now_ps() + (uint64_t)(seconds * 1e12);
    while (!stop_reason && now_ps() < end) {
        schedule((double)now_ps() / 1e12);
        cpu_run(cycles + cpu_hz / 1000);
        soc_service();
    }
}

/* ---- the manifest: just the fields tools/doomlaunch.py uses */
static const char *jfind(const char *s, const char *key) {
    char pattern[64]; snprintf(pattern, sizeof pattern, "\"%s\"", key);
    const char *p = strstr(s, pattern); if (!p) return NULL;
    p += strlen(pattern); while (isspace((unsigned char)*p)) ++p;
    return *p == ':' ? p + 1 : NULL;
}
static long long jnum(const char *p) { return p ? strtoll(p, NULL, 10) : -1; }
static uint32_t load_doom(const char *manifest_path, const char *wad_path, int ram_zero) {
    size_t n; char *js = (char *)slurp(manifest_path, &n);
    char dir[PATH_MAX]; snprintf(dir, sizeof dir, "%s", manifest_path); char *d = dirname(dir);
    const char *board = jfind(js, "board");
    if (!board || !strstr(board, "\"vision-211646\"") || strstr(board, "\"vision-211646\"") > board + 4) die("%s is not for board vision-211646", manifest_path);
    if (!ram_zero) { uint32_t x = 0x2545f491; for (uint32_t i = 0; i < DDR_SIZE; i += 4) { x ^= x << 13; x ^= x >> 17; x ^= x << 5; memcpy(ddr + i, &x, 4); } }
    const char *p = jfind(js, "reservations"); if (!p) die("no reservations in the manifest");
    for (p = strchr(p, '[') + 1;;) {
        while (*p && *p != '[' && *p != ']') ++p;
        if (*p != '[') break;
        char *e; long long address = strtoll(p + 1, &e, 10); long long length = strtoll(strchr(e, ',') + 1, &e, 10);
        put((uint32_t)address, NULL, (size_t)length, "reservation"); p = strchr(e, ']') + 1;
        fprintf(stderr, "  clear window 0x%08llx + %lld\n", address, length);
    }
    p = jfind(js, "segments"); if (!p) die("no segments in the manifest");
    for (;;) {
        const char *open = strchr(p, '{'), *end = strchr(p, ']'); if (!open || (end && end < open)) break;
        const char *close = strchr(open, '}'); char object[1024]; snprintf(object, sizeof object, "%.*s", (int)(close - open), open);
        long long address = jnum(jfind(object, "address")), bytes = jnum(jfind(object, "bytes"));
        const char *f = jfind(object, "file"); char name[256] = "", path[PATH_MAX + 300];
        if (f) sscanf(f, " \"%255[^\"]\"", name);
        snprintf(path, sizeof path, "%s/%s", d, name);
        size_t size; uint8_t *data = slurp(path, &size);
        if ((long long)size != bytes) die("segment %s: %zu bytes, the manifest says %lld", name, size, bytes);
        put((uint32_t)address, data, size, "segment"); free(data);
        fprintf(stderr, "  segment 0x%08llx %s %zu bytes\n", address, name, size);
        p = close + 1;
    }
    put(0x0217fff0, NULL, 16, "WAD footer");
    if (wad_path) {
        size_t size; uint8_t *wad = slurp(wad_path, &size);
        if (size < 12 || memcmp(wad, "IWAD", 4) || size > 0x180000 - 16) die("%s is not an IWAD or does not fit the WAD buffer", wad_path);
        put(DDR_BASE, wad, size, "WAD");
        uint32_t footer[4] = { 0x44415744, (uint32_t)size, ~(uint32_t)size, 0 };
        put(0x0217fff0, footer, 16, "WAD footer"); free(wad);
        fprintf(stderr, "  WAD %s %zu bytes at 0x02000000, footer at 0x0217fff0\n", wad_path, size);
    }
    long long entry = jnum(jfind(js, "entry")); if (entry < 0 || entry % 4) die("bad entry point");
    free(js);
    return (uint32_t)entry;
}
/* The BootROM's 0xCB helper (0x102530): r3 = the command's address argument, r9 = the instruction after its l.jalr, on the loader's stack. */
static void enter(uint32_t entry, uint32_t parameter) {
    memset(R, 0, sizeof R); R[1] = LOADER_SP; R[3] = parameter; R[6] = entry; R[9] = ROM_RETURN; PC = entry; stop_reason = RUNNING;
}

/* ---- loader pipe: lets a script play the host side of a BootROM-loader session (emu/tools/run_lcdprobe.py) */
static void loader_pipe(void) {
    char line[1 << 16];
    while (fgets(line, sizeof line, stdin)) {
        char command[16] = ""; unsigned a = 0, b = 0; int used = 0;
        sscanf(line, "%15s %x %x%n", command, &a, &b, &used);
        if (!strcmp(command, "w")) {                              /* w ADDRESS HEXBYTES */
            const char *hex = line + 2; while (*hex == ' ') ++hex; while (isxdigit((unsigned char)*hex)) ++hex; while (*hex == ' ') ++hex;
            uint32_t address = a; unsigned byte;
            for (; sscanf(hex, "%2x", &byte) == 1; hex += 2, ++address) { uint8_t *p = mem_ptr(address, 1, 1); if (!p) { printf("error\n"); goto flush; } *p = (uint8_t)byte; }
            printf("ok\n");
        } else if (!strcmp(command, "r")) {                       /* r ADDRESS LENGTH */
            const uint8_t *p = mem_ptr(a, b, 0); if (!p) printf("error"); else for (unsigned i = 0; i < b; ++i) printf("%02x", p[i]);
            printf("\n");
        } else if (!strcmp(command, "call")) {                    /* call ENTRY PARAMETER: until it returns to the loader, at most 60 emulated seconds */
            enter(a, b); advance(60.0);
            printf("%s\n", stop_reason == STOP_RETURN ? "ok" : stop_reason ? stop_names[stop_reason] : "timeout");
            if (stop_reason == STOP_RETURN) stop_reason = RUNNING;
        } else if (!strcmp(command, "sleep")) {                   /* sleep MILLISECONDS (hex): time passes, no code runs */
            cycles += (uint64_t)a * (cpu_hz / 1000); soc_service(); printf("ok\n");
        } else if (!strcmp(command, "shot")) {
            char *path = line + 5; path[strcspn(path, "\r\n")] = 0; screenshot(path); printf("ok\n");
        } else if (!strcmp(command, "quit")) break;
        else printf("error\n");
    flush:
        fflush(stdout);
    }
}

#ifdef HAVE_SDL
static SDL_AudioDeviceID audio_device; static unsigned audio_rate;
static void sdl_audio(const int16_t *samples, unsigned count, unsigned rate) {
    if (!audio_device || rate != audio_rate) {
        if (audio_device) SDL_CloseAudioDevice(audio_device);
        SDL_AudioSpec want = { .freq = (int)rate, .format = AUDIO_S16SYS, .channels = 1, .samples = 512 };
        audio_device = SDL_OpenAudioDevice(NULL, 0, &want, NULL, 0); audio_rate = rate;
        if (!audio_device) { fprintf(stderr, "vpcemu: no audio device: %s\n", SDL_GetError()); audio_sink = NULL; return; }
        SDL_PauseAudioDevice(audio_device, 0);
    }
    if (SDL_GetQueuedAudioSize(audio_device) > rate / 2) return;          /* more than 250 ms queued: the emulator ran ahead, drop */
    SDL_QueueAudio(audio_device, samples, count * 2);
}
static int sdl_key(SDL_Keycode k) {
    switch (k) {
    case SDLK_UP: case SDLK_w: return 1;
    case SDLK_DOWN: case SDLK_s: return 6;
    case SDLK_LEFT: case SDLK_a: return 3;
    case SDLK_RIGHT: case SDLK_d: return 4;
    case SDLK_SPACE: case SDLK_LCTRL: case SDLK_RCTRL: return 2;
    case SDLK_RETURN: case SDLK_e: return 5;
    case SDLK_ESCAPE: case SDLK_p: case SDLK_TAB: return 0;
    }
    return -1;
}
static void window(double limit, int mute) {
    if (SDL_Init(SDL_INIT_VIDEO | (mute ? 0 : SDL_INIT_AUDIO))) die("SDL: %s", SDL_GetError());
    unsigned zoom = scale < 2 ? 3 : scale;
    SDL_Window *w = SDL_CreateWindow("vpcemu - Vision Print Camera 211646", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, (int)(VIEW_W * zoom), (int)(VIEW_H * zoom), SDL_WINDOW_RESIZABLE);
    if (!w) die("SDL window: %s", SDL_GetError());
    SDL_Renderer *r = SDL_CreateRenderer(w, -1, SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC);
    if (!r) r = SDL_CreateRenderer(w, -1, 0);
    SDL_RenderSetLogicalSize(r, VIEW_W, VIEW_H);
    SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "0");
    SDL_Texture *t = SDL_CreateTexture(r, SDL_PIXELFORMAT_ARGB8888, SDL_TEXTUREACCESS_STREAMING, VIEW_W, VIEW_H);
    if (!mute) audio_sink = sdl_audio;
    static uint32_t image[VIEW_W * VIEW_H];
    uint64_t t0 = SDL_GetPerformanceCounter(), frequency = SDL_GetPerformanceFrequency(), last_title = t0, last_frames = 0;
    double emu0 = (double)now_ps() / 1e12, lag = 0, title_emu = emu0; int running = 1, reported = 0;
    while (running) {
        SDL_Event e;
        while (SDL_PollEvent(&e)) {
            if (e.type == SDL_QUIT) running = 0;
            else if (e.type == SDL_KEYDOWN && !e.key.repeat) {
                if (e.key.keysym.sym == SDLK_q && (e.key.keysym.mod & (KMOD_GUI | KMOD_CTRL))) running = 0;
                else if (e.key.keysym.sym == SDLK_F12) { char path[PATH_MAX + 64]; snprintf(path, sizeof path, "%s/emu/shots/window-%ld.png", root, (long)time(NULL)); screenshot(path); }
                else { int k = sdl_key(e.key.keysym.sym);
                    if (k >= 0) { for (int i = 0; i < held_n; ++i) if (held[i] == k) { memmove(held + i, held + i + 1, sizeof held[0] * (size_t)(held_n - i - 1)); --held_n; break; }
                        if (held_n < NKEYS) held[held_n++] = k; } }
            } else if (e.type == SDL_KEYUP) { int k = sdl_key(e.key.keysym.sym);
                for (int i = 0; i < held_n; ++i) if (held[i] == k) { memmove(held + i, held + i + 1, sizeof held[0] * (size_t)(held_n - i - 1)); --held_n; break; } }
        }
        /* Follow the host clock; if the host cannot keep up, lose time instead of spiralling. */
        double host = (double)(SDL_GetPerformanceCounter() - t0) / (double)frequency, emu = (double)now_ps() / 1e12 - emu0 + lag, behind = host - emu;
        if (behind > 0.1) { lag += behind - 0.1; behind = 0.1; }
        if (behind > 0 && !stop_reason) advance(behind);
        if (stop_reason && !reported) { reported = 1; fprintf(stderr, "vpcemu: stopped: %s. The window stays; close it to quit.\n", stop_names[stop_reason]); }
        panel_render(image, soc_backlight());
        SDL_UpdateTexture(t, NULL, image, VIEW_W * 4); SDL_RenderClear(r); SDL_RenderCopy(r, t, NULL, NULL); SDL_RenderPresent(r);
        uint64_t now = SDL_GetPerformanceCounter();
        if (now - last_title > frequency) {
            double emu_now = (double)now_ps() / 1e12; char title[160];
            snprintf(title, sizeof title, "vpcemu - %s%.1f frames/s, %.0f%% speed, %u MHz", stop_reason ? "STOPPED - " : "", (double)(frames_dma - last_frames) / (emu_now - title_emu + 1e-9),
                     100.0 * (emu_now - title_emu) / ((double)(now - last_title) / (double)frequency), cpu_hz / 1000000);
            SDL_SetWindowTitle(w, title); last_title = now; last_frames = frames_dma; title_emu = emu_now;
        }
        if (limit > 0 && host >= limit) running = 0;
        if (stop_reason) SDL_Delay(30);
    }
    if (audio_device) SDL_CloseAudioDevice(audio_device);
    SDL_DestroyTexture(t); SDL_DestroyRenderer(r); SDL_DestroyWindow(w); SDL_Quit();
}
#endif

static void usage(void) {
    fprintf(stderr,
        "usage: vpcemu doom   [options]   launch the DOOM build as tools/doomlaunch.py does, in a window\n"
        "       vpcemu loader [options]   BootROM-loader session driven over stdin (see tools/run_lcdprobe.py)\n"
        "  --headless            no window; run --seconds of emulated time as fast as possible\n"
        "  --seconds N           emulated seconds (headless, default 10) or host seconds before the window closes\n"
        "  --shot T:FILE.png     screenshot at emulated time T (repeatable)\n"
        "  --shot-every S:PREFIX a screenshot every S emulated seconds, PREFIX0000.png ...\n"
        "  --key T:NAME:D        press POWER/UP/SHUTTER/BACK/M/PRINT/DOWN at T for D seconds (repeatable)\n"
        "  --wav FILE            write the DAC's samples\n"
        "  --scale N             enlarge screenshots (and the window) N times\n"
        "  --manifest FILE, --wad FILE, --no-wad, --flash FILE, --no-flash, --ram-zero, --mute, -v, -vv\n");
    exit(2);
}
int main(int argc, char **argv) {
    char self[PATH_MAX]; if (!realpath(argv[0], self)) snprintf(self, sizeof self, "%s", argv[0]);
    snprintf(root, sizeof root, "%s/../..", dirname(self)); /* sensorid copy: two levels up */ { char full[PATH_MAX]; if (realpath(root, full)) snprintf(root, sizeof root, "%s", full); }
    if (argc < 2) usage();
    const char *mode = argv[1]; int headless = 0, ram_zero = 0, no_wad = 0, no_flash = 0, mute = 0; double seconds = 0;
    char manifest[PATH_MAX], wad[PATH_MAX], flash[PATH_MAX], bootrom[PATH_MAX]; const char *wav = NULL;
    snprintf(manifest, sizeof manifest, "%s/Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646/doom.manifest.json", root);
    snprintf(wad, sizeof wad, "%s/Action_Digital_Kids_Camera_DOOM/wad/doom1_e1m1.wad", root);
    snprintf(flash, sizeof flash, "%s/dumps/stock-flash.bin", root);
    snprintf(bootrom, sizeof bootrom, "%s/dumps/bootrom.bin", root);
    for (int i = 2; i < argc; ++i) {
        const char *a = argv[i], *v = i + 1 < argc ? argv[i + 1] : NULL;
#define NEED() do { if (!v) usage(); ++i; } while (0)
        if (!strcmp(a, "--headless")) headless = 1;
        else if (!strcmp(a, "--seconds")) { NEED(); seconds = atof(v); }
        else if (!strcmp(a, "--shot")) { NEED(); if (shots_n < 256 && sscanf(v, "%lf:%1023s", &shots[shots_n].at, shots[shots_n].path) == 2) ++shots_n; else usage(); }
        else if (!strcmp(a, "--shot-every")) { NEED(); if (sscanf(v, "%lf:%1023s", &shot_every, shot_prefix) != 2) usage(); shot_next = shot_every; }
        else if (!strcmp(a, "--key")) { NEED(); char name[32]; double at, d; if (script_n < 256 && sscanf(v, "%lf:%31[^:]:%lf", &at, name, &d) == 3 && key_index(name) >= 0) { script[script_n].at = at; script[script_n].until = at + d; script[script_n].key = key_index(name); ++script_n; } else usage(); }
        else if (!strcmp(a, "--wav")) { NEED(); wav = v; }
        else if (!strcmp(a, "--scale")) { NEED(); scale = (unsigned)atoi(v); if (scale < 1 || scale > 8) usage(); }
        else if (!strcmp(a, "--manifest")) { NEED(); snprintf(manifest, sizeof manifest, "%s", v); }
        else if (!strcmp(a, "--wad")) { NEED(); snprintf(wad, sizeof wad, "%s", v); }
        else if (!strcmp(a, "--flash")) { NEED(); snprintf(flash, sizeof flash, "%s", v); }
        else if (!strcmp(a, "--no-wad")) no_wad = 1;
        else if (!strcmp(a, "--no-flash")) no_flash = 1;
        else if (!strcmp(a, "--ram-zero")) ram_zero = 1;
        else if (!strcmp(a, "--mute")) mute = 1;
        else if (!strcmp(a, "-v")) verbose = 1;
        else if (!strcmp(a, "-vv")) verbose = 2;
        else usage();
    }
    cpu_init(); soc_init();
    { FILE *f = fopen(bootrom, "rb"); if (f) { if (fread(rom, 1, ROM_SIZE, f) != ROM_SIZE) fprintf(stderr, "vpcemu: short BootROM file\n"); fclose(f); } else fprintf(stderr, "vpcemu: no %s: the BootROM area reads zero\n", bootrom); }
    if (!no_flash && soc_flash_load(flash)) fprintf(stderr, "vpcemu: no flash image at %s: the SPI flash reads ff\n", flash);
    if (wav && soc_wav_open(wav)) die("cannot write %s", wav);
    if (!strcmp(mode, "loader")) {
        loader_pipe();
#ifdef HAVE_SDL
        if (!headless) window(seconds, 1);
#endif
    } else if (!strcmp(mode, "doom")) {
        fprintf(stderr, "launching %s\n", manifest);
        uint32_t entry = load_doom(manifest, no_wad ? NULL : wad, ram_zero);
        enter(entry, DDR_BASE);
        fprintf(stderr, "  entry 0x%08x\n", entry);
#ifndef HAVE_SDL
        headless = 1;
#endif
        if (headless) {
            struct timespec t0, t1; clock_gettime(CLOCK_MONOTONIC, &t0);
            advance(seconds > 0 ? seconds : 10.0);
            schedule((double)now_ps() / 1e12);
            clock_gettime(CLOCK_MONOTONIC, &t1);
            double host = (double)(t1.tv_sec - t0.tv_sec) + (double)(t1.tv_nsec - t0.tv_nsec) / 1e9, emu = (double)now_ps() / 1e12;
            fprintf(stderr, "vpcemu: %.3f emulated seconds in %.3f s (%.1fx), %s; %llu DMA frames (%.1f per emulated second), %llu PIO bytes, %llu panel pixels, pc=%08x\n",
                    emu, host, emu / host, stop_reason ? stop_names[stop_reason] : "still running", (unsigned long long)frames_dma, (double)frames_dma / emu,
                    (unsigned long long)bytes_pio, (unsigned long long)panel_pixels, PC);
            soc_head_finish();                                   /* printer4 copy */
        }
#ifdef HAVE_SDL
        else window(seconds, mute);
#endif
    } else usage();
    soc_wav_close();
    return 0;
}
