// The sound of a call, on the audio thread of the browser: the microphone, cut in
// frames, and what the call says, played. Raw sound, 16 bits, mono, 48 kHz, in
// frames of 960 samples (20 ms), whatever the rate of the browser.
//
// This file is read as text (media.ts): it imports nothing.
const RATE = 48000;
const FRAME = 960;
/** What waits before it is played, against the irregularities of the network, and
 *  what is too late: in samples. */
const RESERVE = FRAME * 3;
const LATE = FRAME * 15;
/** Over it, a silence is skipped: the delay a slow moment of the network left
 *  goes away. Under this level, of 32768, a sample is silent. */
const FULL = FRAME * 5;
const SILENT = 350;

/** Reads a signal at another rate, between its samples. */
class Resampler {
  constructor(from, to) {
    this.step = from / to;
    this.at = 0;
    this.last = 0;
  }
  /** Gives to `emit` each sample `input` completes. */
  push(input, emit) {
    for (const next of input) {
      for (; this.at < 1; this.at += this.step) emit(this.last + (next - this.last) * this.at);
      this.at -= 1;
      this.last = next;
    }
  }
}

class Microphone extends AudioWorkletProcessor {
  constructor() {
    super();
    this.resampler = new Resampler(sampleRate, RATE);
    this.frame = new Int16Array(FRAME);
    this.filled = 0;
  }
  process([input]) {
    // Without a source, nothing: the browser stopped the microphone.
    if (input[0]) this.resampler.push(input[0], (sample) => this.add(sample));
    return true;
  }
  add(sample) {
    this.frame[this.filled++] = Math.max(-1, Math.min(1, sample)) * 32767;
    if (this.filled < FRAME) return;
    this.port.postMessage(this.frame.buffer, [this.frame.buffer]);
    this.frame = new Int16Array(FRAME);
    this.filled = 0;
  }
}

class Speaker extends AudioWorkletProcessor {
  constructor() {
    super();
    this.resampler = new Resampler(RATE, sampleRate);
    this.queue = [];
    this.playing = false;
    this.port.onmessage = ({ data }) => {
      const frame = new Int16Array(data);
      if (this.queue.length > FULL && frame.every((sample) => Math.abs(sample) < SILENT)) return;
      this.resampler.push(frame, (sample) => this.queue.push(sample / 32768));
      if (this.queue.length > LATE) this.queue.splice(0, this.queue.length - RESERVE);
    };
  }
  process(_, [output]) {
    const [first, ...others] = output;
    this.playing = this.queue.length >= (this.playing ? first.length : RESERVE);
    // Silent as it is given.
    if (!this.playing) return true;
    first.set(this.queue.splice(0, first.length));
    for (const other of others) other.set(first);
    return true;
  }
}

registerProcessor("room-microphone", Microphone);
registerProcessor("room-speaker", Speaker);
