/* Speak a piece of text and move the mouth on the audio clock. The voice
   engine answers with the audio and the viseme frames that go with it. */
/* Words that are meant to be heard, without the marks that only matter on
   the page. */
function speechText(text) {
  return String(text || "")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/[*_#>~]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/* The language of a reply written in a script other than Latin, so the
   system voice can read it in that language when one is installed. */
function scriptLanguage(text) {
  const scripts = [
    [/[\u0980-\u09FF]/, "bn"],
    [/[\u0900-\u097F]/, "hi"],
    [/[\u0600-\u06FF]/, "ar"],
    [/[\u0400-\u04FF]/, "ru"],
    [/[\u3040-\u30FF]/, "ja"],
    [/[\uAC00-\uD7AF]/, "ko"],
    [/[\u4E00-\u9FFF]/, "zh"],
    [/[\u0B80-\u0BFF]/, "ta"],
    [/[\u0C00-\u0C7F]/, "te"],
    [/[\u0E00-\u0E7F]/, "th"],
  ];
  for (const [pattern, language] of scripts) {
    if (pattern.test(text)) return language;
  }
  return "";
}

let speechPlayback = null;
let speechUtterance = null;

function stopSpeechPlayback() {
  if (speechPlayback) {
    try {
      speechPlayback.source.stop();
    } catch {
      /* The sound has already ended. */
    }
    speechPlayback = null;
  }
  if (speechUtterance && window.speechSynthesis) {
    window.speechSynthesis.cancel();
    speechUtterance = null;
  }
  if (state.speaking) {
    state.speaking = 0;
    setAvatarMouth(0, "rest");
    setAvatarState("idle");
  }
}

/* Speak with a voice installed on this computer. Used for a reply in a
   language the configured voice may not pronounce, and when that voice
   cannot produce audio. Resolves when the words have finished. */
function speakWithSystemVoice(text, language) {
  if (!window.speechSynthesis || typeof SpeechSynthesisUtterance !== "function") return Promise.resolve(false);
  const voices = window.speechSynthesis.getVoices() || [];
  const match = language
    ? voices.find((voice) => String(voice.lang || "").toLowerCase().startsWith(language))
    : null;
  if (language && !match) return Promise.resolve(false);
  return new Promise((resolve) => {
    const utterance = new SpeechSynthesisUtterance(text);
    if (match) {
      utterance.voice = match;
      utterance.lang = match.lang;
    } else if (language) {
      utterance.lang = language;
    }
    speechUtterance = utterance;
    state.speaking = 1;
    setAvatarState("speaking");
    render();
    const done = (spoken) => {
      if (speechUtterance === utterance) speechUtterance = null;
      state.speaking = 0;
      setAvatarMouth(0, "rest");
      setAvatarState("idle");
      render();
      resolve(spoken);
    };
    utterance.onend = () => done(true);
    utterance.onerror = () => done(false);
    window.speechSynthesis.cancel();
    window.speechSynthesis.speak(utterance);
  });
}

async function speakText(text) {
  const words = speechText(text);
  if (!words) return;
  if (state.callActive && state.callSpeakerMuted) return;
  const language = scriptLanguage(words);
  if (language && (await speakWithSystemVoice(words, language))) return;
  /* Surface the backend reason (for example a missing TTS voice) instead of
     a generic failure, so the person knows what to fix. */
  const { body: spoken } = await callWithReason(
    "/api/voice/speak",
    { method: "POST", body: { text: words } },
    "The voice could not speak.",
  );
  if (!spoken) {
    await speakWithSystemVoice(words, language);
    return;
  }
  if (state.callActive && state.callSpeakerMuted) return;
  state.speaking = 1;
  setAvatarState("speaking");
  render();

  const frames = spoken.frames || [];
  const audio = await playSpeech(spoken);
  /* The mouth follows the sound when there is sound, and the wall clock
     when the webview cannot play it. */
  const started = audio ? audio.started : performance.now() / 1000;
  const clock = () => (audio ? audio.context.currentTime : performance.now() / 1000) - started;

  let finished = false;
  const drive = () => {
    if (!state.speaking || finished) return;
    const elapsed = clock() * 1000;
    let frame = null;
    for (let index = frames.length - 1; index >= 0; index -= 1) {
      if (frames[index].time_ms <= elapsed) {
        frame = frames[index];
        break;
      }
    }
    if (frame) setAvatarMouth(frame.openness, frame.viseme);
    requestAnimationFrame(drive);
  };
  requestAnimationFrame(drive);

  if (audio) speechPlayback = audio;
  await new Promise((resolve) => {
    const stop = () => {
      if (finished) return;
      finished = true;
      state.speaking = 0;
      setAvatarMouth(0, "rest");
      setAvatarState("idle");
      if (audio) {
        try {
          audio.source.stop();
        } catch {
          /* The sound has already ended. */
        }
        audio.context.close().catch(() => {});
        if (speechPlayback === audio) speechPlayback = null;
      }
      render();
      resolve();
    };
    if (audio) audio.source.onended = stop;
    else setTimeout(stop, spoken.audio?.duration_ms || 2500);
  });
}

/* The actions.
   Every control in the interface maps to one entry here. The reference's
   action map is the starting point; the entries that have a backend behind
   them call it, and the entries that do not yet have one keep the reference's
   behaviour and say so in the interface. */

import { state, setState, currentEffort, currentWorkspace } from "./state.js";
import { api } from "./api.js";
import { $ } from "./dom.js";
import { setAvatarState, setAvatarMouth } from "./avatar.js";
import { narrowPanel } from "./components/avatar-panel.js";
import { closeCallAudio, openCallAudio, setCallAudioMuted } from "./call-audio.js";
import { render, toast } from "./render.js";
import { clearDraft, flushDraft, forgetDraft, hasDirtyDraft, rememberDraft, restoreDraft, restoreFailedDraft, scheduleDraftSave } from "./drafts.js";
import { classifyChatReply, followUpItemPath, isFollowUpDelivery, resolveDelivery } from "./followups.js";
import {
  disassemblerPage,
  disassemblerWorkspaceFolder,
  executeDisassembly,
} from "./disassembler.js";
import {
  COMPUTER_COMMANDS,
  desktopShellAvailable,
  invokeComputer,
  normalizeComputer,
} from "./computer.js";
import { ENGINE_NAMES, clearComputer, clearFollowUps, loadAll, refreshAutos, refreshBoard, refreshCache, refreshComputer, refreshFollowUps, refreshKiri, refreshLocalModels, refreshMcp, refreshProfiles, refreshSkills, refreshSubagents, stopWatchingLocalModels, watchLocalModels } from "./loader.js";
import { LABELS } from "./views/board.js";

/* Ask the backend for something, and report a failure honestly. */
async function call(path, options, failureMessage) {
  try {
    return await api(path, options);
  } catch (err) {
    toast(failureMessage || err.message || "That did not work.", true);
    return null;
  }
}

/* Ask the backend for something and keep the reason when it fails.
   A toast is gone by the time it is read, so a failure that belongs in the
   transcript needs the reason as well as the failure. */
async function callWithReason(path, options, failureMessage) {
  try {
    return { body: await api(path, options), reason: "" };
  } catch (err) {
    const reason = err?.message || failureMessage || "That did not work.";
    toast(reason, true);
    return { body: null, reason };
  }
}

/* Only the newest conversation open may replace the screen. */
let openingConversation = 0;

/* Pin a conversation in the durable store. The rail changes at once and
   rolls back if the backend refuses the write. */
async function persistPinned(conversationId, pinned) {
  if (!conversationId) return false;
  const before = state.pins;
  state.pins = pinned
    ? [...new Set([...state.pins, conversationId])]
    : state.pins.filter((item) => item !== conversationId);
  const saved = await call(
    `/api/sessions/${encodeURIComponent(conversationId)}`,
    { method: "PATCH", body: { pinned } },
    "The pin could not be saved.",
  );
  if (!saved) {
    state.pins = before;
    return false;
  }
  return true;
}

/* Post to the backend, and when it asks for a command confirmation, show the
   exact command it would run and post again once the person agrees.
   A local MCP server is a program on this computer, so it is never started
   without that agreement. */
async function postWithCommandConfirmation(path, body, failureMessage, question) {
  try {
    return await api(path, { method: "POST", body });
  } catch (err) {
    if (!err?.body?.needs_confirmation) {
      toast(err?.message || failureMessage, true);
      return null;
    }
    const command = [err.body.command, ...(err.body.args || [])].join(" ");
    const agreed = window.confirm(
      `This server runs a program on this computer:\n\n${command}\n\n${question}`,
    );
    if (!agreed) return null;
    try {
      return await api(path, {
        method: "POST",
        body: { ...body, confirm_command: true },
      });
    } catch (err2) {
      toast(err2?.message || failureMessage, true);
      return null;
    }
  }
}

/* The workspace a chat belongs to. */
function workspaceOf(chatId) {
  for (const workspace of state.ws) {
    for (const chat of workspace.chats || []) {
      if (chat.id === chatId) return workspace;
    }
  }
  return null;
}

/* Keep the tasks in the shape the backend keeps them in. */
function todoEntries() {
  return state.todos.map((task) => ({
    id: task.id,
    text: task.t || "",
    done: !!task.done,
    due: task.due || null,
    kind: task.type || "note",
    fired: !!task.fired,
    snoozed_until: task.snoozedUntil || null,
  }));
}

/* The time a reminder is due, read from the date field.
   The field gives a local time with no zone on it, so it is read as local
   time and turned into the milliseconds the backend keeps. An empty field
   means the task has no time and is only a task. */
function dueFromField(value) {
  if (!value) return 0;
  const when = new Date(value).getTime();
  return Number.isFinite(when) ? when : 0;
}

/* Keep the checklist in the shape the backend keeps it in. */
function checklistBody(card) {
  return card.ck.map((item) => ({ text: item.t || "", done: !!item.done }));
}

/* ---- audio ----
   The voice endpoints speak and listen in mono 16 bit little endian PCM.
   The webview records a compressed container and plays raw PCM, so the
   conversion happens here, in the page, and the bytes never leave the
   machine except through the backend. */

/* Base64 to signed 16 bit samples. */
function base64ToInt16(base64) {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  const view = new DataView(bytes.buffer);
  const samples = new Int16Array(Math.floor(bytes.length / 2));
  /* The view reads the bytes; the samples are what the audio buffer is
     filled from. Reading without writing leaves every sample at zero, and
     the voice is then silent. */
  for (let index = 0; index < samples.length; index += 1) samples[index] = view.getInt16(index * 2, true);
  return samples;
}

/* Signed 16 bit samples to base64. */
function int16ToBase64(samples) {
  const bytes = new Uint8Array(samples.length * 2);
  const view = new DataView(bytes.buffer);
  for (let index = 0; index < samples.length; index += 1) view.setInt16(index * 2, samples[index], true);
  let binary = "";
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(index, index + chunk));
  }
  return btoa(binary);
}

/* The audio context, if the webview has one. */
function audioContext() {
  const Class = window.AudioContext || window.webkitAudioContext;
  return Class ? new Class() : null;
}

/* The alarm sound.
   An alarm is three short tones, so it is heard over whatever else the
   machine is doing. A note has no sound: the notification is enough for a
   note, and a sound for every reminder would be noise. The context is kept
   between alarms, because a webview may only hold a few of them. */
let alarmContext = null;
export function playAlarm() {
  const Class = window.AudioContext || window.webkitAudioContext;
  if (!Class) return;
  if (!alarmContext) alarmContext = new Class();
  const context = alarmContext;
  if (context.state === "suspended") context.resume().catch(() => {});
  const start = context.currentTime + 0.05;
  for (let index = 0; index < 3; index += 1) {
    const at = start + index * 0.7;
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(880, at);
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(0.22, at + 0.03);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.45);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start(at);
    oscillator.stop(at + 0.5);
  }
}

