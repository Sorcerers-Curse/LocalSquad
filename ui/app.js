"use strict";
const $ = (id) => document.getElementById(id);
function el(tag, cls = "", text = "") {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}
function icon(b, key, title) {
  b.querySelector("svg")?.remove();
  const ns = "http://www.w3.org/2000/svg",
    s = document.createElementNS(ns, "svg"),
    u = document.createElementNS(ns, "use");
  u.setAttribute("href", "#" + key);
  s.append(u);
  b.prepend(s);
  if (title) b.title = title;
  if (b.title) b.setAttribute("aria-label", b.title);
}
document
  .querySelectorAll("[data-icon]")
  .forEach((b) =>
    icon(
      b,
      b.dataset.icon,
      b.hasAttribute("data-close") ? tr("close") : b.title,
    ),
  );
document
  .querySelectorAll("[data-close]")
  .forEach((b) => (b.onclick = () => b.closest("dialog").close()));
function wave(canvas) {
  const w = canvas.clientWidth,
    h = canvas.clientHeight;
  if (!w || !h) return;
  const d = devicePixelRatio;
  canvas.width = w * d;
  canvas.height = h * d;
  const ctx = canvas.getContext("2d");
  ctx.scale(d, d);
  const grad = ctx.createLinearGradient(0, 0, w, 0);
  ["#6797ec00", "#8caff2", "#74dac1", "#7ce0c4", "#7ce0c400"].forEach((s, i) =>
    grad.addColorStop(i / 4, s),
  );
  ctx.strokeStyle = grad;
  for (let j = 0; j < 29; j++) {
    const t = (j - 14) / 14;
    ctx.beginPath();
    for (let x = 0; x <= w; x++) {
      const k = x / w - 0.5,
        g = Math.exp(-18 * k * k);
      const v =
        0.31 * Math.sin(16 * k + 1.6 * t) + 0.13 * Math.sin(29 * k - 1.6 * t);
      const y = h * (0.51 + g * (v + t * 0.1) + 0.055 * t);
      ctx.lineTo(x, y);
    }
    ctx.globalAlpha = 0.22 + 0.52 * (1 - Math.abs(t));
    ctx.lineWidth = 1;
    ctx.stroke();
  }
}
document
  .querySelectorAll("canvas")
  .forEach((c) => new ResizeObserver(() => wave(c)).observe(c));
let call = null;
let list = [],
  me = "",
  active = "",
  drafts = new Map(),
  typingAt = 0,
  toastTimer,
  typingTimer;
const peer = (id) => list.find((p) => p.id === id),
  ready = (p) => p?.trusted && p.online && p.remote;
