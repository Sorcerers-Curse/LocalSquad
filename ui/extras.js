"use strict";

// Only local sequence numbers are used for navigating history. Rust maps
// replies to per-conversation message IDs before transmitting them.
const replies = new Map();
function makeAction(glyph, label, action) {
  const button = el("button");
  button.type = "button";
  button.dataset.tip = label;
  icon(button, glyph, tr(label));
  button.onclick = action;
  return button;
}
function markStyle(button, on) {
  button.dataset.tip = on ? "unstar" : "star";
  button.setAttribute("aria-pressed", String(on));
  setTip(button, tr(button.dataset.tip));
  button.closest(".bubble").classList.toggle("saved", on);
}
function decorateMessage(b, m) {
  if (m.quote) {
    const quote = el("button", "quoted");
    quote.append(
      el("small", "", m.quote.mine ? me : peer(active).name),
      el("bdi", "", m.quote.text),
    );
    quote.onclick = () => jumpTo(m.quote.seq);
    b.prepend(quote);
  }
  const actions = el("div", "actions");
  const mark = makeAction("bookmarkIcon", "star", () => {
    send("bookmark", {
      peer: active,
      seq: m.seq,
      on: mark.getAttribute("aria-pressed") !== "true",
    });
  });
  mark.classList.add("mark");
  const reply = makeAction("replyIcon", "reply", () => {
    if ($("draft").disabled) return toast(tr("err.verify"));
    replies.set(active, m);
    renderReply();
    $("draft").focus();
  });
  const copy = makeAction("copyIcon", "copy", async () => {
    try {
      await navigator.clipboard.writeText(m.text);
      toast(tr("copied"), 1300);
    } catch {
      toast(tr("err.generic"));
    }
  });
  actions.append(reply, mark, copy);
  b.append(actions);
  markStyle(mark, m.starred);
}
function renderReply() {
  const m = replies.get(active);
  $("replyBar").hidden = !m;
  if (!m) return;
  $("replyName").textContent = m.mine ? me : peer(active)?.name || "";
  $("replyText").textContent = m.text;
}
$("cancelReply").onclick = () => {
  replies.delete(active);
  renderReply();
  $("draft").focus();
};
function focusMessage(seq) {
  const b = $("messages").querySelector('[data-seq="' + seq + '"]');
  if (!b) return;
  b.scrollIntoView({ block: "center" });
  b.classList.add("focused");
  setTimeout(() => b.classList.remove("focused"), 1900);
}
function jumpTo(seq) {
  if ($("finder").open) $("finder").close();
  if ($("messages").querySelector('[data-seq="' + seq + '"]'))
    focusMessage(seq);
  else send("around", { peer: active, seq });
}
function goLatest() {
  $("latest").hidden = true;
  $("latest").classList.remove("unread");
  send("history", { peer: active });
  markRead();
}
$("latest").onclick = goLatest;
let debounce,
  queryId = 0;
function searchChat(before) {
  if (!$("finder").open) return;
  clearTimeout(debounce);
  const request = ++queryId;
  if (!before) $("hits").replaceChildren();
  $("nextHits").hidden = true;
  $("hits").setAttribute("aria-busy", "true");
  send("search", {
    peer: active,
    text: $("query").value,
    starred: $("onlySaved").checked,
    before,
    request,
  });
}
function renderResults(v) {
  if (v.peer !== active || v.request !== queryId || !$("finder").open) return;
  const root = $("hits");
  root.removeAttribute("aria-busy");
  if (v.failed) {
    root.append(el("p", "", tr("err.generic")));
    return;
  }
  const results = v.hits.slice(0, 30);
  for (const m of results) {
    const b = el("button", "hit");
    const stamp = new Date(m.time);
    b.append(
      el(
        "small",
        "",
        (m.starred ? "★ " : "") +
          (m.mine ? me : peer(active).name) +
          " · " +
          dayLabel(stamp) +
          " · " +
          clockLabel(stamp),
      ),
    );
    const query = $("query").value.trim();
    const pos = query ? m.text.toLowerCase().indexOf(query.toLowerCase()) : -1;
    const body = el("bdi");
    if (pos >= 0) {
      body.append(
        (pos > 38 ? "…" : "") + m.text.slice(Math.max(0, pos - 38), pos),
        el("mark", "", m.text.slice(pos, pos + query.length)),
        m.text.slice(pos + query.length, pos + query.length + 120),
      );
    } else body.textContent = m.text.slice(0, 180);
    b.append(body);
    b.onclick = () => jumpTo(m.seq);
    root.append(b);
  }
  if (!root.childElementCount) root.append(el("p", "", tr("nothing")));
  $("nextHits").hidden = v.hits.length <= 30;
  $("nextHits").onclick = () => searchChat(results.at(-1)?.seq);
}
function findInChat(only) {
  if (!active) return;
  $("onlySaved").checked = only;
  $("query").value = "";
  $("finder").showModal();
  $("query").focus();
  searchChat();
}
$("findChat").onclick = () => findInChat(false);
$("bookmarks").onclick = () => findInChat(true);
$("onlySaved").onchange = () => searchChat();
$("query").oninput = () => {
  clearTimeout(debounce);
  ++queryId;
  $("nextHits").hidden = true;
  $("hits").replaceChildren();
  debounce = setTimeout(() => searchChat(), 200);
};
$("finder").onclose = () => {
  clearTimeout(debounce);
  ++queryId;
  send("search", { cancel: true });
  $("hits").replaceChildren();
  $("query").value = "";
};

