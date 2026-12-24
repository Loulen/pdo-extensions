import { describe, expect, it } from "vitest";
import code from "./worklet.js?raw";

interface Processor {
  port: { posted: ArrayBuffer[]; onmessage: (event: { data: ArrayBuffer }) => void };
  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean;
}

/** The two processors, on an audio thread that runs at `sampleRate`. */
function audioThread(sampleRate: number) {
  const processors = new Map<string, new () => Processor>();
  class AudioWorkletProcessor {
    port = {
      posted: [] as ArrayBuffer[],
      postMessage(data: ArrayBuffer) {
        this.posted.push(data);
      },
    };
  }
  new Function("AudioWorkletProcessor", "registerProcessor", "sampleRate", code)(
    AudioWorkletProcessor,
    (name: string, processor: new () => Processor) => processors.set(name, processor),
    sampleRate,
  );
  return (name: string) => new (processors.get(name)!)();
}

const BLOCK = 128;
const flat = (value: number) => new Float32Array(BLOCK).fill(value);

describe("the audio thread", () => {
  it.each([48000, 44100, 16000])("cuts a microphone at %i Hz in frames of 20 ms", (rate) => {
    const microphone = audioThread(rate)("room-microphone");
    for (let i = 0; i < rate / BLOCK; i++) microphone.process([[flat(0.5)]], []);
    const { posted } = microphone.port;
    expect(posted.length).toBeGreaterThanOrEqual(48);
    expect(posted.length).toBeLessThanOrEqual(50);
    for (const frame of posted) expect(frame.byteLength).toBe(1920);
    expect(new Int16Array(posted[1])[100]).toBeCloseTo(16383, -1);
  });

  it("plays once a reserve is there, on each channel, then falls silent", () => {
    const speaker = audioThread(48000)("room-speaker");
    const hear = () => {
      const output = [flat(0), flat(0)];
      speaker.process([], [output]);
      return output.map((channel) => channel[BLOCK - 1]);
    };
    const receive = () => speaker.port.onmessage({ data: new Int16Array(960).fill(16384).buffer });
    receive();
    expect(hear()).toEqual([0, 0]);
    receive();
    receive();
    expect(hear()).toEqual([0.5, 0.5]);
    for (let i = 0; i < 30; i++) hear();
    expect(hear()).toEqual([0, 0]);
  });

  it("catches up when the sound is late", () => {
    const speaker = audioThread(48000)("room-speaker");
    for (let i = 0; i < 100; i++) speaker.port.onmessage({ data: new Int16Array(960).fill(16384).buffer });
    let blocks = 0;
    for (; ; blocks++) {
      const output = [flat(0)];
      speaker.process([], [output]);
      if (output[0][0] === 0 && blocks > 0) break;
    }
    // 100 frames came: 300 ms at most are played.
    expect(blocks * BLOCK).toBeLessThanOrEqual(960 * 15);
  });

  it("loses a delay in the silences, never in a word", () => {
    const speaker = audioThread(48000)("room-speaker");
    const receive = (level: number) => speaker.port.onmessage({ data: new Int16Array(960).fill(level).buffer });
    for (let i = 0; i < 12; i++) receive(16384);
    for (let i = 0; i < 12; i++) receive(0);
    let voice = 0;
    let silence = 0;
    for (let i = 0; i < 200; i++) {
      const output = [flat(-1)];
      speaker.process([], [output]);
      if (output[0][0] === 0.5) voice += BLOCK;
      if (output[0][0] === 0) silence += BLOCK;
    }
    expect(voice).toBeGreaterThanOrEqual(960 * 12 - BLOCK);
    expect(silence).toBeLessThan(960);
  });
});
