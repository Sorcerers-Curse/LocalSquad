// Fixed 20 ms frames, mono at 48 kHz. Keep at most 200 ms of audio in
// memory and start playout after three frames to absorb short LAN jitter.
class PcmBridge extends AudioWorkletProcessor {
  constructor() {
    super();
    this.inputFrame = new Int16Array(960);
    this.pos = 0;
    this.frames = [];
    this.offset = 0;
    this.playing = false;
    this.port.onmessage = (e) => {
      if (!(e.data instanceof Int16Array) || e.data.length !== 960) return;
      if (this.frames.length >= 10) {
        this.frames.splice(0, 7);
        this.offset = 0;
      }
      this.frames.push(e.data);
      if (this.frames.length >= 3) this.playing = true;
    };
  }
  process(inputs, outputs) {
    const src = inputs[0]?.[0],
      dst = outputs[0]?.[0];
    if (!dst) return true;
    for (let i = 0; i < dst.length; i++) {
      this.inputFrame[this.pos++] = Math.round(
        32767 * Math.min(1, Math.max(-1, src?.[i] || 0)),
      );
      if (this.pos === 960) {
        this.port.postMessage(this.inputFrame);
        this.pos = 0;
      }
      if (this.playing) {
        dst[i] = this.frames[0][this.offset++] / 32768;
        if (this.offset === 960) {
          this.frames.shift();
          this.offset = 0;
          if (!this.frames.length) this.playing = false;
        }
      } else dst[i] = 0;
    }
    return true;
  }
}
registerProcessor("pcm-bridge", PcmBridge);