// Quiet mode only changes local notifications and new incoming requests.
function quietOn() {
  return localStorage.quiet === "on";
}
function pttOn() {
  return localStorage.ptt === "on";
}
function updateQuiet() {
  const on = quietOn();
  $("quiet").setAttribute("aria-pressed", String(on));
  setTip($("quiet"), tr(on ? "dndOff" : "dnd"));
}
$("quiet").onclick = () => {
  localStorage.quiet = quietOn() ? "off" : "on";
  updateQuiet();
  if (quietOn() && call?.phase === "incoming") hangup();
  if (quietOn() && transfer?.stage === "incomingFile") stopTransfer(true);
  toast(tr(quietOn() ? "dndActive" : "online"), 2500);
};
function syncPtt(c, pressed) {
  if (!c?.ptt || c !== call) return;
  const track = c.stream?.getAudioTracks()[0];
  if (!track) return;
  track.enabled = pressed;
  $("mute").classList.toggle("selected", !pressed);
  $("mute").classList.toggle("hold", pressed);
  icon($("mute"), pressed ? "mic" : "muted", tr("ptt"));
}
$("mute").onpointerdown = (e) => {
  if (!call?.ptt || e.button !== 0) return;
  $("mute").setPointerCapture(e.pointerId);
  syncPtt(call, true);
};
for (const event of ["pointerup", "pointercancel", "lostpointercapture"])
  $("mute").addEventListener(event, () => syncPtt(call, false));
window.addEventListener("keydown", (e) => {
  if (
    e.ctrlKey &&
    e.code === "KeyF" &&
    active &&
    !document.querySelector("dialog[open]")
  ) {
    e.preventDefault();
    findInChat(false);
  }
  if (
    e.ctrlKey &&
    e.code === "Space" &&
    call?.ptt &&
    !document.querySelector("dialog[open]") &&
    !e.isComposing
  ) {
    e.preventDefault();
    if (!e.repeat) syncPtt(call, true);
  }
  if (
    e.code === "Escape" &&
    !document.querySelector("dialog[open]") &&
    replies.has(active)
  )
    $("cancelReply").click();
});
window.addEventListener("keyup", (e) => {
  if (["Space", "ControlLeft", "ControlRight"].includes(e.code))
    syncPtt(call, false);
});
window.addEventListener("blur", () => syncPtt(call, false));
document.addEventListener("visibilitychange", () => {
  if (document.hidden) syncPtt(call, false);
});

// File offers carry metadata only. File bytes flow exclusively over the
// existing authenticated Noise connection after explicit acceptance.
const LIMIT = 64 * 1024 * 1024,
  CHUNK = 24576,
  WINDOW = 4;
