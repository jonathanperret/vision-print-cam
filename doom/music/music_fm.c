/*
 * music_fm.c - DOOM music (MUS scores) on a small two-operator FM synthesizer.
 *
 * DOOM's music was written for the OPL2 chip, and the IWAD carries the instrument settings for it (GENMIDI). This plays the score
 * with those settings on a much simplified model of that chip: per voice a modulator and a carrier, each a phase accumulator, one of
 * four sine-derived waveforms and an attack/decay/sustain/release envelope; modulator feedback; frequency or additive connection.
 * Left out: tremolo, vibrato, key scaling of level and rate, the second voice of two-voice instruments, stereo. It is meant to be
 * recognisable and cheap (about 60 integer operations per voice and sample), not exact.
 *
 * MUS: 140 ticks per second; events are note off, note on, pitch wheel, system, controller, end. Channel 15 is percussion.
 */
#include "music_fm.h"
#include "music_tables.inc"

#define VOICES      12
#define CHANNELS    16
#define PERCUSSION  15
#define MUS_TICKS   140u

enum { ENV_OFF, ENV_ATTACK, ENV_DECAY, ENV_SUSTAIN, ENV_RELEASE };

struct op {
    uint32_t phase, step;
    uint32_t att;                /* envelope attenuation, 16.16 steps of 0.1875 dB */
    uint16_t level;              /* fixed attenuation: total level plus, for an audible operator, the volume */
    uint16_t sustain_att;
    uint8_t attack, decay, release, sustained, wave, state;
};
struct voice {
    struct op mod, car;
    int16_t fb1, fb2;
    uint8_t feedback, additive;
    uint8_t active, channel, note, key;
    uint32_t age;
    const uint8_t *instrument;
};
struct channel { uint8_t instrument, volume, bend; };

static const uint8_t multiple2[16] = {1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 20, 24, 24, 30, 30};   /* twice the OPL multiplier */

static const uint8_t *instruments;
static struct voice voices[VOICES];
static struct channel channels[CHANNELS];
static const uint8_t *score, *score_end, *cursor;
static uint32_t wait_fraction;   /* time to the next event, in 1/(140*FM_RATE) s ... see advance() */
static uint32_t wait_samples, age_counter, env_phase;
static int playing, paused, looping_now, master = 8;

static uint32_t note_step(int note, int bend, unsigned multiple_x2)
{
    int index = note * 32 + (bend - 128) / 2;                 /* MUS wheel: 64 units per semitone */
    if (index < 0) index = 0;
    if (index > 127 * 32) index = 127 * 32;
    const unsigned octave = (unsigned)index / 384u;
    uint32_t step = fm_pitch[(unsigned)index % 384u];
    step = octave >= 6 ? step << (octave - 6) : step >> (6 - octave);     /* table is note 120 (octave 10), stored >> 4 */
    if (step > 0x38000000u / multiple_x2) return 0;            /* would pass 7 kHz at 16 kHz output: mute instead of aliasing */
    return step * multiple_x2 >> 1;
}

static void op_setup(struct op *o, const uint8_t *r, unsigned extra_level)
{
    /* r: 0 tremolo/vibrato/sustain/KSR/multiple, 1 attack/decay, 2 sustain/release, 3 waveform, 4 key scale, 5 output level */
    o->sustained = (r[0] >> 5) & 1;
    o->attack = r[1] >> 4;
    o->decay = r[1] & 15;
    const unsigned sustain = r[2] >> 4;
    o->sustain_att = sustain == 15 ? 511 : sustain * 16;       /* 3 dB per step */
    o->release = r[2] & 15;
    o->wave = r[3] & 3;
    unsigned level = (r[5] & 63u) * 4u + extra_level;           /* 0.75 dB per step */
    o->level = level > 511 ? 511 : (uint16_t)level;
    o->phase = 0;
    o->att = 511u << 16;
    o->state = ENV_ATTACK;
}

static void voice_pitch(struct voice *v)
{
    const uint8_t *ins = v->instrument;
    const struct channel *c = &channels[v->channel];
    int note = v->note;
    if (ins[0] & 1) note = ins[3];                              /* fixed pitch (percussion) */
    else note += (int16_t)(ins[4 + 14] | ins[4 + 15] << 8);     /* base note offset of the first voice */
    while (note < 0) note += 12;
    while (note > 127) note -= 12;
    v->mod.step = note_step(note, c->bend, multiple2[ins[4 + 0] & 15]);
    v->car.step = note_step(note, c->bend, multiple2[ins[4 + 7] & 15]);
}

