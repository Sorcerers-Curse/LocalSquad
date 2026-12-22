"use strict";
let context = null;
function unlock() {
  if (!context) context = new AudioContext();
  if (context.state === "suspended") context.resume().catch(() => {});
}
document.addEventListener("pointerdown", unlock);
document.addEventListener("keydown", (e) => {
  unlock();
  if (e.ctrlKey && e.code === "KeyM" && call?.stream) {
    e.preventDefault();
    $("mute").click();
  }
});
function tone(notes) {
  if (quietOn() || localStorage.sound === "off") return;
  unlock();
  const t = context.currentTime;
  notes.forEach((f, i) => {
    const at = t + i * 0.16,
      o = context.createOscillator(),
      g = context.createGain();
    o.frequency.value = f;
    g.gain.setValueAtTime(0, at);
    g.gain.linearRampToValueAtTime(0.085, at + 0.025);
    g.gain.exponentialRampToValueAtTime(0.0001, at + 0.32);
    o.connect(g).connect(context.destination);
    o.start(at);
    o.stop(at + 0.34);
  });
}
function tx(c, kind, payload = null) {
  send("signal", { peer: c.peer, data: { id: c.id, kind, payload } });
}
function callStatus(state) {
  return {
    incoming: tr("incoming"),
    outgoing: tr("outgoing"),
    starting: tr("connecting"),
    lost: tr("reconnecting"),
    live: tr("live") + " · DTLS-SRTP",
  }[state];
}
function phase(c, state) {
  if (c !== call) return;
  c.phase = state;
  updateCallLabels(c);
  $("call").hidden = false;
  const p = peer(c.peer);
  $("callAvatar").replaceChildren(avatar(p));
  $("callTitle").textContent = p.name;
  $("answer").hidden = state !== "incoming";
  $("tools").hidden = !c.stream;
  $("share").disabled = state !== "live" || !c.videoSender;
  $("meters").hidden = !c.stream;
  $("phase").textContent = callStatus(state);
  if (!["incoming", "outgoing"].includes(state)) clearInterval(c.ring);
  renderChat();
  renderPeople();
}
function startCall(id, incoming = null) {
  if (call || !ready(peer(id))) return;
  const c = (call = {
    id: incoming || crypto.randomUUID(),
    peer: id,
    caller: !incoming,
    queue: [],
    chain: Promise.resolve(),
  });
  phase(c, incoming ? "incoming" : "outgoing");
  c.timeout = setTimeout(() => {
    if (c === call) hangup(true, incoming ? tr("missed") : tr("noAnswer"));
  }, 45000);
  const ring = () => tone(incoming ? [523, 659, 784, 659] : [440, 440]);
  ring();
  c.ring = setInterval(ring, 3200);
  if (!incoming) tx(c, "ring");
}
function hangup(notify = true, why = "") {
  const c = call;
  if (!c) return;
  call = null;
  if (notify && ready(peer(c.peer)) && ws.readyState === 1) tx(c, "end");
  clearInterval(c.ring);
  clearTimeout(c.timeout);
  clearTimeout(c.lost);
  clearInterval(c.stats);
  clearInterval(c.meter);
  c.stream?.getTracks().forEach((t) => t.stop());
  c.display?.getTracks().forEach((t) => t.stop());
  clearTimeout(c.fallbackTimer);
  if (c.bridge) {
    c.bridge.port.onmessage = null;
    c.bridge.disconnect();
  }
  c.micInput?.disconnect();
  c.bridgeContext?.close();
  c.source?.disconnect();
  c.pc?.close();
  $("audio").srcObject = null;
  $("video").srcObject = null;
  $("video").hidden = true;
  $("play").hidden = true;
  $("call").hidden = true;
  $("level").style.width = "0%";
  $("share").classList.remove("selected");
  setTip($("share"), tr("share"));
  $("mute").classList.remove("selected", "hold");
  icon($("mute"), "mic", tr("mute"));
  renderChat();
  renderPeople();
  if (why) toast(why);
}
function failure(c, e) {
  if (c !== call) return;
  const reasons = {
    NotAllowedError: tr("err.micAccess"),
    NotFoundError: tr("err.micMissing"),
    NotReadableError: tr("err.micBusy"),
  };
  hangup(true, reasons[e.name] || tr("err.call"));
}
function enqueue(c, task) {
  c.chain = c.chain
    .then(() => {
      if (c === call) return task();
    })
    .catch((e) => failure(c, e));
}
async function prepare(c) {
  const opts = {
    echoCancellation: true,
    noiseSuppression: localStorage.noise !== "off",
    autoGainControl: true,
    channelCount: 1,
    sampleRate: 48000,
  };
  if (localStorage.device) opts.deviceId = { ideal: localStorage.device };
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: opts,
    video: false,
  });
  if (c !== call) {
    stream.getTracks().forEach((t) => t.stop());
    return;
  }
  c.stream = stream;
  phase(c, "starting");
  const pc = (c.pc = new RTCPeerConnection({
    iceServers: [],
    bundlePolicy: "max-bundle",
  }));
  const track = stream.getAudioTracks()[0];
  c.ptt = pttOn();
  if (c.ptt) {
    track.enabled = false;
    syncPtt(c, false);
  }
  track.onended = () => {
    if (c === call) hangup(true, tr("err.micLost"));
  };
  pc.addTrack(track, stream);
  unlock();
  const analyser = context.createAnalyser();
  analyser.fftSize = 512;
  c.source = context.createMediaStreamSource(stream);
  c.source.connect(analyser);
  const samples = new Uint8Array(analyser.fftSize);
  c.meter = setInterval(() => {
    analyser.getByteTimeDomainData(samples);
    let total = 0;
    for (let x of samples) total += (x - 128) ** 2;
    $("level").style.width =
      Math.min(100, Math.sqrt(total / samples.length) * 3) + "%";
  }, 80);
  pc.onicecandidate = (e) => {
    if (c === call && localCandidate(e.candidate))
      tx(c, "ice", e.candidate.toJSON());
  };
  pc.ontrack = ({ track }) => {
    if (c !== call) return;
    const player = $(track.kind);
    player.srcObject = new MediaStream([track]);
    if (track.kind === "audio")
      player.play().catch(() => {
        if (c === call) $("play").hidden = false;
      });
    else {
      track.onunmute = () => {
        if (c === call && c.viewing) player.hidden = false;
      };
    }
  };
  pc.onconnectionstatechange = () => {
    if (c !== call || c.fallback) return;
    if (pc.connectionState === "connected") {
      clearTimeout(c.fallbackTimer);
      clearTimeout(c.timeout);
      clearTimeout(c.lost);
      phase(c, "live");
      if (!c.started) {
        c.started = Date.now();
        c.stats = setInterval(() => metrics(c), 1000);
        metrics(c);
      }
    } else if (pc.connectionState === "failed") {
      enqueue(c, () => fallback(c, true));
    } else if (pc.connectionState === "disconnected") {
      phase(c, "lost");
      clearTimeout(c.lost);
      c.lost = setTimeout(() => {
        if (c === call) enqueue(c, () => fallback(c, true));
      }, 12000);
    }
  };
  if (c.caller) {
    c.videoSender = pc.addTransceiver("video", {
      direction: "sendrecv",
    }).sender;
    await pc.setLocalDescription(await pc.createOffer());
    if (c === call) {
      tx(c, "offer", description(pc.localDescription));
      armFallback(c);
    }
  } else tx(c, "accept");
}
async function metrics(c) {
  if (c !== call || c.phase !== "live") return;
  const seconds = Math.floor((Date.now() - c.started) / 1000);
  const elapsed = [Math.floor(seconds / 60), seconds % 60]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
  if (c.fallback) {
    $("phase").textContent = elapsed + " · " + tr("fallback") + " · Noise";
    return;
  }
  let ping = "";
  try {
    (await c.pc.getStats()).forEach((s) => {
      if (
        s.type === "candidate-pair" &&
        s.nominated &&
        s.state === "succeeded" &&
        s.currentRoundTripTime != null
      )
        ping =
          " · " + Math.round(s.currentRoundTripTime * 1000) + " " + tr("ms");
    });
  } catch {}
  if (c === call && !c.fallback && c.phase === "live")
    $("phase").textContent = elapsed + ping + " · DTLS-SRTP";
}
// The peer is already authenticated on a private IPv4 link. Use only its
// on-link address or a browser-generated local mDNS hostname for ICE.
function localCandidate(candidate, expected) {
  if (!candidate || candidate.type !== "host" || !candidate.address)
    return false;
  const a = candidate.address;
  if (/^[a-z0-9-]+\.local\.?$/i.test(a)) return true;
  if (expected) return a === expected;
  return /^(10\.|172\.(1[6-9]|2[0-9]|3[01])\.|192\.168\.|169\.254\.)/.test(a);
}
function description(d) {
  // Candidates are exchanged separately, so none can bypass the host filter.
  return {
    type: d.type,
    sdp: d.sdp.replace(/^a=(?:candidate:.*|end-of-candidates)\r?\n/gim, ""),
  };
}
function signal(id, data) {
  if (
    !ready(peer(id)) ||
    !data ||
    typeof data.id !== "string" ||
    !/^[a-f0-9-]{36}$/.test(data.id)
  )
    return;
  const { kind, payload } = data;
  if (kind === "ring") {
    if (quietOn() || call || document.querySelector("dialog[open]")) {
      tx({ id: data.id, peer: id }, "busy");
      return;
    }
    startCall(id, data.id);
    return;
  }
  const c = call;
  if (!c || id !== c.peer || data.id !== c.id) return;
  if (kind === "end" || kind === "busy") {
    hangup(false, kind === "busy" ? tr("busy") : tr("ended"));
    return;
  }
  if (kind === "accept" && c.caller && c.phase === "outgoing") {
    phase(c, "starting");
    enqueue(c, () => prepare(c));
    return;
  }
  if (["incoming", "outgoing"].includes(c.phase)) return;
  if (kind === "pcm") {
    receiveFrame(c, payload);
    return;
  }
  if (kind === "fallback") {
    enqueue(c, () => fallback(c, false));
    return;
  }
  if (c.fallback) return;
  enqueue(c, async () => {
    const pc = c.pc;
    if (!pc || c.fallback) return;
    if (kind === "ice") {
      if (typeof payload?.candidate !== "string") return;
      try {
        if (!localCandidate(new RTCIceCandidate(payload), peer(id)?.ip)) return;
      } catch {
        return;
      }
      if (pc.remoteDescription) await pc.addIceCandidate(payload);
      else if (c.queue.length < 64) c.queue.push(payload);
    } else if (
      kind === (c.caller ? "answer" : "offer") &&
      !pc.remoteDescription &&
      payload?.type === kind
    ) {
      await pc.setRemoteDescription(description(payload));
      for (const candidate of c.queue) await pc.addIceCandidate(candidate);
      c.queue = [];
      if (!c.caller) {
        const video = pc
          .getTransceivers()
          .find((t) => t.receiver.track.kind === "video");
        if (video) {
          video.direction = "sendrecv";
          c.videoSender = video.sender;
        }
        await pc.setLocalDescription(await pc.createAnswer());
        if (c === call) {
          tx(c, "answer", description(pc.localDescription));
          armFallback(c);
        }
      }
    } else if (kind === "display" && c === call) {
      c.viewing = payload === true;
      $("video").hidden = !c.viewing;
      if (c.viewing)
        $("video")
          .play()
          .catch(() => {});
    }
  });
}
$("dial").onclick = () => startCall(active);
$("answer").onclick = () => {
  const c = call;
  if (!c || c.phase !== "incoming") return;
  choose(c.peer);
  phase(c, "starting");
  enqueue(c, () => prepare(c));
};
$("end").onclick = () => hangup();
$("volume").oninput = (e) => {
  $("audio").volume = e.target.value / 100;
  if (call?.gain) call.gain.gain.value = e.target.value / 100;
};
$("play").onclick = async () => {
  await $("audio").play();
  $("play").hidden = true;
};
$("mute").onclick = () => {
  if (call?.ptt) return;
  const t = call?.stream?.getAudioTracks()[0];
  if (!t) return;
  t.enabled = !t.enabled;
  $("mute").classList.toggle("selected", !t.enabled);
  icon(
    $("mute"),
    t.enabled ? "mic" : "muted",
    t.enabled ? tr("mute") : tr("unmute"),
  );
};
async function stopScreen(c) {
  if (c !== call || !c.display) return;
  c.display.getTracks().forEach((t) => t.stop());
  c.display = null;
  $("share").classList.remove("selected");
  setTip($("share"), tr("share"));
  tx(c, "display", false);
  await c.videoSender.replaceTrack(null).catch(() => {});
}
$("share").onclick = async () => {
  const c = call;
  if (!c?.videoSender || c.phase !== "live") return;
  if (c.display) return stopScreen(c);
  $("share").disabled = true;
  try {
    const display = await navigator.mediaDevices.getDisplayMedia({
      video: { frameRate: { ideal: 20, max: 30 }, width: { ideal: 1920 } },
      audio: false,
    });
    if (c !== call || c.fallback) {
      display.getTracks().forEach((t) => t.stop());
      return;
    }
    c.display = display;
    const track = display.getVideoTracks()[0];
    track.contentHint = "detail";
    track.onended = () => stopScreen(c);
    await c.videoSender.replaceTrack(track);
    if (c !== call || !c.display || c.fallback) return;
    tx(c, "display", true);
    $("share").classList.add("selected");
    setTip($("share"), tr("stopShare"));
  } catch (e) {
    if (c === call) {
      await stopScreen(c);
      if (e.name !== "NotAllowedError") toast(tr("err.share"));
    }
  } finally {
    if (c === call && !c.fallback) $("share").disabled = false;
  }
};
window.addEventListener("pagehide", () => {
  hangup();
  ws.close();
});

