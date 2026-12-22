// Plays the ring the game worker fills. Positions only ever grow and wrap at 32 bits,
// so their difference is the number of frames queued.
class RistarSound extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { control, audio, layout } = options.processorOptions;
    this.control = new Int32Array(control);
    this.audio = new Int16Array(audio);
    this.layout = layout;
    this.filling = true;
  }

  process(inputs, outputs) {
    const [left, right] = outputs[0];
    const { READ, WRITE, RING_FRAMES, TARGET_FRAMES } = this.layout;
    const read = Atomics.load(this.control, READ);
    const queued = (Atomics.load(this.control, WRITE) - read) | 0;
    // After running dry, wait for the cushion instead of crackling at every quantum.
    if (this.filling && queued < TARGET_FRAMES) return true;
    this.filling = queued < left.length;
    const frames = Math.min(queued, left.length);
    for (let i = 0; i < frames; i++) {
      const at = ((read + i) & (RING_FRAMES - 1)) * 2;
      left[i] = this.audio[at] / 32768;
      right[i] = this.audio[at + 1] / 32768;
    }
    Atomics.store(this.control, READ, (read + frames) | 0);
    return true;
  }
}

registerProcessor("ristar-sound", RistarSound);