static void note_on(unsigned ch, unsigned note, unsigned velocity)
{
    const uint8_t *ins;
    if (ch == PERCUSSION) {
        if (note < 35 || note > 81) return;
        ins = instruments + (128u + note - 35u) * 36u;
    } else {
        ins = instruments + channels[ch].instrument * 36u;
    }
    struct voice *v = 0;
    for (unsigned i = 0; i < VOICES; i++) {                     /* a free voice, else the oldest released one, else the oldest */
        struct voice *c = &voices[i];
        if (!c->active) { v = c; break; }
        if (!v || (!c->key && v->key) || (c->key == v->key && (int32_t)(c->age - v->age) < 0)) v = c;
    }
    const unsigned volume = fm_volume[velocity & 127u] + fm_volume[channels[ch].volume];
    v->instrument = ins;
    v->channel = (uint8_t)ch;
    v->note = (uint8_t)note;
    v->feedback = (ins[4 + 6] >> 1) & 7;
    v->additive = ins[4 + 6] & 1;
    op_setup(&v->mod, ins + 4, v->additive ? volume : 0);
    op_setup(&v->car, ins + 4 + 7, volume);
    v->fb1 = v->fb2 = 0;
    voice_pitch(v);
    v->key = 1;
    v->age = ++age_counter;
    v->active = 1;
}

static void note_off(unsigned ch, unsigned note)
{
    for (unsigned i = 0; i < VOICES; i++) {
        struct voice *v = &voices[i];
        if (v->active && v->key && v->channel == ch && v->note == note) {
            v->key = 0;
            v->mod.state = v->car.state = ENV_RELEASE;
        }
    }
}

static void all_off(int channel, int silence)
{
    for (unsigned i = 0; i < VOICES; i++) {
        struct voice *v = &voices[i];
        if (!v->active || (channel >= 0 && v->channel != channel)) continue;
        if (silence) v->active = 0;
        else { v->key = 0; v->mod.state = v->car.state = ENV_RELEASE; }
    }
}

static void reset_channels(void)
{
    for (unsigned i = 0; i < CHANNELS; i++) {
        channels[i].instrument = 0;
        channels[i].volume = 100;
        channels[i].bend = 128;
    }
}

/* Run the score until its next delay. Returns 0 when the music has ended. */
static int advance(void)
{
    for (;;) {
        if (cursor >= score_end) return 0;
        const unsigned event = *cursor++;
        const unsigned ch = event & 15u;
        switch ((event >> 4) & 7u) {
        case 0:                                                 /* release note */
            if (cursor >= score_end) return 0;
            note_off(ch, *cursor++ & 127u);
            break;
        case 1: {                                               /* play note */
            if (cursor >= score_end) return 0;
            const unsigned note = *cursor++;
            unsigned velocity = 0xffu;
            if (note & 0x80u) {
                if (cursor >= score_end) return 0;
                velocity = *cursor++ & 127u;
            }
            static uint8_t last_velocity[CHANNELS];
            if (velocity == 0xffu) velocity = last_velocity[ch] ? last_velocity[ch] : 100u;
            last_velocity[ch] = (uint8_t)velocity;
            note_on(ch, note & 127u, velocity);
            break;
        }
        case 2:                                                 /* pitch wheel */
            if (cursor >= score_end) return 0;
            channels[ch].bend = *cursor++;
            for (unsigned i = 0; i < VOICES; i++)
                if (voices[i].active && voices[i].channel == ch) voice_pitch(&voices[i]);
            break;
        case 3: {                                               /* system event */
            if (cursor >= score_end) return 0;
            const unsigned what = *cursor++ & 127u;
            if (what == 10) all_off((int)ch, 1);
            else if (what == 11) all_off((int)ch, 0);
            else if (what == 14) { channels[ch].volume = 100; channels[ch].bend = 128; }
            break;
        }
        case 4: {                                               /* controller */
            if (cursor + 1 >= score_end) return 0;
            const unsigned control = *cursor++ & 127u, value = *cursor++ & 127u;
            if (control == 0) channels[ch].instrument = (uint8_t)value;
            else if (control == 3) channels[ch].volume = (uint8_t)value;
            break;
        }
        case 6:                                                 /* end of score */
            if (!looping_now) return 0;
            cursor = score + (score[6] | score[7] << 8);
            wait_samples = 1;                                   /* never loop without letting time pass */
            return 1;
        default:                                                /* 5 and 7 carry one byte in the format, unused by DOOM */
            if (cursor >= score_end) return 0;
            cursor++;
            break;
        }
        if (event & 0x80u) {                                    /* a delay follows: ticks of 1/140 s, 7 bits per byte */
            uint32_t ticks = 0;
            for (;;) {
                if (cursor >= score_end) return 0;
                const unsigned b = *cursor++;
                ticks = ticks * 128u + (b & 127u);
                if (!(b & 0x80u)) break;
            }
            const uint32_t total = ticks * FM_RATE + wait_fraction;
            wait_samples = total / MUS_TICKS;
            wait_fraction = total % MUS_TICKS;
            if (wait_samples) return 1;
        }
    }
}