/* Play the synthesised speech.
   The mouth is driven from the same clock, so the face and the sound stay
   in step. The clock is the audio context's, not the wall clock's. */
async function playSpeech(spoken) {
  const pcm = spoken.audio?.pcm_base64;
  const rate = spoken.audio?.sample_rate || 24000;
  const channels = spoken.audio?.channels || 1;
  if (!pcm || !rate) return null;
  const context = audioContext();
  if (!context) return null;
  if (context.state === "suspended") await context.resume().catch(() => {});
  const samples = base64ToInt16(pcm);
  const frames = Math.max(1, Math.floor(samples.length / channels));
  const buffer = context.createBuffer(channels, frames, rate);
  for (let channel = 0; channel < channels; channel += 1) {
    const data = buffer.getChannelData(channel);
    for (let index = 0; index < frames; index += 1) {
      data[index] = (samples[index * channels + channel] || 0) / 32768;
    }
  }
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.connect(context.destination);
  source.start();
  return { context, source, started: context.currentTime };
}

/* Decode what the microphone recorded into mono 16 bit PCM at 16 kHz,
   which is what the transcription endpoint takes. */
async function recordToPcm16(buffer) {
  const context = audioContext();
  if (!context) return null;
  try {
    const decoded = await context.decodeAudioData(buffer.slice(0));
    const rate = decoded.sampleRate;
    const frames = decoded.length;
    if (!frames || !rate) return null;
    /* The channels are mixed down to one. */
    const mono = new Float32Array(frames);
    const channels = decoded.numberOfChannels || 1;
    for (let channel = 0; channel < channels; channel += 1) {
      const data = decoded.getChannelData(channel);
      for (let index = 0; index < frames; index += 1) mono[index] += data[index] / channels;
    }
    /* And resampled to the rate every cloud engine expects. */
    const target = 16000;
    const outLength = Math.max(1, Math.round((frames * target) / rate));
    const out = new Int16Array(outLength);
    for (let index = 0; index < outLength; index += 1) {
      const position = (index * rate) / target;
      const base = Math.floor(position);
      const fraction = position - base;
      const low = mono[Math.min(base, frames - 1)] || 0;
      const high = mono[Math.min(base + 1, frames - 1)] || 0;
      const sample = low + (high - low) * fraction;
      out[index] = Math.max(-32768, Math.min(32767, Math.round(sample * 32767)));
    }
    return out;
  } catch {
    return null;
  } finally {
    await context.close().catch(() => {});
  }
}

/* Start recording. The gate is already open by the time this runs. */
async function startRecording() {
  if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
    toast("This build cannot open the microphone.", true);
    return;
  }
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: true });
  } catch {
    toast("The microphone is not available.", true);
    return;
  }
  const recorder = new MediaRecorder(stream);
  const chunks = [];
  recorder.ondataavailable = (event) => {
    if (event.data && event.data.size) chunks.push(event.data);
  };
  recorder.onstop = async () => {
    for (const track of stream.getTracks()) track.stop();
    await transcribe(chunks);
  };
  recorder.start();
  state.recorder = recorder;
  state.listening = 1;
  render();
}

/* Send what was recorded to the speech-to-text engine and put the
   transcript in the composer. */
async function transcribe(chunks) {
  if (!chunks.length) {
    toast("Nothing was recorded.", true);
    return;
  }
  const blob = new Blob(chunks, { type: chunks[0].type || "audio/webm" });
  const buffer = await blob.arrayBuffer();
  const pcm = await recordToPcm16(buffer);
  if (!pcm || !pcm.length) {
    toast("The recording could not be read.", true);
    return;
  }
  const result = await call(
    "/api/voice/transcribe",
    { method: "POST", body: { pcm_base64: int16ToBase64(pcm), sample_rate: 16000 } },
    "The speech could not be transcribed.",
  );
  if (!result) return;
  const text = String(result.text || "").trim();
  if (!text) {
    toast("Nothing was heard.", true);
    return;
  }
  const field = $("#dr");
  /* During a call, the spoken words are the message, so they are sent
     straight away and the reply can be spoken back. */
  if (state.callActive && field) {
    field.value = text;
    render();
    await actions.send();
    return;
  }
  const current = (field?.value || state.draft || "").trim();
  const next = current ? `${current} ${text}` : text;
  if (field) field.value = next;
  rememberDraft(next, state.cur);
  scheduleDraftSave();
  render();
}

/* Call turns. A generation changes when the call ends, so audio that was
   still being transcribed cannot be sent into the chat afterwards. */
let callGeneration = 0;
let callTranscribing = false;
let callListenAfter = 0;
const callTurns = [];
let callTurnRunning = false;

async function handleCallUtterance(pcm, generation) {
  if (!state.callActive || generation !== callGeneration || !pcm?.length) return;
  callTurns.push({ pcm, generation });
  if (callTurnRunning) return;
  callTurnRunning = true;
  try {
    while (callTurns.length) {
      const turn = callTurns.shift();
      if (!state.callActive || turn.generation !== callGeneration) continue;
      await transcribeCallTurn(turn.pcm, turn.generation);
    }
  } finally {
    callTurnRunning = false;
  }
}

async function transcribeCallTurn(pcm, generation) {
  callTranscribing = true;
  state.callPhase = "transcribing";
  render();
  let result = null;
  try {
    result = await api("/api/voice/transcribe", {
      method: "POST",
      body: { pcm_base64: int16ToBase64(pcm), sample_rate: 16000 },
    });
  } catch (error) {
    if (state.callActive && generation === callGeneration) {
      toast(error?.message || "The speech could not be transcribed.", true);
    }
  }
  callTranscribing = false;
  if (!state.callActive || generation !== callGeneration) return;
  const text = String(result?.text || "").trim();
  if (!text) {
    state.callPhase = state.callMuted ? "muted" : "listening";
    render();
    return;
  }

  /* The spoken words become the user's message in the open chat. Anything
     already typed in the composer is put back afterwards. */
  const field = $("#dr");
  const typed = field ? field.value : state.draft || "";
  if (field) field.value = text;
  else state.draft = text;
  state.callBusy = true;
  state.callPhase = "thinking";
  render();
  try {
    await actions.send();
  } finally {
    state.callBusy = false;
    callListenAfter = Date.now() + 500;
    if (state.callActive && generation === callGeneration) {
      state.callPhase = state.callMuted ? "muted" : "listening";
      const composer = $("#dr");
      if (typed.trim() && composer && !composer.value.trim()) {
        composer.value = typed;
        rememberDraft(typed, state.cur);
      }
      render();
    }
  }
}

/* Open the camera gate, register the devices the browser can see and start
   a capture session. The gate and the session are both real backend calls;
   the webview stream stays in memory and is never written to the profile. */
async function startCamera() {
  if (!navigator.mediaDevices?.getUserMedia) {
    toast("This build cannot open the camera.", true);
    return;
  }
  const gate = await call(
    "/api/hardware/camera",
    { method: "POST", body: { allowed: true } },
    "The camera could not be opened.",
  );
  if (!gate) return;
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ video: true });
  } catch {
    await api("/api/hardware/camera", { method: "POST", body: { allowed: false } }).catch(() => {});
    toast("The camera is not available.", true);
    return;
  }
  const devices = (await navigator.mediaDevices.enumerateDevices())
    .filter((device) => device.kind === "videoinput")
    .map((device) => ({ id: device.deviceId, label: device.label || "" }));
  if (!devices.length) {
    for (const track of stream.getTracks()) track.stop();
    await api("/api/hardware/camera", { method: "POST", body: { allowed: false } }).catch(() => {});
    toast("No camera was found on this machine.", true);
    return;
  }
  await api("/api/vision/devices", { method: "POST", body: { devices } }).catch(() => {});
  /* A session that sends frames to a model needs one selected. Without one,
     the frames stay on this machine until a message carries them. */
  const local = !!state.t.camlocal || !state.model;
  const destination = local ? "localonly" : "visionmodel";
  const session = await call(
    "/api/vision/capture",
    {
      method: "POST",
      body: {
        action: "start",
        source: "camera",
        mode: "live",
        device_id: devices[0].id,
        destination,
        model_id: local ? undefined : state.model,
        retention: "ephemeral",
        local,
      },
    },
    "The capture session could not start.",
  );
  if (!session?.session) {
    for (const track of stream.getTracks()) track.stop();
    await api("/api/hardware/camera", { method: "POST", body: { allowed: false } }).catch(() => {});
    return;
  }
  state.captureSession = session.session.id || "";
  /* The session starts awaiting permission. The person agreed in the
     camera dialog, so record the grant before any frame is taken. */
  const granted = await call(
    "/api/vision/capture",
    { method: "POST", body: { action: "grant", session_id: state.captureSession } },
    "The camera consent could not be recorded.",
  );
  if (!granted) {
    await api("/api/vision/capture", { method: "POST", body: { action: "stop", session_id: state.captureSession } }).catch(() => {});
    for (const track of stream.getTracks()) track.stop();
    await api("/api/hardware/camera", { method: "POST", body: { allowed: false } }).catch(() => {});
    state.captureSession = "";
    return;
  }
  state.camDevices = devices;
  state.cameraStream = stream;
  state.camOn = 1;
  render();
}

/* Stop the webview stream and close the backend session and gate. */
async function stopCamera() {
  const stream = state.cameraStream;
  if (stream) for (const track of stream.getTracks()) track.stop();
  state.cameraStream = null;
  if (state.captureSession) {
    await call(
      "/api/vision/capture",
      { method: "POST", body: { action: "stop", session_id: state.captureSession } },
      "The capture session could not be stopped.",
    );
  }
  await call("/api/hardware/camera", { method: "POST", body: { allowed: false } }, "").catch(() => {});
  state.captureSession = "";
  state.camOn = 0;
  state.pendingFrame = "";
  render();
}

/* Take one frame from the live camera, count it against the session and hold
   it for the next message. The bytes are a base64 JPEG, the shape the chat
   path already accepts. */
async function captureFrame() {
  const stream = state.cameraStream;
  const video = document.querySelector("#cam-preview");
  if (!stream || !video || !state.captureSession) {
    toast("The camera is not on.", true);
    return;
  }
  const canvas = document.createElement("canvas");
  canvas.width = video.videoWidth || 640;
  canvas.height = video.videoHeight || 480;
  canvas.getContext("2d").drawImage(video, 0, 0, canvas.width, canvas.height);
  const data = canvas.toDataURL("image/jpeg", 0.8).split(",")[1] || "";
  if (!data) {
    toast("The frame could not be read.", true);
    return;
  }
  const counted = await call(
    "/api/vision/frame",
    { method: "POST", body: { session_id: state.captureSession, image: data } },
    "The frame could not be counted.",
  );
  if (!counted) return;
  state.pendingFrame = data;
  toast("Frame attached to your next message.");
  render();
}

/* Put a chat's own selection back on screen.
   The record holds the model id, the effort level and the engine choice the
   chat ran with. A record without a model means the app was routing on its
   own, so the app's own choice stands. An effort the model does not take is
   left out rather than carried over, because the backend would refuse the
   next message over it. */
function restoreSelection(record) {
  if (record.model && state.models.some((model) => model.id === record.model)) {
    state.model = record.model;
  }
  const model = state.models.find((item) => item.id === state.model);
  if (record.effort && model?.e.includes(record.effort)) {
    state.eff[state.model] = record.effort;
  }
  if (record.engine && ENGINE_NAMES[record.engine]) {
    state.engine = ENGINE_NAMES[record.engine];
  }
}

/* Save the tasks. */
async function saveTodos() {
  await call("/api/settings", { method: "POST", body: { todos: todoEntries() } }, "The task could not be saved.");
}

/* The interface names the settings its own way; the backend names them its
   own way too. The settings that are not in this list have no place in the
   backend yet. */
const SETTING_NAMES = {
  showav: "avatar_enabled",
  speakout: "speak_replies",
  camlocal: "keep_frames_on_device",
  reason: "show_reasoning",
};