let transfer = null;
function refreshExtras() {
  updateQuiet();
  renderReply();
  if (transfer) renderTransfer(transfer);
}
function refreshAttach(p) {
  const button = $("attach");
  button.disabled = !ready(p) || !!transfer;
  setTip(button, tr(ready(p) && !p.files ? "upgrade" : "attach"));
}
function safeName(raw) {
  let name = String(raw)
    .split(/[\\/]/)
    .pop()
    .replace(/[\x00-\x1f\x7f-\x9f<>:"|?*\u202a-\u202e\u2066-\u2069]/g, "_")
    .trim()
    .replace(/[. ]+$/g, "");
  if (
    !name ||
    name.length > 200 ||
    /^(con|prn|aux|nul|com[0-9]|lpt[0-9])([. ]|$)/i.test(name)
  )
    return "";
  return name;
}
function sizeText(n) {
  const unit = n >= 1048576 ? "MiB" : n >= 1024 ? "KiB" : "B";
  const size = n >= 1048576 ? n / 1048576 : n >= 1024 ? n / 1024 : n;
  return (
    new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(size) +
    " " +
    unit
  );
}
async function digest(bytes) {
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(hash), (n) =>
    n.toString(16).padStart(2, "0"),
  ).join("");
}
function fileTx(f, op, more = {}) {
  if (!ready(peer(f.peer)) || ws.readyState !== 1) return false;
  return send("signal", {
    peer: f.peer,
    data: { kind: "file-v1", id: f.id, op, ...more },
  });
}
function stage(f, state) {
  if (transfer !== f) return;
  f.stage = state;
  renderTransfer(f);
}
function renderTransfer(f) {
  $("transfer").hidden = false;
  $("fileStatus").textContent = f.person + " · " + tr(f.stage);
  $("fileName").textContent = f.name;
  $("fileName").title = f.name;
  $("fileYes").hidden = !["incomingFile", "verified"].includes(f.stage);
  $("fileYes").textContent = tr(
    f.stage === "verified" ? "saveFile" : "acceptFile",
  );
  setTip(
    $("fileNo"),
    tr(
      f.stage === "incomingFile"
        ? "decline"
        : f.stage === "verified"
          ? "close"
          : "cancel",
    ),
  );
  $("fileProgress").hidden = !["sending", "receiving"].includes(f.stage);
  progress(f);
  if (active) refreshAttach(peer(active));
}
function progress(f) {
  const ratio = f.size ? f.done / f.size : 0;
  $("fileProgress").value = ratio;
  $("fileSize").textContent =
    sizeText(f.size) +
    ($("fileProgress").hidden ? "" : " · " + Math.floor(100 * ratio) + "%");
}
function stopTransfer(notify = true, key) {
  const f = transfer;
  if (!f) return;
  if (notify && !["verified", "preparing"].includes(f.stage))
    fileTx(f, "cancel");
  clearInterval(f.timer);
  clearTimeout(f.pump);
  transfer = null;
  f.bytes = null;
  $("transfer").hidden = true;
  if (active) refreshAttach(peer(active));
  if (key) toast(tr(key));
}
function checkTransfer() {
  if (transfer && transfer.stage !== "verified" && !ready(peer(transfer.peer)))
    stopTransfer(false, "lost");
}
function begin(f, state) {
  transfer = f;
  f.done = 0;
  f.last = Date.now();
  f.person = peer(f.peer).name;
  f.timer = setInterval(() => {
    if (transfer === f && f.stage !== "verified" && Date.now() - f.last > 90000)
      stopTransfer(true, "timeout");
  }, 2000);
  stage(f, state);
}
async function offerFile(file, id) {
  if (!file || transfer || !ready(peer(id))) return;
  if (!peer(id).files) return toast(tr("upgrade"));
  if (file.size > LIMIT || file.size === 0) return toast(tr("tooLarge"));
  const name = safeName(file.name);
  if (!name) return toast(tr("err.generic"));
  const f = {
    id: crypto.randomUUID(),
    peer: id,
    name,
    size: file.size,
    sending: true,
    sent: 0,
  };
  begin(f, "preparing");
  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (transfer !== f) return;
    f.hash = await digest(bytes);
    if (transfer !== f) return;
    f.bytes = bytes;
    f.last = Date.now();
    if (!fileTx(f, "offer", { name, size: f.size, hash: f.hash }))
      return stopTransfer(false, "lost");
    stage(f, "pendingFile");
  } catch {
    if (transfer === f) stopTransfer(true, "err.generic");
  }
}
$("attach").onclick = () => {
  if (!peer(active)?.files) return toast(tr("upgrade"));
  $("filePicker").click();
};
$("filePicker").onchange = () => {
  const file = $("filePicker").files[0];
  $("filePicker").value = "";
  offerFile(file, active);
};
window.addEventListener("dragover", (e) => {
  if (e.dataTransfer.types.includes("Files")) {
    e.preventDefault();
    e.dataTransfer.dropEffect =
      active && !$("attach").disabled && $("chat").contains(e.target)
        ? "copy"
        : "none";
  }
});
window.addEventListener("drop", (e) => {
  if (!e.dataTransfer.types.includes("Files")) return;
  e.preventDefault();
  if (
    !active ||
    !$("chat").contains(e.target) ||
    $("attach").disabled ||
    document.querySelector("dialog[open]")
  )
    return;
  offerFile(e.dataTransfer.files[0], active);
});
$("fileNo").onclick = () => stopTransfer(true);
$("fileYes").onclick = () => {
  const f = transfer;
  if (!f) return;
  if (f.stage === "incomingFile") {
    try {
      f.bytes = new Uint8Array(f.size);
    } catch {
      return stopTransfer(true, "err.generic");
    }
    f.last = Date.now();
    stage(f, "receiving");
    fileTx(f, "accept");
  } else if (f.stage === "verified") {
    const url = URL.createObjectURL(
      new Blob([f.bytes], { type: "application/octet-stream" }),
    );
    const a = el("a");
    a.download = f.name;
    a.href = url;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
    stopTransfer(false);
  }
};
// Limit both outstanding data and the packet rate so the chat, voice frames
// and heartbeat can share the same socket, even on a very fast LAN.
function pump(f) {
  if (transfer !== f || f.stage !== "sending" || f.sent >= f.size || f.pump)
    return;
  if (f.sent - f.done >= WINDOW * CHUNK) return;
  f.pump = setTimeout(() => {
    f.pump = null;
    if (transfer !== f || f.stage !== "sending") return;
    if (ws.bufferedAmount > 131072) return pump(f);
    const part = f.bytes.subarray(f.sent, f.sent + CHUNK);
    if (
      !fileTx(f, "chunk", {
        offset: f.sent,
        body: btoa(String.fromCharCode(...part)),
      })
    )
      return stopTransfer(false, "lost");
    f.sent += part.length;
    pump(f);
  }, 6);
}
async function fileEvent(id, d) {
  const from = peer(id);
  if (
    !ready(from) ||
    !from.files ||
    typeof d.id !== "string" ||
    !/^[a-f0-9-]{36}$/.test(d.id)
  )
    return;
  let f = transfer;
  if (d.op === "offer") {
    if (
      typeof d.name !== "string" ||
      !safeName(d.name) ||
      !Number.isSafeInteger(d.size) ||
      d.size < 1 ||
      d.size > LIMIT ||
      typeof d.hash !== "string" ||
      !/^[a-f0-9]{64}$/.test(d.hash)
    )
      return;
    if (f || quietOn()) {
      fileTx({ peer: id, id: d.id }, "busy");
      return;
    }
    begin(
      {
        id: d.id,
        peer: id,
        sending: false,
        name: safeName(d.name),
        size: d.size,
        hash: d.hash,
      },
      "incomingFile",
    );
    tone([520, 770]);
    return;
  }
  if (!f || f.id !== d.id || f.peer !== id || f.stage === "verified") return;
  if (d.op === "cancel" || d.op === "busy")
    return stopTransfer(false, d.op === "busy" ? "busy" : "cancelled");
  if (d.op === "accept" && f.stage === "pendingFile") {
    f.last = Date.now();
    stage(f, "sending");
    pump(f);
    return;
  }
  if (d.op === "ack" && f.stage === "sending") {
    if (
      !Number.isSafeInteger(d.offset) ||
      d.offset <= f.done ||
      d.offset > f.sent
    )
      return;
    f.last = Date.now();
    f.done = d.offset;
    progress(f);
    pump(f);
    return;
  }
  if (
    d.op === "complete" &&
    f.stage === "sending" &&
    f.sent === f.size &&
    d.hash === f.hash
  ) {
    stopTransfer(false, "sentFile");
    return;
  }
  if (d.op !== "chunk" || f.stage !== "receiving") return;
  try {
    const n = Math.min(CHUNK, f.size - f.done);
    if (
      d.offset !== f.done ||
      typeof d.body !== "string" ||
      d.body.length !== 4 * Math.ceil(n / 3)
    )
      throw Error();
    const binary = atob(d.body);
    if (binary.length !== n) throw Error();
    for (let i = 0; i < n; i++) f.bytes[f.done + i] = binary.charCodeAt(i);
    f.done += n;
    f.last = Date.now();
    progress(f);
    if (f.done < f.size) {
      fileTx(f, "ack", { offset: f.done });
      return;
    }
    stage(f, "checking");
    const actual = await digest(f.bytes);
    if (f !== transfer) return;
    if (actual !== f.hash) throw Error();
    fileTx(f, "complete", { hash: actual });
    stage(f, "verified");
  } catch {
    if (f === transfer) stopTransfer(true, "corrupt");
  }
}
