// The DAC's samples (16-bit mono, 16 kHz from the DOOM image) played through WebAudio. The page posts each
// frame's samples; this keeps a short queue and resamples to the output rate by linear interpolation.
// Like the C emulator's window: more than 250 ms queued means the emulator ran ahead, and the block is dropped.
class VpcDac extends AudioWorkletProcessor {
    constructor() {
        super();
        this.queue = new Float32Array(32768); this.mask = this.queue.length - 1;
        this.read = 0; this.count = 0; this.rate = 16000; this.phase = 0; this.playing = false; this.hold = 0;
        this.port.onmessage = event => {
            const { samples, rate } = event.data;
            if (rate !== this.rate) { this.rate = rate; this.count = 0; this.playing = false; }
            if (this.count + samples.length > this.rate / 4) return;
            let write = (this.read + this.count) & this.mask;
            for (let i = 0; i < samples.length; ++i) { this.queue[write] = samples[i] / 32768; write = (write + 1) & this.mask; }
            this.count += samples.length;
        };
    }
    process(inputs, outputs) {
        const out = outputs[0][0], step = this.rate / sampleRate;
        for (let i = 0; i < out.length; ++i) {
            if (!this.playing && this.count >= this.rate * 0.06) this.playing = true;   // 60 ms in hand before (re)starting
            if (this.playing && this.count < 2) this.playing = false;                    // ran dry: hold the last value
            if (!this.playing) { out[i] = this.hold; continue; }
            const a = this.queue[this.read], b = this.queue[(this.read + 1) & this.mask];
            out[i] = this.hold = a + (b - a) * this.phase;
            this.phase += step;
            while (this.phase >= 1 && this.count > 1) { this.phase -= 1; this.read = (this.read + 1) & this.mask; --this.count; }
            if (this.phase >= 1) this.phase = 0;
        }
        return true;
    }
}
registerProcessor("vpc-dac", VpcDac);