/* Run one desktop computer command.
 *
 * The shell answers in typed shapes, so the answer is read rather than
 * parsed. The cluster is marked busy while the command is in flight, the
 * answer is written into the store, and the toast says what happened. The
 * cluster is read again afterwards, so what is on screen is the shell's own
 * answer rather than a guess made here. */
async function runComputerCommand(command) {
  const conversation = state.cur;
  if (!conversation) return;
  if (!desktopShellAvailable()) {
    toast("The computer controls are only available in the desktop app.", true);
    return;
  }
  state.computer = { ...state.computer, busy: command, error: "" };
  render();
  const answer = await invokeComputer(command, conversation);
  if (state.cur !== conversation) return;
  if (!answer.ok) {
    state.computer = { ...state.computer, busy: "", error: answer.message };
    render();
    toast(answer.message, true);
    return;
  }
  const model = normalizeComputer(answer.payload);
  const settled = model.code === "ok";
  const pending = model.code === "cleanup_pending";
  state.computer = {
    ...state.computer,
    busy: "",
    error: settled ? "" : model.message,
    cleanupConfirmed: model.cleanupConfirmed,
    cleanupPending: model.cleanupPending,
    endedTurn: model.endedTurn,
    runStopped: model.runStopped,
    resumed: model.resumed,
  };
  render();
  toast(model.message, !settled && !pending);
  await refreshComputer(conversation);
  render();
}