// Some LANs allow the chat socket but block direct UDP audio. In that case
// the same authenticated session carries short uncompressed audio frames.
function armFallback(c) {
  clearTimeout(c.fallbackTimer);
  c.fallbackTimer = setTimeout(() => {
    if (c === call && c.stream && c.phase !== "live" && !c.fallback)
      enqueue(c, () => fallback(c, true));
  }, 7200);
}
async function fallback(c, announce) {
  if (c !== call || c.fallback || !c.stream) return;
  c.fallback = true;
  clearTimeout(c.fallbackTimer);
  clearTimeout(c.lost);
  if (announce) tx(c, "fallback");
  c.pc.onconnectionstatechange = null;
  await stopScreen(c);
  c.pc.close();
  c.videoSender = null;
  c.viewing = false;
  $("video").hidden = true;
  $("video").srcObject = null;
  $("audio").srcObject = null;
  $("play").hidden = true;
  const audio = (c.bridgeContext = new AudioContext({
    sampleRate: 48000,
    latencyHint: "interactive",
  }));
  await audio.audioWorklet.addModule("/pcm.js");
  if (c !== call) return;
  const node = (c.bridge = new AudioWorkletNode(audio, "pcm-bridge", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [1],
  }));
  const gain = (c.gain = audio.createGain());
  gain.gain.value = $("volume").value / 100;
  c.micInput = audio.createMediaStreamSource(c.stream);
  c.micInput.connect(node).connect(gain).connect(audio.destination);
  c.frames = 0;
  c.lastAudio = Date.now();
  node.port.onmessage = ({ data }) => {
    if (
      c !== call ||
      !c.bridge ||
      ws.readyState !== 1 ||
      ws.bufferedAmount > 32000
    )
      return;
    const bytes = new Uint8Array(data.buffer);
    tx(c, "pcm", btoa(String.fromCharCode(...bytes)));
  };
  await audio.resume();
  if (c !== call) return;
  clearTimeout(c.timeout);
  clearInterval(c.stats);
  c.started = c.started || Date.now();
  phase(c, "live");
  metrics(c);
  c.stats = setInterval(() => {
    if (c !== call) return;
    if (Date.now() - c.lastAudio > 12000) {
      hangup(true, tr("err.audio"));
      return;
    }
    metrics(c);
  }, 1000);
}
function receiveFrame(c, payload) {
  if (!c.bridge || typeof payload !== "string" || payload.length !== 2560)
    return;
  try {
    const raw = atob(payload);
    if (raw.length !== 1920) return;
    const bytes = new Uint8Array(1920);
    for (let i = 0; i < 1920; i++) bytes[i] = raw.charCodeAt(i);
    c.bridge.port.postMessage(new Int16Array(bytes.buffer), [bytes.buffer]);
    c.frames++;
    c.lastAudio = Date.now();
  } catch {}
}
