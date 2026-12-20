/* Hands-free microphone for a voice call.

   The microphone stays open for the whole call. Speech is found by its
   loudness, and a pause after speech ends the turn, so the person talks
   the way they would on a phone call without pressing a button for each
   sentence. The samples stay in memory until the turn is transcribed. */

let session = null;

function rms(samples) {
  let sum = 0;
  for (let index = 0; index < samples.length; index += 1) sum += samples[index] * samples[index];
  return Math.sqrt(sum / Math.max(1, samples.length));
}

function concat(chunks) {
  let length = 0;
  for (const chunk of chunks) length += chunk.length;
  const out = new Float32Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.length;
  }
  return out;
}

/* Mono float samples to signed 16 bit samples at 16 kHz. */
export function toPcm16(samples, rate) {
  const target = 16000;
  const sourceRate = rate || target;
  const outLength = Math.max(1, Math.round((samples.length * target) / sourceRate));
  const out = new Int16Array(outLength);
  for (let index = 0; index < outLength; index += 1) {
    const position = (index * sourceRate) / target;
    const base = Math.floor(position);
    const fraction = position - base;
    const low = samples[Math.min(base, samples.length - 1)] || 0;
    const high = samples[Math.min(base + 1, samples.length - 1)] || 0;
    const sample = low + (high - low) * fraction;
    out[index] = Math.max(-32768, Math.min(32767, Math.round(sample * 32767)));
  }
  return out;
}

export function callAudioOpen() {
  return !!session;
}

export async function openCallAudio({ onUtterance, canListen }) {
  closeCallAudio();
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new Error("This build cannot open the microphone.");
  }
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  const Class = window.AudioContext || window.webkitAudioContext;
  if (!Class) {
    for (const track of stream.getTracks()) track.stop();
    throw new Error("This build cannot read the microphone.");
  }
  const context = new Class();
  if (context.state === "suspended") await context.resume().catch(() => {});
  const source = context.createMediaStreamSource(stream);
  const processor = context.createScriptProcessor(4096, 1, 1);
  const silent = context.createGain();
  silent.gain.value = 0;

  const current = {
    stream,
    context,
    source,
    processor,
    silent,
    preroll: [],
    speech: [],
    speaking: false,
    silenceMs: 0,
    speechMs: 0,
    noise: 0.006,
    closed: false,
  };
  session = current;

  const finish = () => {
    const chunks = current.speech;
    const speechMs = current.speechMs;
    current.speech = [];
    current.speaking = false;
    current.silenceMs = 0;
    current.speechMs = 0;
    if (speechMs < 350 || !chunks.length || current.closed) return;
    const samples = concat(chunks);
    onUtterance(toPcm16(samples, context.sampleRate));
  };

  processor.onaudioprocess = (event) => {
    if (current.closed || session !== current) return;
    const input = event.inputBuffer.getChannelData(0);
    const copy = new Float32Array(input);
    const frameMs = (copy.length / context.sampleRate) * 1000;
    const level = rms(copy);
    const listening = !canListen || canListen();

    if (!listening) {
      current.preroll = [];
      current.speech = [];
      current.speaking = false;
      current.silenceMs = 0;
      current.speechMs = 0;
      return;
    }

    if (!current.speaking && level < current.noise * 1.5) {
      current.noise = current.noise * 0.95 + level * 0.05;
    }
    const threshold = Math.max(0.015, current.noise * 3);
    const voiced = level > threshold;

    if (!current.speaking) {
      current.preroll.push(copy);
      const prerollLimit = Math.ceil((context.sampleRate * 0.3) / copy.length);
      while (current.preroll.length > prerollLimit) current.preroll.shift();
      if (voiced) {
        current.speaking = true;
        current.speech = current.preroll.slice();
        current.preroll = [];
        current.speechMs = frameMs;
        current.silenceMs = 0;
      }
      return;
    }

    current.speech.push(copy);
    if (voiced) {
      current.speechMs += frameMs;
      current.silenceMs = 0;
    } else {
      current.silenceMs += frameMs;
    }
    const durationMs = current.speech.reduce((total, chunk) => total + (chunk.length / context.sampleRate) * 1000, 0);
    if (current.silenceMs >= 1100 || durationMs >= 30000) finish();
  };

  source.connect(processor);
  processor.connect(silent);
  silent.connect(context.destination);
  return current;
}

export function setCallAudioMuted(muted) {
  if (!session) return;
  for (const track of session.stream.getAudioTracks()) track.enabled = !muted;
}

export function closeCallAudio() {
  const current = session;
  session = null;
  if (!current) return;
  current.closed = true;
  current.processor.onaudioprocess = null;
  try {
    current.processor.disconnect();
    current.source.disconnect();
    current.silent.disconnect();
  } catch {
    /* The audio graph may already be disconnected. */
  }
  for (const track of current.stream.getTracks()) track.stop();
  current.context.close().catch(() => {});
}