export const actions = {
  /* ---- navigation ---- */
  nav(value) {
    state.view = value;
    if (value === "tools") state.toolsSub = null;
    state.pop = null;
    state.mcpSel = 0;
    /* The local runtime is only watched while its page is open. */
    stopWatchingLocalModels();
    /* The board is written to from other places too, so it is read again
       whenever it is opened. */
    if (value === "board") refreshBoard().then(() => render());
  },
  sub(value) {
    state.view = "settings";
    state.sub = value;
    state.pop = null;
    state.modal = null;
    /* The local runtime is watched while its page is open, so a runtime
       that starts or stops is noticed. */
    if (value === "ollama") {
      refreshLocalModels().then(() => render());
      watchLocalModels();
    } else {
      stopWatchingLocalModels();
    }
    /* The cache is only read when the page that shows it is open. */
    if (value === "adv") {
      refreshCache().then(() => render());
    }
  },
  async sub2() {
    await flushDraft(state.cur, $("#dr")?.value ?? state.draft);
    state.view = "settings";
    state.sub = "home";
    state.pop = null;
    stopWatchingLocalModels();
    /* The draft is saved before the screen changes, and that wait is why the
       screen has to be drawn here: the click that opened it was drawn before
       the wait, so without this the settings never appear. */
    render();
  },
  T(value) {
    toast(value);
  },

  /* ---- workspaces ---- */
  ws(value) {
    const workspace = state.ws.find((item) => item.key === Number(value));
    if (workspace) workspace.open = !workspace.open;
  },
  async wn(value) {
    await flushDraft(state.cur, $("#dr")?.value ?? state.draft);
    state.nws = Number(value);
    state.cur = null;
    state.msgs = [];
    clearFollowUps();
    state.view = "new";
    state.pop = null;
    restoreDraft(state.newDraft, null);
    /* The draft is saved before the screen changes, and that wait is why the
       screen has to be drawn here: the click that opened it was drawn before
       the wait, so without this the new session never appears. */
    render();
  },
  wsAdd() {
    state.modal = "ws";
    /* Only local folders are offered, so skip the empty type chooser. */
    state.wstep = 1;
    state.folder = "";
    state.pop = null;
  },
  wm(value, element) {
    const box = element.getBoundingClientRect();
    state.pop = { t: "wm", id: Number(value), x: box.right - 6, y: box.bottom };
  },
  async wren() {
    const workspace = state.ws.find((item) => item.key === state.pop?.id);
    state.pop = null;
    if (!workspace || workspace.unbound) return;
    state.prompt = {
      title: "Rename workspace",
      description: "The name is shown in the sidebar. The folder on disk does not change.",
      value: workspace.n,
      placeholder: "Workspace name",
      confirm: "Rename",
      action: "workspace",
      id: workspace.key,
    };
    render();
  },
  async wopen() {
    const workspace = state.ws.find((item) => item.key === state.pop?.id);
    state.pop = null;
    if (!workspace || workspace.unbound) return;
    await call("/api/workspace/reveal", { method: "POST", body: { folder: workspace.path || workspace.n } }, "The folder could not be opened.");
  },
  async wrm() {
    const workspace = state.ws.find((item) => item.key === state.pop?.id);
    state.pop = null;
    if (!workspace || workspace.unbound) return;
    if (!window.confirm("Remove this workspace from the list? Files are not deleted.")) return;
    state.ws = state.ws.filter((item) => item.key !== workspace.key);
    await call("/api/settings/workspaces/remove", { method: "POST", body: { id: workspace.id } }, "The workspace could not be removed.");
  },
  wnext() {
    state.wstep = 1;
  },
  wback() {
    state.wstep = 0;
  },
  async wpick() {
    const picked = await call("/api/workspace/pick-folder", { method: "POST", body: {} }, "The folder could not be opened.");
    if (picked && (picked.path || picked.folder)) {
      state.folder = picked.path || picked.folder;
      render();
    }
  },
  async wcreate() {
    if (!state.folder) return;
    const name = state.folder.split(/[\\/]/).filter(Boolean).pop() || "Workspace";
    const created = await call(
      "/api/settings/workspaces",
      { method: "POST", body: { name, folder: state.folder } },
      "The workspace could not be created.",
    );
    if (created) {
      const entry = created.workspace || created;
      const path = entry.folder || created.path || state.folder;
      const workspace = {
        /* The named registry gives the workspace its stable id and its
           canonical folder path. */
        id: entry.id || path,
        key: Date.now(),
        n: entry.name || name,
        c: created.color || "#e0a050",
        open: true,
        chats: [],
        path,
      };
      state.ws.push(workspace);
      state.nws = workspace.key;
      state.modal = null;
      render();
    }
  },
  wsel(value) {
    state.nws = Number(value);
    state.pop = null;
  },
  wchip() {
    state.pop = state.pop && state.pop.t === "wsp" ? null : { t: "wsp" };
  },

  /* ---- models ---- */
  mdl() {
    state.pop = state.pop && state.pop.t === "model" ? null : { t: "model" };
    state.q = "";
  },
  mq() {},
  pm(value) {
    state.model = value;
    /* Picking a model pins it, so the app stops routing on its own. The
       backend makes the same move when the choice is saved. */
    state.routing = "manual";
    state.pop = null;
    call("/api/models/select", { method: "POST", body: { model: value } }, "The model could not be selected.");
  },
  mp(value) {
    state.mpin = state.mpin.includes(value) ? state.mpin.filter((item) => item !== value) : [...state.mpin, value];
  },
  pe() {
    state.pop = { t: "model", sub: "eff" };
  },
  popm() {
    state.pop = { t: "model" };
  },
  se(value) {
    state.eff[state.model] = value;
    state.pop = null;
  },
  se2(value) {
    state.eff[state.model] = value;
  },
  pg() {
    state.pop = { t: "model", sub: "eng" };
  },
  eng() {
    state.pop = state.pop && state.pop.t === "eng" ? null : { t: "eng" };
  },
  sg(value) {
    state.engine = value;
    state.pop = null;
    call("/api/engine/select", { method: "POST", body: { engine: value } }, "The engine could not be selected.");
  },
  allm() {
    state.pop = null;
    state.modal = "models";
  },

  /* ---- model shortcuts ---- */
  shortcutadd() {
    state.shortcut = { model: "", step: "model" };
    state.shortcutQ = "";
    state.modal = "shortcut";
  },
  shortcut(value) {
    state.shortcut = { model: value, step: "key" };
    state.modal = "shortcut";
  },
  shortcutmodel(value) {
    state.shortcut = { model: value, step: "key" };
  },
  shortcutback() {
    state.shortcut = { model: "", step: "model" };
  },
  shortcutq() {},
  async shortcutkey(value) {
    const model = state.shortcut?.model;
    if (!model) return;
    const next = { ...state.shortcuts };
    /* A key belongs to one model, so it is taken away from the model that
       held it before. */
    for (const [id, key] of Object.entries(next)) {
      if (key === value) delete next[id];
    }
    next[model] = value;
    const saved = await call(
      "/api/settings",
      { method: "POST", body: { model_shortcuts: next } },
      "The shortcut could not be saved.",
    );
    if (!saved) return;
    /* The backend's own answer is the authority, so the screen shows what
       was really stored. */
    state.shortcuts = saved.settings?.model_shortcuts || next;
    toast("The shortcut was saved.");
  },
  async shortcutclear() {
    const model = state.shortcut?.model;
    if (!model) return;
    const next = { ...state.shortcuts };
    delete next[model];
    const saved = await call(
      "/api/settings",
      { method: "POST", body: { model_shortcuts: next } },
      "The shortcut could not be removed.",
    );
    if (!saved) return;
    state.shortcuts = saved.settings?.model_shortcuts || next;
    toast("The shortcut was removed.");
  },

  /* ---- the brain for voice ---- */
  vb() {
    state.pop = state.pop && state.pop.t === "vbrain" ? null : { t: "vbrain" };
    state.q = "";
  },
  async vbs(value) {
    /* An empty value puts the choice back in the app's hands. */
    const answer = await call(
      "/api/voice/brain",
      { method: "POST", body: { model: value || null } },
      "The voice brain could not be changed.",
    );
    if (!answer) return;
    state.voiceBrain = answer.preferred_voice_brain || "";
    state.voiceSelection = answer.selection || null;
    state.pop = null;
    toast(state.voiceBrain ? "The voice brain was changed." : "The app will choose the voice brain.");
  },

  /* ---- chats ---- */
  async chat(value) {
    const request = ++openingConversation;
    const previous = state.cur;
    const previousText = $("#dr")?.value ?? state.draft;
    /* The conversation being left keeps what was typed in it. */
    await flushDraft(previous, previousText);
    if (request !== openingConversation) return;

    state.cur = value;
    state.view = "chat";
    state.msgs = [];
    state.subagents = [];
    state.subagentsConversation = "";
    state.subagentDetail = null;
    state.subagentStopping = {};
    /* The durable queue belongs to one conversation. It is cleared before
       the new queue is read, so a late answer from the conversation that was
       closed cannot put its rows beside the open one. */
    clearFollowUps();
    /* A local edit that has not reached the store yet is newer than the
       copy the server is about to return. */
    state.draft = hasDirtyDraft(value) ? state.drafts[value] || "" : "";
    render();
    refreshFollowUps(value).then((changed) => {
      if (changed && state.cur === value) render();
    });
    /* In fixture mode the sample conversation is the point, so the live
       transcript is not read. */
    if (state.fixtures) {
      state.msgs = state.fixtureMsgs.map((message) => ({ ...message }));
      render();
      return;
    }
    const session = await call(
      `/api/sessions/${encodeURIComponent(value)}`,
      {},
      "The chat could not be opened.",
    );
    if (request !== openingConversation) return;
    const record = session?.session;
    const messages = record?.messages;
    /* The chat keeps the selection it ran with, so reopening it brings the
       same model, effort and engine back. */
    if (record) restoreSelection(record);
    /* The draft belongs to this conversation, not to whichever conversation
       happened to be open when the page was drawn. */
    if (record) restoreDraft(record.draft || "", value);
    /* The conversation is read while the person may already be typing. The
       transcript is only replaced when nothing has been said in it yet, so
       a message that was sent in the meantime is not lost. */
    if (Array.isArray(messages) && state.msgs.length === 0) {
      /* The backend keeps the messages as roles; the interface keeps them
         as the two sides of a conversation. */
      state.msgs = messages.map((message) => ({
        k: message.role === "user" ? "me" : "ai",
        t: message.content || "",
        /* A reasoning trace is kept with the message. The view decides
           whether to show it, so the preference takes effect at once. */
        reasoning: message.reasoning || "",
      }));
    }
    render();
    refreshSubagents(value).then((changed) => {
      if (changed && state.cur === value) render();
    });
    /* The desktop computer controls belong to the open conversation, so
       they are read again when another conversation is opened. */
    refreshComputer(value).then((changed) => {
      if (changed && state.cur === value) render();
    });
  },
  async newchat() {
    await flushDraft(state.cur, $("#dr")?.value ?? state.draft);
    state.cur = null;
    state.msgs = [];
    state.subagents = [];
    state.subagentsConversation = "";
    state.subagentDetail = null;
    state.subagentStopping = {};
    clearFollowUps();
    clearComputer();
    state.view = "new";
    restoreDraft(state.newDraft, null);
    render();
  },
  cm(value, element) {
    const box = element.getBoundingClientRect();
    state.pop = { t: "chat", id: value, x: box.right - 6, y: box.top };
  },
  /* The pin and delete icons on a session row. They act on the row they
     are on, so they do not need the menu to be open. */
  async chpin(value) {
    const id = value;
    await persistPinned(id, !state.pins.includes(id));
  },
  chdel(value) {
    state.del = value;
    state.pop = null;
    state.modal = "del";
  },
  async pin() {
    const id = state.pop?.id;
    state.pop = null;
    if (!id) return;
    await persistPinned(id, !state.pins.includes(id));
  },
  ren() {
    const id = state.pop?.id;
    const workspace = workspaceOf(id);
    const chat = workspace?.chats?.find((item) => item.id === id);
    state.pop = null;
    if (!chat) return;
    state.prompt = {
      title: "Rename chat",
      description: "The title is shown in the sidebar.",
      value: chat.t,
      placeholder: "Chat title",
      confirm: "Rename",
      action: "chat",
      id,
    };
    render();
  },
  dm() {
    state.del = state.pop?.id;
    state.pop = null;
    state.modal = "del";
  },
  async dok() {
    const target = state.del;
    state.modal = null;
    state.prompt = null;
    /* A list is deleted through its own confirmation. */
    if (target && typeof target === "object") {
      if (target.kind === "mcp") {
        await call(
          "/api/mcp/servers/remove",
          { method: "POST", body: { id: target.id } },
          "The server could not be removed.",
        );
        await refreshMcp();
        render();
        return;
      }
      await call("/api/board/columns/remove", { method: "POST", body: { id: target.id } }, "The list could not be deleted.");
      await refreshBoard();
      render();
      return;
    }
    const id = target;
    state.pins = state.pins.filter((item) => item !== id);
    forgetDraft(id);
    for (const workspace of state.ws) {
      workspace.chats = (workspace.chats || []).filter((chat) => chat.id !== id);
    }
    if (state.cur === id) {
      state.cur = null;
      state.msgs = [];
      clearFollowUps();
      state.view = "new";
      restoreDraft(state.newDraft, null);
    }
    await call(`/api/sessions/${id}`, { method: "DELETE" }, "The chat could not be deleted.");
  },

  /* ---- composer ---- */
  async send(mode = "send") {
    const field = $("#dr");
    const text = (field || { value: state.draft || "" }).value.trim();
    const wasRunning = !!state.run;
    const delivery = resolveDelivery(mode, wasRunning);
    const followUp = isFollowUpDelivery(delivery);
    if (state.view === "new" && !text) {
      toast("Type a task first");
      return;
    }

    /* The words leave the composer before the request goes out, but the
       durable copy is kept until the engine accepts them. A failed run can
       therefore put them back without pretending they were sent. */
    if (field) field.value = "";
    rememberDraft("", state.cur);

    let conversationId = state.cur;
    if (state.view === "new") {
      const workspace = state.ws.find((item) => item.key === state.nws) || state.ws[0];
      const created = await call(
        "/api/sessions",
        { method: "POST", body: { title: text.slice(0, 40), workspace: workspace?.path } },
        "The session could not be created.",
      );
      if (!created) {
        await restoreFailedDraft(null, text);
        if (field) field.value = text;
        state.draft = text;
        render();
        return;
      }
      /* The backend answers with the session it made. */
      const session = created?.session;
      const chat = {
        id: session?.id ?? Date.now(), t: session?.title || text.slice(0, 40),
        createdAt: session?.created_at_ms, updatedAt: session?.updated_at_ms,
      };
      if (workspace) {
        workspace.chats = [chat, ...(workspace.chats || [])];
        workspace.open = true;
      }
      conversationId = chat.id;
      state.cur = chat.id;
      state.msgs = [];
      state.view = "chat";
      rememberDraft("", conversationId);
    }
    /* A queued or steered message may appear as a pending user turn. It is
       not an answer from the parent run, and it never takes the parent's
       run id or live text away from it. */
    state.msgs.push({ k: "me", t: text || "Continue", ...(followUp ? { pending: 1 } : {}) });
    let runId = "";
    if (!followUp) {
      state.run = 1;
      /* The run carries an id, so the pieces of the answer that arrive on
         the event stream belong to this message and to no other. */
      runId = `run_${Date.now()}_${Math.floor(Math.random() * 100000)}`;
      state.runId = runId;
      state.streamText = "";
    }
    render();

    /* When the replies are spoken out loud, the model that answers is the
       voice brain: the one the person chose, or the app's own fastest
       model that can speak. */
    const spoken = !!state.t.speakout;
    const brain = spoken ? state.voiceBrain || state.voiceSelection?.brain?.id || "" : "";

    /* The chat carries its own selection: the model, the effort and the
       engine the person set for it. The backend keeps the selection with
       the chat, so reopening it brings the same one back.

       A model is sent only when one is pinned. Under automatic routing the
       app picks the model for each task, and sending one would force the
       choice and quietly turn automatic routing into a manual one.

       The effort belongs to the model it was chosen for. When the voice
       brain answers instead, that model is a different one and the effort
       is left out rather than sent to a model that does not take it. */
    const effort = currentEffort();
    const selection = {
      engine: state.engine,
      ...(state.routing === "manual" ? { model: state.model } : {}),
      ...(effort && !brain ? { effort } : {}),
    };

    /* The workspace the work is in. The backend uses it to decide which
       skills may be used and what an approval covers, so the chat's own
       workspace is sent rather than the one a new session would use. */
    const workspace = workspaceOf(conversationId) || currentWorkspace();

    const attempt = await callWithReason(
      "/api/chat",
      {
        method: "POST",
        body: {
          message: text,
          conversation: conversationId,
          delivery,
          ...(runId ? { run_id: runId } : {}),
          ...selection,
          ...(brain ? { model: brain } : {}),
          ...(state.pendingFrame ? { image: state.pendingFrame } : {}),
          /* The frame belongs to a camera session, and the consent that
             covers it belongs to that session. The backend is told which
             one, so a frame is never sent under somebody else's grant. */
          ...(state.pendingFrame && state.captureSession
            ? { capture_session: state.captureSession }
            : {}),
          ...(workspace?.path ? { workspace: workspace.path } : {}),
        },
      },
      "The answer could not be fetched.",
    );
    const reply = attempt.body;
    /* The frame belongs to the message just sent, not the next one. */
    state.pendingFrame = "";
    const stillOpen = conversationId === state.cur;

    if (reply) {
      const result = classifyChatReply(reply, delivery);
      if (result.followUp) {
        /* The backend accepted a durable follow-up. That is a success, but
           it is not an empty answer from the parent run. The parent keeps
           its run id, engine and live text until its own chat_done. */
        if (conversationId && !(state.drafts[conversationId] || "")) {
          await clearDraft(conversationId);
        }
        if (stillOpen) await refreshFollowUps(conversationId);
      } else {
        /* The finished answer is the truth. The live text is let go, and the
           active run is cleared only when it is still this request's run. */
        if (state.runId === runId) {
          state.run = 0;
          state.runId = "";
          state.streamText = "";
          state.activeEngine = "";
        }
        if (stillOpen) {
          const body = result.body;
          if (result.answer) {
            state.msgs.push({ k: "ai", t: result.answer, reasoning: body.reasoning || "" });
            if (body.cancelled) {
              state.msgs.push({ k: "ai", t: "The run was stopped.", error: 1 });
            }
            if (spoken || state.callActive) await speakText(result.answer);
          } else {
            state.msgs.push({ k: "ai", t: "The engine returned no answer.", error: 1 });
          }
        }
        /* The words were accepted, so the durable draft is gone. A newer
           edit made while the answer was running is left alone. */
        if (conversationId && !(state.drafts[conversationId] || "")) {
          await clearDraft(conversationId);
        }
      }
    } else {
      /* A failed follow-up does not clear the parent run. A failed ordinary
         request clears only the provisional run it started. */
      if (!followUp && state.runId === runId) {
        state.run = 0;
        state.runId = "";
        state.streamText = "";
        state.activeEngine = "";
      }
      /* The failure belongs in the transcript, not only in a toast that is
         gone by the time it is read. The reason comes with it, because
         "the engine did not answer" says nothing about what to do next. */
      const recovered = await restoreFailedDraft(conversationId, text);
      if (stillOpen) {
        const live = $("#dr");
        if (live && !live.value.trim()) {
          live.value = text;
          state.draft = text;
        }
        state.msgs.push({
          k: "ai",
          t: `The request failed: ${attempt.reason}`,
          error: 1,
          /* When a newer edit already occupies the composer, the failed
             words stay available instead of overwriting it. */
          ...(recovered ? {} : { recovery: text }),
        });
      }
    }
    render();
  },
  recover(value) {
    const index = Number(value);
    const text = state.msgs[index]?.recovery;
    if (!text) return;
    const field = $("#dr");
    if (field && field.value.trim()) {
      toast("The composer already has newer text.", true);
      return;
    }
    if (field) field.value = text;
    rememberDraft(text, state.cur);
    scheduleDraftSave();
    render();
  },
  async stop() {
    if (!state.run) return;
    const conversation = state.cur;
    state.run = 0;
    /* The stop reaches the run that is actually working, so the engine
       stops working on it instead of finishing into the void. */
    await call(
      "/api/chat/cancel",
      { method: "POST", body: { conversation } },
      "The run could not be stopped.",
    );
  },

  /* ---- durable follow-ups ---- */
  async qremove(value) {
    const conversation = state.cur;
    const id = String(value || "");
    if (!conversation || !id) return;
    const answer = await call(
      followUpItemPath(conversation, id, "remove"),
      { method: "DELETE" },
      "The queued follow-up could not be removed.",
    );
    if (answer && answer.removed !== false && state.cur === conversation) {
      state.queueItems = state.queueItems.filter((item) => String(item.id) !== id);
    }
    await refreshFollowUps(conversation);
    render();
  },
  async qretry(value) {
    const conversation = state.cur;
    const id = String(value || "");
    if (!conversation || !id) return;
    const answer = await call(
      followUpItemPath(conversation, id, "retry"),
      { method: "POST" },
      "The queued follow-up could not be retried.",
    );
    if (answer?.item && state.cur === conversation) {
      const item = answer.item;
      const index = state.queueItems.findIndex((entry) => String(entry.id) === id);
      if (index >= 0) state.queueItems[index] = item;
      else state.queueItems.push(item);
    }
    await refreshFollowUps(conversation);
    render();
  },

  /* ---- child agents ---- */
  subtoggle() {
    state.subagentsExpanded = state.subagentsExpanded === false;
  },
  async subopen(value) {
    const conversation = state.cur;
    const child = (state.subagents || []).find((item) => item.id === value);
    if (!conversation || !child) {
      toast("That child agent is no longer in this conversation.", true);
      return;
    }
    state.modal = "subagent";
    state.subagentDetail = { child: { ...child }, messages: [], loading: true };
    render();
    const answer = await call(
      `/api/sessions/${encodeURIComponent(conversation)}/children/${encodeURIComponent(value)}`,
      {},
      "The child transcript could not be opened.",
    );
    if (!answer) {
      state.subagentDetail = {
        child: { ...child },
        messages: [],
        error: "The child transcript could not be opened.",
      };
      render();
      return;
    }
    state.subagentDetail = {
      child: answer.child || { ...child },
      messages: Array.isArray(answer.messages) ? answer.messages : [],
    };
    render();
  },
  async substop(value) {
    const conversation = state.cur;
    const child = (state.subagents || []).find((item) => item.id === value);
    if (!conversation || !child || state.subagentStopping?.[value]) return;
    state.subagentStopping = { ...(state.subagentStopping || {}), [value]: true };
    render();
    const answer = await call(
      `/api/sessions/${encodeURIComponent(conversation)}/children/${encodeURIComponent(value)}/stop`,
      { method: "POST" },
      "The child agent could not be stopped.",
    );
    const stopping = { ...(state.subagentStopping || {}) };
    delete stopping[value];
    state.subagentStopping = stopping;
    if (answer) {
      toast(answer.stopped === false ? "The child agent had already finished." : "The child agent was stopped.");
    }
    await refreshSubagents(conversation);
    render();
  },
  /* ---- desktop computer controls ---- */
  async computertakeover() {
    await runComputerCommand(COMPUTER_COMMANDS.takeover);
  },
  async computergiveback() {
    await runComputerCommand(COMPUTER_COMMANDS.giveBack);
  },
  async computerstop() {
    await runComputerCommand(COMPUTER_COMMANDS.stopSession);
  },
  async computerendturn() {
    await runComputerCommand(COMPUTER_COMMANDS.endTurn);
  },

  starter(value) {
    /* The starter puts its text in the field, so the screen is drawn again
       and the field is focused: the person can carry on typing.
       The field is written first, because a draw reads the field back into
       the store. */
    const text = `${value}: `;
    const field = $("#dr");
    if (field) {
      field.value = text;
      field.focus();
      if (typeof field.setSelectionRange === "function") {
        field.setSelectionRange(text.length, text.length);
      }
    }
    rememberDraft(text, state.cur);
    scheduleDraftSave();
  },

  /* ---- dashboard ---- */
  dashRange(value) {
    state.dashboardDays = Number(value);
  },
  async tdadd() {
    const title = ($("#tdt")?.value || "").trim();
    if (!title) {
      toast("Type a task first");
      return;
    }
    const due = dueFromField($("#tdd")?.value);
    const kind = $("#tdy")?.value || "note";
    const task = {
      id: `local-${Date.now()}`,
      t: title,
      due,
      type: kind,
      done: 0,
      fired: 0,
      snoozedUntil: 0,
    };
    state.todos.push(task);
    state.taskDraft = {};
    await saveTodos();
    toast(due ? "The reminder was added." : "The task was added.");
  },
  tdn(value) {
    const task = state.todos.find((item) => String(item.id) === String(value));
    if (task) task.done = task.done ? 0 : 1;
    saveTodos();
  },
  tdx(value) {
    state.todos = state.todos.filter((item) => String(item.id) !== String(value));
    saveTodos();
  },
  async tdtest() {
    const result = await call("/api/reminders/test", { method: "POST" }, "The test reminder could not be made.");
    if (result) toast(result.message || "The test reminder will fire in five seconds.");
  },
  async snz() {
    const id = state.alarm?.id;
    if (!id) return;
    const result = await call(`/api/reminders/${encodeURIComponent(id)}/snooze`, { method: "POST" }, "The reminder could not be snoozed.");
    if (!result) return;
    const task = state.todos.find((item) => String(item.id) === String(id));
    if (task) {
      task.due = result.snoozed_until || task.due;
      task.snoozedUntil = result.snoozed_until || 0;
      task.fired = 0;
    }
    state.alarm = null;
    toast(result.message || "The reminder will come back in five minutes.");
    render();
  },
  async dis() {
    const id = state.alarm?.id;
    if (!id) return;
    const result = await call(`/api/reminders/${encodeURIComponent(id)}/dismiss`, { method: "POST" }, "The reminder could not be dismissed.");
    if (!result) return;
    const task = state.todos.find((item) => String(item.id) === String(id));
    if (task) {
      task.done = 1;
      task.fired = 1;
    }
    state.alarm = null;
    render();
  },

  /* ---- board ---- */
  async cardo(value) {
    state.cardSel = value;
    state.modal = "card";
    /* The card's own route carries the comments and the checklist. The
       board carries the number of comments, so the card face is right
       before the card is opened. */
    if (state.fixtures) return;
    const [detail, history] = await Promise.all([
      call(`/api/board/cards/${value}`, {}, "The card could not be opened."),
      call(`/api/board/cards/${value}/history`, {}, "The card's history could not be read."),
    ]);
    if (!detail) return;
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === value);
    if (!card) return;
    card.ck = (detail.card?.checklist || []).map((item) => ({
      t: item.text || "",
      done: !!item.done,
    }));
    card.cm = (detail.comments || []).map((comment) => ({
      id: comment.id || "",
      body: comment.body || "",
    }));
    card.cmc = card.cm.length;
    state.cardHistory = history?.events || [];
    render();
  },
  async cadd(value) {
    const columnId = value;
    const title = ($(`#nc${columnId}`)?.value || "").trim();
    if (!title) {
      toast("Give the card a title.");
      return;
    }
    const created = await call("/api/board/cards", { method: "POST", body: { title, column: columnId } }, "The card could not be added.");
    if (created) {
      await refreshBoard();
      render();
    }
  },
  async lst() {
    state.prompt = {
      title: "Add a list",
      description: "A list is a column on the board.",
      value: "",
      placeholder: "List name",
      confirm: "Add list",
      action: "list",
    };
    render();
  },
  lren(value, element) {
    const column = state.board.find((item) => item.id === value);
    if (!column || !element) return;
    const open = state.pop?.t === "list" && state.pop.id === value;
    if (open) {
      state.pop = null;
      return;
    }
    const box = element.getBoundingClientRect();
    state.pop = { t: "list", id: value, x: box.right - 6, y: box.bottom + 4 };
  },
  lrename() {
    const column = state.board.find((item) => item.id === state.pop?.id);
    state.pop = null;
    if (!column) return;
    state.prompt = {
      title: "Rename list",
      description: "The name is shown at the top of this column.",
      value: column.n,
      placeholder: "List name",
      confirm: "Rename",
      action: "list",
      id: column.id,
    };
  },
  ladd() {
    const id = state.pop?.id;
    state.pop = null;
    if (!id) return;
    setTimeout(() => document.getElementById(`nc${id}`)?.focus(), 0);
  },
  ldel() {
    const column = state.board.find((item) => item.id === state.pop?.id);
    state.pop = null;
    if (!column) return;
    state.modal = "del";
    state.del = { kind: "list", id: column.id };
  },
  async clb(value) {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    if (!card) return;
    const index = Number(value);
    card.lb = card.lb.includes(index) ? card.lb.filter((item) => item !== index) : [...card.lb, index];
    await call(
      "/api/board/cards/update",
      { method: "POST", body: { id: card.id, labels: card.lb.map((item) => LABELS[item][1]) } },
      "The card could not be updated.",
    );
  },
  async ckt(value) {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    if (!card) return;
    card.ck[Number(value)].done = card.ck[Number(value)].done ? 0 : 1;
    await call(
      "/api/board/cards/update",
      { method: "POST", body: { id: card.id, checklist: checklistBody(card) } },
      "The card could not be updated.",
    );
  },
  async cka() {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    const title = ($("#cki")?.value || "").trim();
    if (!card || !title) return;
    card.ck.push({ t: title, done: 0 });
    await call(
      "/api/board/cards/update",
      { method: "POST", body: { id: card.id, checklist: checklistBody(card) } },
      "The card could not be updated.",
    );
  },
  async cma() {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    const comment = ($("#cmi")?.value || "").trim();
    if (!card || !comment) return;
    const added = await call(
      "/api/board/comments",
      { method: "POST", body: { card_id: card.id, body: comment } },
      "The comment could not be added.",
    );
    /* The comment the backend saved is the one that is shown, so the list
       and the card face agree with what is on the board. */
    if (!added) return;
    card.cm.push({ id: added.comment?.id || "", body: added.comment?.body || comment });
    card.cmc = card.cm.length;
    render();
  },
  async cmr(value) {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    if (!card || !value) return;
    const saved = await call(
      "/api/board/comments/remove",
      { method: "POST", body: { id: value } },
      "The comment could not be removed.",
    );
    if (!saved) return;
    card.cm = card.cm.filter((item) => String(item.id) !== String(value));
    card.cmc = card.cm.length;
    render();
  },
  crun() {
    toast("Starts a session in the workspace and links the run to this card");
  },
  async cdel() {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    if (!card) return;
    if (!window.confirm("Delete this card?")) return;
    state.modal = null;
    await call("/api/board/cards/remove", { method: "POST", body: { id: card.id } }, "The card could not be deleted.");
    await refreshBoard();
    render();
  },
  async setCardField(field, value) {
    const card = state.board.flatMap((item) => item.cards).find((item) => item.id === state.cardSel);
    if (!card) return;

    /* The interface names the fields its own way; the backend names them its
       own way too. */
    if (field === "t") {
      card.t = value;
      await call("/api/board/cards/update", { method: "POST", body: { id: card.id, title: value } }, "The card could not be updated.");
      return;
    }
    if (field === "d") {
      card.d = value;
      await call("/api/board/cards/update", { method: "POST", body: { id: card.id, body: value } }, "The card could not be updated.");
      return;
    }
    if (field === "due") {
      card.due = value;
      const due = value ? Date.parse(`${value}T00:00:00`) : null;
      await call("/api/board/cards/update", { method: "POST", body: { id: card.id, due_at: Number.isNaN(due) ? null : due } }, "The card could not be updated.");
      return;
    }
    if (field === "dep") {
      card.dep = value === "0" ? 0 : value;
      await call("/api/board/dependencies", { method: "POST", body: { card_id: card.id, depends_on: card.dep ? [card.dep] : [] } }, "The card could not be updated.");
      return;
    }
    card[field] = value;
    await call("/api/board/cards/update", { method: "POST", body: { id: card.id, [field]: card[field] } }, "The card could not be updated.");
  },
  async moveCard(cardId, columnId, before) {
    let moved = null;
    let from = null;
    for (const column of state.board) {
      const found = column.cards.find((card) => card.id === cardId);
      if (found) {
        moved = found;
        from = column;
      }
    }
    if (!moved) return;
    if (before && before.dataset.card === moved.id) return;
    from.cards = from.cards.filter((card) => card !== moved);
    const to = state.board.find((column) => column.id === columnId);
    if (!to) return;
    const index = before ? to.cards.findIndex((card) => card.id === before.dataset.card) : -1;
    if (index < 0) to.cards.push(moved);
    else to.cards.splice(index, 0, moved);
    state.drag = 0;
    await call("/api/board/cards/update", { method: "POST", body: { id: moved.id, column: columnId } }, "The card could not be moved.");
  },

  /* ---- automations ---- */
  asel(value) {
    state.autoSel = String(value);
  },
  aback() {
    state.autoSel = null;
  },
  async aon(value) {
    const automation = state.autos.find((item) => String(item.id) === String(value));
    if (!automation) return;
    const enabled = !automation.on;
    const saved = await call(
      "/api/automations/update",
      { method: "POST", body: { id: automation.id, enabled } },
      "The automation could not be changed.",
    );
    if (!saved) return;
    await refreshAutos();
    render();
  },
  async arun(value) {
    const automation = state.autos.find((item) => String(item.id) === String(value));
    if (!automation) return;
    /* Show the run as it starts, so a long answer still gives feedback. */
    const pending = { t: "Just now", s: "Running" };
    automation.runs.unshift(pending);
    render();
    const run = await call(
      "/api/automations/run",
      { method: "POST", body: { id: automation.id } },
      "The automation could not be run.",
    );
    if (!run) {
      automation.runs = automation.runs.filter((item) => item !== pending);
      render();
      return;
    }
    await refreshAutos();
    render();
  },
  async adel(value) {
    if (!window.confirm("Delete this automation?")) return;
    const saved = await call(
      "/api/automations/remove",
      { method: "POST", body: { id: String(value) } },
      "The automation could not be deleted.",
    );
    if (!saved) return;
    if (String(state.autoSel) === String(value)) state.autoSel = null;
    await refreshAutos();
    render();
  },
  aadd() {
    state.modal = "auto";
  },
  async asave() {
    const name = ($("#an")?.value || "").trim();
    const prompt = ($("#ap")?.value || "").trim();
    if (!name || !prompt) {
      toast("Name and prompt are required");
      return;
    }
    const key = $("#aw")?.value;
    const workspace = state.ws.find((entry) => String(entry.key) === String(key));
    const saved = await call(
      "/api/automations",
      {
        method: "POST",
        body: {
          name,
          prompt,
          workspace: workspace ? workspace.path : "",
          kind: $("#as")?.value || "daily",
          time: $("#at")?.value || "09:00",
          day: $("#ad")?.value || "Mon",
          every: Number($("#ae")?.value) || 60,
          notify: !!$("#anf")?.checked,
        },
      },
      "The automation could not be created.",
    );
    if (!saved) return;
    state.modal = null;
    await refreshAutos();
    render();
  },

  /* ---- skills ---- */
  async skon(value) {
    const skill = state.skills.find((item) => String(item.id) === String(value));
    if (!skill) return;
    skill.on = skill.on ? 0 : 1;
    await call(
      "/api/skills/state",
      { method: "POST", body: { name: skill.n, enabled: !!skill.on } },
      "The skill state could not be saved.",
    );
  },
  skview(value) {
    state.skView = value === "list" ? "list" : "grid";
  },
  async skapprove(value) {
    const skill = state.skills.find((item) => String(item.id) === String(value));
    if (!skill) return;
    const saved = await call(
      "/api/skills/state",
      { method: "POST", body: { name: skill.n, reviewed: true } },
      "The skill could not be approved.",
    );
    if (!saved) return;
    skill.approved = true;
    skill.needsReview = false;
    await refreshSkills();
    render();
  },
  skf(value) {
    state.skF = value;
    render();
  },
  skadd() {
    state.modal = "skill";
  },
  async sksave() {
    const name = ($("#sn")?.value || "").trim();
    if (!name) {
      toast("Give the skill a name");
      return;
    }
    const description = $("#sd")?.value || "No description";
    const instructions = $("#si")?.value || `# ${name}`;
    const scope = $("#ss")?.value || "All workspaces";
    const created = await call(
      "/api/skills/create",
      { method: "POST", body: { name, description, instructions, scope } },
      "The skill could not be created.",
    );
    if (!created) return;
    await call(
      "/api/skills/state",
      { method: "POST", body: { name: created.name, enabled: true, scope } },
      "The skill state could not be saved.",
    );
    state.modal = null;
    await refreshSkills();
    render();
  },

  /* ---- migration ---- */
  async migrefresh() {
    const sources = await call("/api/migration/sources", {}, "The sources could not be read.");
    if (sources) state.migSources = sources;
    render();
  },
  async migscan(value) {
    state.migSource = value;
    state.migReport = null;
    const answer = await call(
      "/api/migration/plan",
      { method: "POST", body: { source: value } },
      "The source could not be scanned.",
    );
    if (!answer) return;
    state.migPlan = answer.plan;
    state.migFingerprint = answer.fingerprint || "";
    render();
  },
  async migapply() {
    if (!state.migSource) return;
    /* An irreversible import needs an explicit confirmation. */
    if (!window.confirm("Import these items into XELOXY?")) return;
    const report = await call(
      "/api/migration/apply",
      {
        method: "POST",
        body: { source: state.migSource, fingerprint: state.migFingerprint },
      },
      "The import could not be completed.",
    );
    if (!report) return;
    state.migReport = report.report || report;
    state.migPlan = null;
    await refreshSkills();
    render();
  },

  /* ---- integrations ---- */
  async kdet() {
    await refreshKiri();
    render();
  },
  kget() {
    toast("Opens the Kiri download page in your browser; XELOXY never installs it");
  },
  kopen() {
    toast("Opens the Kiri app");
  },

  /* ---- Slack ---- */
  async slacknew() {
    /* The scope list is read before the sheet opens, so the person sees
       what the app will ask Slack for while they are setting it up. */
    const scopes = await call("/api/connectors/slack/scopes", {}, "The Slack scope list could not be read.");
    state.slack.scopes = scopes?.scopes || [];
    state.slack.configured = !!scopes?.app_configured;
    state.slack.step = "";
    state.modal = "slack";
    render();
  },
  async slackcfg() {
    const clientId = ($("#slackId")?.value || "").trim();
    const clientSecret = ($("#slackSecret")?.value || "").trim();
    const redirectUri = ($("#slackRedirect")?.value || "").trim();
    if (!clientId || !clientSecret || !redirectUri) {
      toast("The client ID, the client secret and the redirect URI are all needed.", true);
      return;
    }
    const saved = await call(
      "/api/connectors/slack/configure",
      { method: "POST", body: { client_id: clientId, client_secret: clientSecret, redirect_uri: redirectUri } },
      "The Slack application could not be saved.",
    );
    if (!saved) return;
    state.slack.configured = true;
    state.slack.redirect = redirectUri;
    state.modal = null;
    toast("The Slack application was saved to the vault.");
    render();
  },
  async slackauth() {
    const started = await call(
      "/api/connectors/slack/authorize",
      { method: "POST", body: { extra_scopes: [] } },
      "The Slack approval link could not be built.",
    );
    if (!started) return;
    state.slack.url = started.authorize_url || "";
    /* The proof key of the sign-in. The backend keeps its own copy and
       refuses a code that comes with another key. */
    state.slack.state = started.state || "";
    state.slack.step = "code";
    state.modal = "slack";
    render();
  },
  async slackcb() {
    const code = ($("#slackCode")?.value || "").trim();
    if (!code) {
      toast("Paste the code Slack gave you.", true);
      return;
    }
    const done = await call(
      "/api/connectors/slack/callback",
      { method: "POST", body: { code, state: state.slack.state || "" } },
      "The Slack workspace could not be connected.",
    );
    if (!done) return;
    state.slack.workspace = done.workspace || "";
    state.slack.state = "";
    state.slack.step = "";
    state.modal = null;
    toast(`Slack connected to ${done.workspace || "the workspace"}.`);
    await loadAll();
    render();
  },
  async slackdisc() {
    if (!window.confirm("Disconnect this Slack workspace?")) return;
    const done = await call(
      "/api/connectors/slack/disconnect",
      { method: "POST", body: {} },
      "The Slack workspace could not be disconnected.",
    );
    if (!done) return;
    state.slack.workspace = "";
    state.slack.channels = [];
    await loadAll();
    render();
  },
  async slackch() {
    const channels = await call("/api/connectors/slack/channels", {}, "The Slack channels could not be read.");
    if (!channels) return;
    state.slack.channels = channels.channels || [];
    render();
  },

  /* ---- the cache ---- */
  async cacheopen() {
    state.modal = "cache";
    await refreshCache();
    render();
  },
  async cacherepair() {
    const started = await call(
      "/api/cache/repair",
      { method: "POST", body: {} },
      "The cache could not be repaired.",
    );
    if (!started) return;
    state.cacheJob = {
      kind: "repair",
      phase: "working",
      step: "Starting",
      done: 0,
      total: 2,
      message: "",
      freed_bytes: 0,
    };
    render();
  },
  async cachereset() {
    if (
      !window.confirm(
        "Reset the cache? The window's own cache is cleared the next time XELOXY starts. Your profile is not touched.",
      )
    )
      return;
    const started = await call(
      "/api/cache/reset",
      { method: "POST", body: {} },
      "The cache could not be reset.",
    );
    if (!started) return;
    state.cacheJob = {
      kind: "reset",
      phase: "working",
      step: "Starting",
      done: 0,
      total: 2,
      message: "",
      freed_bytes: 0,
    };
    render();
  },
  async cachecancel() {
    const stopped = await call(
      "/api/cache/cancel",
      { method: "POST", body: {} },
      "The job could not be stopped.",
    );
    if (!stopped) return;
    render();
  },

  /* ---- diagnostics ---- */
  async diagref() {
    const [memory, usage, breakers, hal] = await Promise.all([
      call("/api/memory/status", {}, "The memory status could not be read."),
      call("/api/usage", {}, "The usage summary could not be read."),
      call("/api/breakers", {}, "The circuit breakers could not be read."),
      call("/api/hal", {}, "The hardware profile could not be read."),
    ]);
    state.diag = {
      memory: memory || state.diag.memory,
      usage: usage || state.diag.usage,
      breakers: breakers || state.diag.breakers,
      hal: hal || state.diag.hal,
    };
    render();
  },

  /* ---- approvals ---- */
  async appr(value, element) {
    const answer = element?.dataset?.answer || "once";
    const saved = await call(
      `/api/approvals/${encodeURIComponent(value)}`,
      { method: "POST", body: { answer } },
      "The approval could not be answered.",
    );
    if (!saved) return;
    state.approvals = state.approvals.filter((item) => String(item.id) !== String(value));
    render();
  },
  async apprd(value) {
    const saved = await call(
      `/api/approvals/${encodeURIComponent(value)}/dismiss`,
      { method: "POST" },
      "The request could not be dismissed.",
    );
    if (!saved) return;
    state.approvals = state.approvals.filter((item) => String(item.id) !== String(value));
    render();
  },

  /* ---- settings ---- */
  tg(value) {
    state.t[value] = state.t[value] ? 0 : 1;
    const name = SETTING_NAMES[value];
    /* The named settings have their own field; everything else is kept in
       the profile's toggle map, so every switch is saved. */
    const body = name
      ? { [name]: !!state.t[value] }
      : { toggles: { [value]: !!state.t[value] } };
    call("/api/settings", { method: "POST", body }, "The setting could not be saved.");
  },
  th(value) {
    state.theme = value;
    call("/api/settings", { method: "POST", body: { theme: value } }, "The theme could not be saved.");
  },
  /* How the app looks for a new engine version. The backend owns the
     mode, so the screen is drawn again from what the backend kept. */
  async updatemode(value) {
    const saved = await call(
      "/api/engines/update-mode",
      { method: "POST", body: { mode: value } },
      "The update mode could not be saved.",
    );
    if (!saved) return;
    state.update = { ...(state.update || {}), ...saved };
    toast("The update mode is saved.");
    render();
  },
  fr(value) {
    state.folders.splice(Number(value), 1);
  },
  async gr(value) {
    const grant = state.grants[Number(value)];
    if (!grant) return;
    state.grants.splice(Number(value), 1);
    await call("/api/approvals/revoke", { method: "POST", body: { capability: grant } }, "The grant could not be withdrawn.");
  },
  /* Read the local runtime again. */
  async ollr() {
    await refreshLocalModels();
    render();
  },
  /* Choose a local model for the chats.
   *
   * The model has to be in the catalogue before it can be chosen, so the
   * runtime is asked for its models and the local provider is connected
   * first. A local runtime needs no key. */
  async os(value) {
    const index = Number(value);
    const model = state.oll[index];
    if (!model) return;
    state.ollSel = index;
    render();

    const discovered = await call(
      "/api/providers/discover",
      { method: "POST", body: { id: "ollama" } },
      "The local runtime could not be read.",
    );
    if (!discovered) return;

    const connected = await call(
      "/api/providers/connect",
      { method: "POST", body: { id: "ollama" } },
      "The local runtime could not be connected.",
    );
    if (!connected) return;

    const chosen = await call(
      "/api/models/select",
      { method: "POST", body: { model: `ollama/${model.id}` } },
      "That model could not be chosen.",
    );
    if (!chosen) return;

    /* The catalogue is read again, because the local models are in it now.
       The choice is set after that, so the reading does not put the old
       model back. */
    await loadAll();
    state.model = `ollama/${model.id}`;
    toast(`${model.n} is now the model for new chats.`);
    render();
  },
  pa() {
    state.modal = "prov";
  },
  pc(value) {
    /* The key is asked for in the app, then handed straight to the backend,
       which puts it in the vault. It is never kept in the page. */
    const provider = state.allp.find((item) => String(item.id) === String(value));
    state.modal = null;
    state.prompt = {
      title: `Connect ${provider?.n || value}`,
      description: "The key is stored in the Windows vault on this device. It is never written to a file the app owns.",
      value: "",
      placeholder: "API key",
      confirm: "Connect",
      type: "password",
      action: "provider",
      id: value,
    };
    render();
  },
  async pd(value) {
    /* The backend keys the credential by the provider's stable id. */
    const id = String(value);
    const provider = state.prov.find((item) => String(item.id) === id);
    if (!provider) return;
    const done = await call("/api/providers/disconnect", { method: "POST", body: { id } }, "The provider could not be disconnected.");
    if (!done) return;
    /* A shared credential can disconnect more than one catalogue entry, so
       the backend list is read again instead of being guessed here. */
    await loadAll();
    render();
  },

  /* ---- voice and camera ---- */
  vc(value) {
    state.vprov = state.vprov.includes(value) ? state.vprov.filter((item) => item !== value) : [...state.vprov, value];
  },
  cam() {
    if (state.camOn) {
      stopCamera();
      return;
    }
    state.modal = "cam";
  },
  async camok() {
    state.modal = null;
    render();
    await startCamera();
  },
  /* The composer's attach button takes a frame from the live camera. */
  attach() {
    if (!state.camOn) {
      state.modal = "cam";
      render();
      return;
    }
    captureFrame();
  },

  /* ---- the microphone ----
     The recording is real: the app asks in its own dialog, the backend
     opens the hardware gate, the webview records, and the audio goes to
     the speech-to-text engine the person has configured. */
  mic() {
    state.modal = "mic";
  },
  async micok() {
    state.modal = null;
    const allowed = await call(
      "/api/hardware/microphone",
      { method: "POST", body: { allowed: true } },
      "The microphone could not be opened.",
    );
    if (!allowed) return;
    await startRecording();
  },
  micstop() {
    const recorder = state.recorder;
    if (!recorder) return;
    state.listening = 0;
    state.recorder = null;
    if (recorder.state !== "inactive") recorder.stop();
  },

  async speak() {
    const text = ($("#dr")?.value || "").trim() || "Hello, I am your assistant.";
    await speakText(text);
  },

  /* ---- live voice call ----
     Clicking Call connects the microphone and keeps it open. Each time the
     person finishes speaking, the words are transcribed in the language
     they were spoken, added to the chat, and sent. The answer is added to
     the chat and spoken, and then the call listens again. */
  async call() {
    if (state.callActive || state.callConnecting) return;
    state.callConnecting = true;
    state.callPhase = "connecting";
    render();
    const allowed = await call(
      "/api/hardware/microphone",
      { method: "POST", body: { allowed: true } },
      "The microphone could not be opened.",
    );
    if (!allowed) {
      state.callConnecting = false;
      state.callPhase = "";
      render();
      return;
    }
    callGeneration += 1;
    const generation = callGeneration;
    try {
      await openCallAudio({
        canListen: () =>
          state.callActive &&
          !state.callMuted &&
          !state.callBusy &&
          !state.speaking &&
          !state.run &&
          !callTranscribing &&
          Date.now() >= callListenAfter,
        onUtterance: (pcm) => {
          handleCallUtterance(pcm, generation);
        },
      });
    } catch (error) {
      state.callConnecting = false;
      state.callPhase = "";
      toast(error?.name === "NotAllowedError" ? "Microphone permission was not given." : "The microphone is not available.", true);
      render();
      return;
    }
    if (generation !== callGeneration) {
      closeCallAudio();
      return;
    }
    state.callConnecting = false;
    state.t.showav = 1;
    state.t.speakout = 1;
    if (narrowPanel?.matches) state.avFloating = true;
    else state.avOpen = true;
    state.callActive = true;
    state.callMuted = false;
    state.callSpeakerMuted = false;
    state.callBusy = false;
    state.callPhase = "listening";
    state.callStartedAt = Date.now();
    if (globalThis.__xeloxyCallTimer) clearInterval(globalThis.__xeloxyCallTimer);
    globalThis.__xeloxyCallTimer = setInterval(() => {
      if (!state.callActive) {
        clearInterval(globalThis.__xeloxyCallTimer);
        globalThis.__xeloxyCallTimer = 0;
        return;
      }
      render();
    }, 1000);
    toast("Call connected");
    render();
  },
  callend() {
    callGeneration += 1;
    closeCallAudio();
    stopSpeechPlayback();
    if (state.listening) actions.micstop();
    if (globalThis.__xeloxyCallTimer) {
      clearInterval(globalThis.__xeloxyCallTimer);
      globalThis.__xeloxyCallTimer = 0;
    }
    state.callActive = false;
    state.callConnecting = false;
    state.callMuted = false;
    state.callSpeakerMuted = false;
    state.callBusy = false;
    state.callPhase = "";
    state.callStartedAt = 0;
    callTranscribing = false;
    toast("Call ended");
  },
  callmute() {
    state.callMuted = !state.callMuted;
    setCallAudioMuted(state.callMuted);
    if (state.callMuted && state.listening) actions.micstop();
  },
  callspeaker() {
    state.callSpeakerMuted = !state.callSpeakerMuted;
    if (state.callSpeakerMuted) stopSpeechPlayback();
  },
  async calltalk() {
    if (state.callMuted) {
      state.callMuted = false;
      setCallAudioMuted(false);
    }
  },

  /* ---- avatar ---- */
  avt() {
    if (narrowPanel?.matches) state.avFloating = !state.avFloating;
    else state.avOpen = !state.avOpen;
  },
  avtab(value) {
    state.avTab = value;
  },
  avfold(value) {
    state.avFold = { ...state.avFold, [value]: !state.avFold[value] };
  },
  avmenu(value, element) {
    if (state.pop?.t === "avmenu" || !element) {
      state.pop = null;
      return;
    }
    const box = element.getBoundingClientRect();
    state.pop = { t: "avmenu", x: box.right, y: box.bottom };
  },
  avm(value) {
    state.pop = null;
    if (value === "change") {
      state.modal = "avatar";
      return;
    }
    if (value === "speakout" || value === "hide") return actions.tg(value === "hide" ? "showav" : value);
    if (value === "cam") return actions.cam();
    if (value === "min") return actions.avt();
    if (value === "settings") return actions.sub("voice");
  },
  avstyle(value) {
    if (value === "custom" && !state.avImage) return;
    if (!["companion", "hologram", "custom"].includes(value)) return;
    state.avStyle = value;
    try {
      localStorage.setItem("xeloxy.avatar.style", value);
    } catch {}
  },
  avdone() {
    state.modal = null;
    try {
      localStorage.setItem("xeloxy.avatar.style", state.avStyle || "companion");
      if (state.avImage) localStorage.setItem("xeloxy.avatar.custom", state.avImage);
    } catch {}
  },
  avpick() {
    /* The picker lives outside #root. Every click redraws #root, and a file
       input inside that redraw is removed while the file dialog is open, so
       the chosen image never reaches the change listener. */
    let input = document.getElementById("av-file");
    if (!input) {
      input = document.createElement("input");
      input.type = "file";
      input.id = "av-file";
      input.accept = "image/*";
      input.hidden = true;
      document.body.appendChild(input);
    }
    input.value = "";
    input.click();
  },
  avclear() {
    state.avImage = "";
    state.avStyle = "companion";
    try {
      localStorage.removeItem("xeloxy.avatar.custom");
      localStorage.setItem("xeloxy.avatar.style", "companion");
    } catch {}
  },
  /* The panel's message field sends through the composer, so a message
     from either place is the same message: same chat, model and queue. */
  async avsend() {
    const field = $("#avm");
    const text = (field?.value || "").trim();
    if (!text) {
      toast("Type a message first");
      return;
    }
    const composer = $("#dr");
    if (!composer) {
      toast("Open a chat to send a message.", true);
      return;
    }
    composer.value = text;
    field.value = "";
    state.avDraft = "";
    await actions.send();
  },
  to(value) {
    const message = state.msgs[Number(value)];
    if (message) message.o = message.o ? 0 : 1;
  },

  /* ---- account ---- */
  acct() {
    state.pop = state.pop && state.pop.t === "acct" ? null : { t: "acct" };
  },
  editname() {
    state.pop = null;
    state.prompt = {
      title: "Edit display name",
      description: "Shown in the profile footer.",
      placeholder: "Your name",
      action: "editname",
      value: state.profileName || "",
    };
    render();
  },
  search() {
    state.pop = null;
    state.prompt = {
      title: "Search sessions",
      description: "Type part of a title to filter the sidebar. Leave it empty to show all.",
      placeholder: "Session title",
      action: "search",
      value: state.sessionSearch || "",
    };
    render();
  },
  async logout() {
    state.pop = null;
    /* The lock is the server's, so the server is asked to lock. A profile
       with no password cannot be locked, and the backend says so. */
    const locked = await call("/api/profile/lock", { method: "POST" }, "The profile could not be locked.");
    if (!locked) return;
    state.locked = true;
    state.gateError = "";
    render();
  },

  /* ---- the profile ---- */
  password() {
    state.modal = "password";
    render();
  },
  async passwordsave() {
    const next = $("#pwNew")?.value || "";
    const current = $("#pwCurrent")?.value || "";
    if (!next) {
      toast("Give the profile a password.", true);
      return;
    }
    const saved = await call(
      "/api/profile/password/set",
      { method: "POST", body: { password: next, current } },
      "The password could not be set.",
    );
    if (!saved) return;
    state.modal = null;
    if (saved.profile) state.profile = saved.profile;
    toast("The password was set.");
    render();
  },
  async locknow() {
    const locked = await call("/api/profile/lock", { method: "POST" }, "The profile could not be locked.");
    if (!locked) return;
    state.locked = true;
    state.gateError = "";
    state.modal = null;
    render();
  },
  async setAutoLock(minutes) {
    const saved = await call(
      "/api/settings",
      { method: "POST", body: { auto_lock_minutes: minutes } },
      "The time could not be saved.",
    );
    if (!saved) return;
    state.autoLock = minutes;
    toast(minutes ? `XELOXY locks itself after ${minutes} minute(s).` : "XELOXY no longer locks itself.");
    render();
  },
  async switchprofile() {
    await refreshProfiles();
    state.modal = "profiles";
    render();
  },
  async profileswitch(value) {
    const switched = await call(
      "/api/profiles/switch",
      { method: "POST", body: { path: value } },
      "The profile could not be opened.",
    );
    if (!switched) return;
    state.modal = null;
    toast(switched.message || "XELOXY is restarting.");
    render();
  },
  async profilenew() {
    const name = $("#newProfileName")?.value.trim() || "";
    if (!name) {
      toast("Give the new profile a name.", true);
      return;
    }
    const made = await call(
      "/api/profiles/create",
      { method: "POST", body: { name } },
      "The profile could not be made.",
    );
    if (!made) return;
    await refreshProfiles();
    toast(made.message || "The profile was made.");
    render();
  },
  async exportprofile() {
    const answer = await call("/api/profile/export", { method: "POST" }, "The profile could not be exported.");
    if (!answer) return;
    state.profileExport = answer.export || null;
    state.modal = "exportprofile";
    render();
  },
  deleteprofile() {
    state.modal = "deleteprofile";
    render();
  },
  async deleteprofileconfirm() {
    const confirm = $("#deleteConfirm")?.value.trim() || "";
    const answer = await call(
      "/api/profile/delete",
      { method: "POST", body: { confirm } },
      "The profile could not be removed.",
    );
    if (!answer) return;
    state.modal = null;
    toast(answer.message || "The profile is removed the next time XELOXY starts.");
    render();
  },

  /* ---- the in-app prompt ---- */
  async pok() {
    const ask = state.prompt;
    if (!ask) return;
    const name = ($("#pn")?.value ?? ask.value ?? "").trim();
    state.prompt = null;

    if (ask.action === "search") {
      state.sessionSearch = name.toLowerCase();
      render();
      return;
    }

    if (ask.action === "editname") {
      if (!name) {
        render();
        return;
      }
      const saved = await call(
        "/api/profile",
        { method: "POST", body: { name } },
        "The name could not be saved.",
      );
      if (saved) state.profileName = name;
      render();
      return;
    }

    if (ask.action === "workspace") {
      const workspace = state.ws.find((item) => item.key === ask.id);
      if (!workspace || !name) {
        render();
        return;
      }
      workspace.n = name;
      await call("/api/settings/workspaces/rename", { method: "POST", body: { id: workspace.id, name } }, "The workspace could not be renamed.");
      render();
      return;
    }

    if (ask.action === "chat") {
      const workspace = workspaceOf(ask.id);
      const chat = workspace?.chats?.find((item) => item.id === ask.id);
      if (!chat || !name) {
        render();
        return;
      }
      chat.t = name;
      await call(`/api/sessions/${ask.id}`, { method: "PATCH", body: { title: name } }, "The chat could not be renamed.");
      render();
      return;
    }

    if (ask.action === "provider") {
      const id = ask.id;
      if (!id) {
        render();
        return;
      }
      const done = await call("/api/providers/connect", { method: "POST", body: { id, key: name } }, "The provider could not be connected.");
      if (!done) {
        render();
        return;
      }
      /* The backend is the source of truth for connection state. A shared
         credential can connect more than one catalogue entry, so the list is
         read again instead of being guessed here. */
      await loadAll();
      render();
      return;
    }

    if (ask.action === "list") {
      if (ask.id) {
        /* Delete lives on the list menu. An empty rename just closes. */
        const column = state.board.find((item) => item.id === ask.id);
        if (!column || !name) {
          render();
          return;
        }
        column.n = name;
        await call("/api/board/columns/rename", { method: "POST", body: { id: column.id, title: name } }, "The list could not be renamed.");
        await refreshBoard();
        render();
        return;
      }
      if (!name) {
        render();
        return;
      }
      const created = await call("/api/board/columns", { method: "POST", body: { title: name } }, "The list could not be added.");
      if (created) {
        await refreshBoard();
      }
      render();
    }
  },

  /* ---- modals ---- */
  mx() {
    state.modal = null;
    state.prompt = null;
    state.mcpEdit = null;
  },

  /* ---- local disassembler ---- */
  toolsSub(value) {
    state.view = "tools";
    state.mcpSel = 0;
    if (value === "disasm") {
      state.toolsSub = "disasm";
      state.disasm.error = "";
      state.disasm.result = null;
      return;
    }
    state.toolsSub = null;
  },
  disasmSetFolder(value) {
    if (state.disasm.loading) return;
    const folder = disassemblerWorkspaceFolder(state.ws, value);
    state.disasm.folder = folder;
    state.disasm.path = "";
    state.disasm.result = null;
    state.disasm.error = "";
    state.disasm.page = 0;
  },
  disasmSetPath(value) {
    if (state.disasm.loading) return;
    const path = String(value ?? "");
    if (path === state.disasm.path) return;
    state.disasm.path = path;
    state.disasm.result = null;
    state.disasm.error = "";
    state.disasm.page = 0;
  },
  async disasmRun() {
    await executeDisassembly(
      state.disasm,
      (folder, path) =>
        api("/api/disassemble", {
          method: "POST",
          body: { folder, path },
        }),
      () => render(),
    );
    render();
    if (state.view === "tools" && state.toolsSub === "disasm") {
      document.getElementById("disasm-run")?.focus();
    }
  },
  disasmPage(delta) {
    const page = disassemblerPage(
      state.disasm.result,
      state.disasm.page + Number(delta || 0),
      state.disasm.pageSize,
    );
    state.disasm.page = page.page;
  },
  disasmSetPageSize(value) {
    const size = Math.max(1, Math.min(1000, Math.round(Number(value) || 100)));
    state.disasm.pageSize = size;
    state.disasm.page = 0;
  },
  disasmClear() {
    if (state.disasm.loading) return;
    state.disasm.result = null;
    state.disasm.error = "";
    state.disasm.path = "";
    state.disasm.page = 0;
  },

  /* ---- MCP ---- */
  mcpa() {
    state.modal = "mcp";
    state.mcpType = "remote";
    /* A new sheet starts empty. */
    state.mcpDraft = { name: "", url: "" };
  },
  mt(value) {
    state.mcpType = value;
  },
  mo() {
    state.mcpOAuth = state.mcpOAuth ? 0 : 1;
    render();
  },
  /* Read the servers again. */
  async mcprf() {
    const done = await refreshMcp();
    if (done) toast("The server list is up to date.");
  },
  /* Test the server as it is written in the add sheet, before it is added. */
  async mcptest() {
    const draft = state.mcpDraft || { name: "", url: "" };
    const name = draft.name.trim() || "new-server";
    const target = draft.url.trim();
    if (!target) {
      toast("Give the server an address or a command first.", true);
      return;
    }
    const remote = state.mcpType === "remote";
    const body = remote
      ? { name, transport: "http", url: target }
      : {
          name,
          transport: "stdio",
          command: target.split(/\s+/)[0] || target,
          args: target.split(/\s+/).slice(1).filter(Boolean),
        };
    const report = await postWithCommandConfirmation(
      "/api/mcp/servers/test",
      body,
      "The connection could not be tested.",
      "Run it to test the connection?",
    );
    if (!report) return;
    const detail = report.report || {};
    toast(
      detail.ok
        ? "The server answered."
        : `The server did not answer. ${detail.reason || detail.detail || ""}`.trim(),
    );
  },
  async ms() {
    const draft = state.mcpDraft || { name: "", url: "" };
    const name = draft.name.trim() || "new-server";
    const target = draft.url.trim();
    /* The backend takes the transport it knows and the address that goes
       with it. */
    const remote = state.mcpType === "remote";
    const body = remote
      ? { name, transport: "http", url: target }
      : {
          name,
          transport: "stdio",
          command: target.split(/\s+/)[0] || target,
          args: target.split(/\s+/).slice(1).filter(Boolean),
        };

    const created = await postWithCommandConfirmation(
      "/api/mcp/servers",
      body,
      "The server could not be added.",
      "Add it?",
    );
    if (created) {
      /* If the person supplied OAuth client credentials, store them in the
         vault under the server's id. They never go into the registry file. */
      const oauth = state.mcpOAuthDraft || {};
      if (remote && (oauth.clientId?.trim() || oauth.clientSecret?.trim())) {
        await call(
          "/api/mcp/servers/oauth-client",
          {
            method: "POST",
            body: {
              id: created.id || created.name || name,
              client_id: oauth.clientId || "",
              client_secret: oauth.clientSecret || "",
            },
          },
          "The OAuth credentials could not be stored.",
        );
      }
      /* The backend is the source of truth for the servers, so the list is
         read again rather than guessed at. */
      await refreshMcp();
      state.modal = null;
      state.mcpOAuth = 0;
      state.mcpOAuthDraft = { clientId: "", clientSecret: "", scope: "" };
      render();
    }
  },
  mcpd(value) {
    state.mcpSel = value;
  },
  mcpb() {
    state.mcpSel = 0;
  },
  async mcpr(value) {
    const server = state.mcp.find((item) => item.id === value);
    if (!server) return;
    /* Removing a server takes its token with it, so it is confirmed first. */
    state.del = { kind: "mcp", id: value, name: server.n };
    state.modal = "del";
  },
  /* Open the permissions editor for one server. */
  async mcpe(value) {
    const server = state.mcp.find((item) => item.id === value);
    if (!server) return;
    /* The backend owns the list of permissions and the network policies, so
       the editor is built from what it reports. */
    const offered = await api("/api/mcp/permissions").catch(() => null);
    if (offered) state.mcpPerms = offered;
    state.mcpEdit = {
      id: value,
      permissions: [...(server.permissions || [])],
      networkPolicy: server.networkPolicy || "disabled",
      origins: [...(server.allowedOrigins || [])],
      /* The text in the origins field is kept here, so a redraw does not
         throw away what has been typed or pasted into it. */
      originsText: (server.allowedOrigins || []).join("\n"),
    };
    state.modal = "mcpperm";
    render();
  },
  /* Turn one permission on or off. */
  mcpperm(value, target) {
    if (!state.mcpEdit) return;
    const chosen = state.mcpEdit.permissions || [];
    state.mcpEdit.permissions = chosen.includes(value)
      ? chosen.filter((item) => item !== value)
      : [...chosen, value];
  },
  /* Choose how far the server may reach the network. */
  mcpnet(value) {
    if (!state.mcpEdit) return;
    state.mcpEdit.networkPolicy = value;
  },
  /* Keep the new permissions. */
  async mcpsave() {
    const edit = state.mcpEdit;
    if (!edit) return;
    const origins = (edit.originsText ?? (edit.origins || []).join("\n"))
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    const done = await call(
      "/api/mcp/servers/update",
      {
        method: "POST",
        body: {
          id: edit.id,
          permissions: edit.permissions || [],
          network_policy: edit.networkPolicy || "disabled",
          allowed_origins: origins,
        },
      },
      "The permissions could not be saved.",
    );
    if (!done) return;
    state.mcpEdit = null;
    state.modal = null;
    await refreshMcp();
    render();
  },
  /* Start the sign-in and open it in the person's own browser. */
  async mcpsignin(value) {
    let done = null;
    try {
      done = await api(`/api/mcp/servers/${encodeURIComponent(value)}/oauth/signin`, {
        method: "POST",
      });
    } catch (err) {
      /* The backend says why the sign-in could not start, and that reason is
         more useful than a generic failure. */
      toast(err.message || "The sign-in could not be started.", true);
      return;
    }
    if (!done) return;
    toast(done.message || "The sign-in page opened in your browser.");
    /* The person signs in in their own browser, which takes as long as it
       takes. The server is read again until its state changes, so the
       interface shows the result without the person having to press
       anything. */
    const before = state.mcp.find((item) => item.id === value)?.s;
    for (let attempt = 0; attempt < 60; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 2000));
      await refreshMcp();
      const now = state.mcp.find((item) => item.id === value)?.s;
      if (!now || now === before) continue;
      render();
      toast(
        now === "ok"
          ? "The server is connected."
          : "The sign-in did not finish. The server still needs it.",
        now !== "ok",
      );
      return;
    }
    render();
  },
  /* Try the connection again. */
  async mcpretry(value) {
    const server = state.mcp.find((item) => item.id === value);
    if (!server) return;
    const body = server.url
      ? { name: server.n, transport: "http", url: server.url }
      : {
          name: server.n,
          transport: "stdio",
          command: server.command || "",
          args: server.commandArgs || [],
        };
    const report = await call(
      "/api/mcp/servers/test",
      { method: "POST", body },
      "The connection could not be tested.",
    );
    if (!report) return;
    const detail = report.report || {};
    toast(
      detail.ok
        ? `${server.n} answered.`
        : `${server.n} did not answer. ${detail.reason || detail.detail || ""}`.trim(),
    );
    await refreshMcp();
    render();
  },
};