function avatar(p, online = false) {
  const name = p.name
    .trim()
    .split(/\s+/u)
    .slice(0, 2)
    .map((s) => Array.from(s)[0])
    .join("")
    .toUpperCase();
  const a = el("span", "av" + (online ? " online" : ""), name);
  a.style.setProperty(
    "--h",
    [198, 160, 262, 34, 214, 348, 177, 283][parseInt(p.id.slice(0, 2), 16) % 8],
  );
  return a;
}
function toast(text, ms = 3800) {
  const t = $("toast");
  clearTimeout(toastTimer);
  t.textContent = text;
  t.hidden = false;
  (document.querySelector("dialog[open]") || document.body).append(t);
  toastTimer = setTimeout(() => (t.hidden = true), ms);
}
const token = location.hash.slice(1) || sessionStorage.localSquad;
sessionStorage.localSquad = token;
history.replaceState(null, "", "/");
const ws = new WebSocket("ws://" + location.host + "/ws");
ws.onopen = () => ws.send(token);
function send(type, props = {}) {
  if (ws.readyState !== 1) {
    toast(tr("err.window"));
    return false;
  }
  ws.send(JSON.stringify({ type, ...props }));
  return true;
}
window.addEventListener("hashchange", () => {
  if (location.hash.length === 65) location.reload();
});
ws.onclose = () => {
  document.body.classList.remove("loading");
  stopTransfer(false);
  hangup(false);
  toast(tr("err.window"), 86400000);
};
function renderPeople() {
  const q = $("filter").value.toLocaleLowerCase(locale).trim(),
    root = $("people");
  root.replaceChildren();
  $("count").textContent =
    list.filter((p) => p.online).length + " / " + list.length;
  for (const p of list
    .filter((p) => p.name.toLocaleLowerCase(locale).includes(q))
    .sort((a, b) => Number(!!b.online) - Number(!!a.online))) {
    const btn = el("button", p.id === active ? "active" : "");
    btn.title = p.name + " · " + (p.ip || tr("offline"));
    const desc = el("div", "grow");
    desc.append(
      el("b", "", p.name),
      el(
        "small",
        "",
        !p.online
          ? tr("offline")
          : !p.trusted
            ? tr("verify")
            : !p.remote
              ? tr("waiting")
              : tr("online"),
      ),
    );
    btn.append(avatar(p, p.online), desc);
    if (p.unread) btn.append(el("span", "badge", p.unread));
    btn.onclick = () => choose(p.id);
    root.append(btn);
  }
  if (!root.childElementCount)
    root.append(el("p", "", q ? tr("noResults") : tr("noContacts")));
  const unread = list.reduce((s, p) => s + p.unread, 0);
  document.title =
    call?.phase === "incoming"
      ? tr("incoming") + " · LocalSquad"
      : (unread ? "(" + unread + ") " : "") + "LocalSquad";
}
function renderChat() {
  const p = peer(active);
  $("empty").hidden = !!p;
  $("chat").hidden = !p;
  if (!p) return;
  $("avatar").replaceChildren(avatar(p));
  $("who").textContent = p.name;
  $("status").textContent = !p.online
    ? tr("offline")
    : ready(p)
      ? tr("online") + " · " + tr("secure")
      : tr("online") + " · " + p.ip;
  $("details").classList.toggle("trusted", !!p.trusted);
  $("dial").disabled = !ready(p) || !!call;
  $("trustbar").hidden = !!ready(p);
  $("verify").hidden = !p.online || !!p.trusted;
  $("hint").textContent = !p.online
    ? tr("peerOffline")
    : p.trusted
      ? tr("waiting")
      : tr("newContact");
  $("subhint").textContent = !p.online
    ? p.trusted
      ? tr("retry")
      : tr("localHistory")
    : p.trusted
      ? tr("peerVerify")
      : tr("beforeChat");
  $("draft").disabled = !p.trusted || !!(p.online && !p.remote);
  refreshAttach(p);
  $("submit").disabled = $("draft").disabled || !$("draft").value.trim();
}
function choose(id) {
  if (active) drafts.set(active, $("draft").value);
  active = id;
  $("latest").classList.remove("unread");
  $("latest").hidden = true;
  renderReply();
  $("draft").value = drafts.get(id) || "";
  $("typing").textContent = "";
  $("messages").replaceChildren();
  $("more").hidden = true;
  renderPeople();
  renderChat();
  sizeDraft();
  if (id) {
    send("history", { peer: id });
    markRead();
    $("draft").focus();
  }
}
function markRead() {
  if (
    $("latest").hidden &&
    active &&
    peer(active)?.unread &&
    !document.hidden &&
    document.hasFocus()
  )
    send("read", { peer: active });
}
window.addEventListener("focus", markRead);
document.addEventListener("visibilitychange", markRead);
function message(m) {
  const stamp = new Date(m.time),
    day = dayLabel(stamp);
  const b = el("div", "bubble" + (m.mine ? " own" : ""));
  b.dataset.seq = m.seq;
  b.dataset.day = day;
  b.dataset.stamp = m.time;
  const body = el("bdi", "", m.text),
    time = el("time", "", clockLabel(stamp));
  if (m.mine) {
    const ack = el("span", "", m.ack ? "✓✓" : "◷");
    ack.id = "ack" + m.id;
    ack.title = m.ack ? tr("delivered") : tr("queued");
    time.append(ack);
  }
  b.append(body, time);
  decorateMessage(b, m);
  return b;
}
function dates() {
  const box = $("messages");
  box.querySelectorAll(".date").forEach((e) => e.remove());
  let last = "";
  for (const b of box.querySelectorAll(".bubble")) {
    if (last !== b.dataset.day) {
      last = b.dataset.day;
      b.before(el("div", "date", last));
    }
  }
}
function bottom() {
  const h = $("history");
  h.scrollTop = h.scrollHeight;
}
$("more").onclick = () => {
  const before = Number($("messages").querySelector(".bubble")?.dataset.seq);
  if (before) {
    $("more").disabled = true;
    send("history", { peer: active, before });
  }
};
ws.onmessage = ({ data }) => {
  const v = JSON.parse(data);
  switch (v.type) {
    case "results":
      renderResults(v);
      break;
    case "bookmark": {
      if (active === v.peer) {
        const button = $("messages").querySelector(
          '[data-seq="' + v.seq + '"] .mark',
        );
        if (button) markStyle(button, v.on);
      }
      break;
    }
    case "languages":
      setupLanguages(v);
      break;
    case "contacts":
      list = v.list;
      checkTransfer();
      me = v.me;
      if (!me) {
        if (!$("welcome").open) $("welcome").showModal();
        break;
      }
      $("welcome").close();
      $("myName").textContent = me;
      $("mine").replaceChildren(avatar({ name: me, id: v.id }));
      if (call && !ready(peer(call.peer))) hangup(false, tr("lost"));
      if (active && !peer(active)) {
        $("security").close();
        choose("");
      }
      renderPeople();
      renderChat();
      markRead();
      break;
    case "history": {
      if (active !== v.peer) return;
      const box = $("messages"),
        h = $("history"),
        old = h.scrollHeight;
      if (!v.older) box.replaceChildren();
      box.prepend(...v.messages.map(message));
      dates();
      $("more").hidden = v.messages.length < 50;
      $("more").disabled = false;
      if (!v.older) $("latest").hidden = !v.focus;
      if (v.focus) focusMessage(v.focus);
      else if (v.older) h.scrollTop += h.scrollHeight - old;
      else bottom();
      break;
    }
    case "message":
      if (active === v.peer && !$("latest").hidden) {
        if (v.msg.mine) goLatest();
        else $("latest").classList.add("unread");
        break;
      }
      if (active === v.peer) {
        const h = $("history"),
          near = h.scrollHeight - h.scrollTop - h.clientHeight < 110;
        $("typing").textContent = "";
        $("messages").append(message(v.msg));
        dates();
        if (near || v.msg.mine) bottom();
      }
      if (!v.msg.mine && (active !== v.peer || !document.hasFocus()))
        tone([680, 970]);
      break;
    case "ack": {
      const a = $("ack" + v.id);
      if (a) {
        a.textContent = "✓✓";
        a.title = tr("delivered");
      }
      break;
    }
    case "typing":
      if (active === v.peer) {
        $("typing").textContent = tr("typing");
        clearTimeout(typingTimer);
        typingTimer = setTimeout(() => ($("typing").textContent = ""), 2500);
      }
      break;
    case "signal":
      if (v.data?.kind === "file-v1") fileEvent(v.peer, v.data);
      else signal(v.peer, v.data);
      break;
    case "error":
      toast(tr(v.key));
      break;
  }
};
$("filter").oninput = renderPeople;
function sizeDraft() {
  const d = $("draft");
  d.style.height = "auto";
  d.style.height = d.scrollHeight + "px";
  $("submit").disabled = d.disabled || !d.value.trim();
}
$("draft").oninput = () => {
  sizeDraft();
  if (ready(peer(active)) && Date.now() - typingAt > 1600) {
    send("typing", { peer: active });
    typingAt = Date.now();
  }
};
$("draft").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    $("composer").requestSubmit();
  }
};
$("composer").onsubmit = (e) => {
  e.preventDefault();
  const d = $("draft");
  if (
    !d.disabled &&
    d.value.trim() &&
    send("send", {
      peer: active,
      text: d.value,
      reply: replies.get(active)?.seq,
    })
  ) {
    replies.delete(active);
    renderReply();
    d.value = "";
    sizeDraft();
    d.focus();
  }
};
$("welcome").oncancel = (e) => e.preventDefault();
$("start").onsubmit = (e) => {
  e.preventDefault();
  send("profile", { text: $("first").value });
};
$("add").onclick = () => {
  $("network").showModal();
  $("addr").focus();
};
$("connect").onsubmit = (e) => {
  e.preventDefault();
  send("connect", { text: $("addr").value });
  $("network").close();
  toast(tr("connecting"), 1500);
};
$("details").onclick = $("verify").onclick = () => {
  const p = peer(active);
  if (!p) return;
  $("securityName").textContent = p.name + " · " + (p.ip || tr("offline"));
  $("fingerprint").textContent = p.code;
  $("confirm").className = p.trusted ? "red" : "primary";
  $("confirm").textContent = p.trusted ? tr("revoke") : tr("match");
  $("confirm").disabled = !p.trusted && !p.online;
  $("security").showModal();
};
$("confirm").onclick = () => {
  send("trust", { peer: active, yes: !peer(active).trusted });
  $("security").close();
};
$("options").onclick = async () => {
  $("ptt").checked = pttOn();
  $("rename").value = me;
  $("settings").showModal();
  $("sound").checked = localStorage.sound !== "off";
  $("noise").checked = localStorage.noise !== "off";
  const sel = $("devices");
  sel.replaceChildren(new Option(tr("defaultDevice"), ""));
  try {
    const devices = await navigator.mediaDevices.enumerateDevices();
    for (const d of devices.filter(
      (d) => d.kind === "audioinput" && d.deviceId && d.deviceId !== "default",
    )) {
      const option = new Option(
        d.label || tr("microphone") + " " + sel.length,
        d.deviceId,
      );
      if (!d.label) option.dataset.number = sel.length;
      sel.add(option);
    }
    sel.value = localStorage.device || "";
    if (sel.selectedIndex < 0) sel.selectedIndex = 0;
  } catch {
    toast(tr("err.micList"));
  }
};
$("profile").onsubmit = (e) => {
  e.preventDefault();
  if (!$("rename").value.trim()) return toast(tr("err.name"));
  localStorage.ptt = $("ptt").checked ? "on" : "off";
  localStorage.device = $("devices").value;
  localStorage.sound = $("sound").checked ? "on" : "off";
  localStorage.noise = $("noise").checked ? "on" : "off";
  send("profile", { text: $("rename").value });
  $("settings").close();
  if (call) toast(tr("nextCall"));
};