static void envelope(struct op *o, int key)
{
    switch (o->state) {
    case ENV_ATTACK:
        if (o->attack == 0) break;
        o->att -= ((o->att >> 9) * (fm_attack[o->attack] >> 4)) >> 3;      /* att * rate / 65536 without a 64-bit product */
        if (o->att < (2u << 16)) { o->att = 0; o->state = ENV_DECAY; }
        break;
    case ENV_DECAY:
        o->att += fm_decay[o->decay];
        if ((o->att >> 16) >= o->sustain_att) {
            o->att = (uint32_t)o->sustain_att << 16;
            o->state = (o->sustained && key) ? ENV_SUSTAIN : ENV_RELEASE;
        }
        break;
    case ENV_SUSTAIN:
        break;
    case ENV_RELEASE:
        o->att += fm_decay[o->release];
        if ((o->att >> 16) >= 511u) { o->att = 511u << 16; o->state = ENV_OFF; }
        break;
    default:
        break;
    }
}

static inline int wave(unsigned shape, unsigned index)
{
    index &= 1023u;
    switch (shape) {
    case 0:  return fm_sine[index];
    case 1:  return index < 512u ? fm_sine[index] : 0;
    case 2:  return fm_sine[index & 511u];
    default: return (index & 256u) ? 0 : fm_sine[index & 255u];
    }
}

static void render_voice(struct voice *v, int32_t *sum, unsigned samples)
{
    unsigned mod_total = (v->mod.att >> 16) + v->mod.level, car_total = (v->car.att >> 16) + v->car.level;
    const int mod_gain = fm_gain[mod_total > 511 ? 511 : mod_total], car_gain = fm_gain[car_total > 511 ? 511 : car_total];
    if (!car_gain && (!v->additive || !mod_gain)) {              /* inaudible: keep the phases moving, skip the arithmetic */
        v->mod.phase += v->mod.step * samples;
        v->car.phase += v->car.step * samples;
        return;
    }
    const unsigned mod_wave = v->mod.wave, car_wave = v->car.wave, feedback = v->feedback;
    uint32_t mod_phase = v->mod.phase, car_phase = v->car.phase;
    const uint32_t mod_step = v->mod.step, car_step = v->car.step;
    int fb1 = v->fb1, fb2 = v->fb2;
    for (unsigned i = 0; i < samples; i++) {
        const int self = feedback ? (fb1 + fb2) >> (9 - feedback) : 0;
        const int m = (wave(mod_wave, (mod_phase >> 22) + (unsigned)self) * mod_gain) >> 12;
        fb2 = fb1; fb1 = m;
        int out;
        if (v->additive) out = m + ((wave(car_wave, car_phase >> 22) * car_gain) >> 12);
        else             out = (wave(car_wave, (car_phase >> 22) + (unsigned)m) * car_gain) >> 12;
        sum[i] += (out * master) >> 3;
        mod_phase += mod_step;
        car_phase += car_step;
    }
    v->mod.phase = mod_phase; v->car.phase = car_phase;
    v->fb1 = (int16_t)fb1; v->fb2 = (int16_t)fb2;
}

void mus_render(int32_t *sum, unsigned samples)
{
    if (!playing || paused) return;
    while (samples) {
        if (!wait_samples && !advance()) { mus_stop(); return; }
        unsigned chunk = FM_ENV_STEP - env_phase;                /* up to the next envelope update or event */
        if (chunk > samples) chunk = samples;
        if (chunk > wait_samples) chunk = wait_samples;
        for (unsigned i = 0; i < VOICES; i++)
            if (voices[i].active) render_voice(&voices[i], sum, chunk);
        sum += chunk; samples -= chunk; wait_samples -= chunk;
        env_phase += chunk;
        if (env_phase == FM_ENV_STEP) {
            env_phase = 0;
            for (unsigned i = 0; i < VOICES; i++) {
                struct voice *v = &voices[i];
                if (!v->active) continue;
                envelope(&v->mod, v->key);
                envelope(&v->car, v->key);
                if (v->car.state == ENV_OFF) v->active = 0;
            }
        }
    }
}

void mus_init(const uint8_t *genmidi_instruments) { instruments = genmidi_instruments; mus_stop(); }

void mus_stop(void)
{
    playing = 0;
    all_off(-1, 1);
}

void mus_play(const uint8_t *data, unsigned length, int looping)
{
    mus_stop();
    if (!instruments || length < 16 || data[0] != 'M' || data[1] != 'U' || data[2] != 'S' || data[3] != 0x1a) return;
    const unsigned start = data[6] | data[7] << 8, size = data[4] | data[5] << 8;
    if (start >= length) return;
    score = data;
    score_end = data + (start + size <= length ? start + size : length);
    cursor = data + start;
    looping_now = looping;
    reset_channels();
    wait_samples = wait_fraction = env_phase = 0;
    paused = 0;
    playing = 1;
}

void mus_pause(int pause) { paused = pause != 0; }
void mus_volume(int volume) { master = volume < 0 ? 0 : volume > 15 ? 15 : volume; }
int mus_playing(void) { return playing && !paused; }
