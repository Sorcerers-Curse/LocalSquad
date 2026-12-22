// Rust supplies JSON dictionaries through the authenticated local connection.
// Locale text is always rendered as text, never as HTML or executable code.
let catalogs = { en: builtinEnglish };
let locale = "en";
function tr(key) {
  return (
    catalogs[locale]?.[key] ||
    builtinEnglish[key] ||
    builtinEnglish["err.generic"]
  );
}
function setTip(node, label) {
  node.title = label;
  node.setAttribute("aria-label", label);
}
function setupLanguages({ selected, catalogs: packs }) {
  const valid = Object.keys(packs).filter((code) => {
    try {
      return Intl.getCanonicalLocales(code).length === 1;
    } catch {
      return false;
    }
  });
  const match = (tag) => {
    if (!tag) return;
    const exact = valid.find((k) => k.toLowerCase() === tag.toLowerCase());
    const base = tag.split("-")[0].toLowerCase();
    return (
      exact ||
      valid.find((k) => k === base) ||
      (base === "zh" ? "zh-Hans" : null)
    );
  };
  catalogs = packs;
  const initial =
    match(selected) ||
    (navigator.languages || []).map(match).find(Boolean) ||
    "en";
  for (const select of document.querySelectorAll("[data-language]")) {
    select.replaceChildren();
    for (const code of valid) {
      const o = new Option(packs[code]._name, code);
      o.lang = code;
      select.add(o);
    }
    select.onchange = () => {
      applyLanguage(select.value);
      send("language", { text: locale });
    };
  }
  applyLanguage(initial);
  document.body.classList.remove("loading");
}
function applyLanguage(code) {
  locale = code;
  document.documentElement.lang = locale;
  for (const e of document.querySelectorAll("[data-language]"))
    e.value = locale;
  for (const e of document.querySelectorAll("[data-tr]"))
    e.textContent = tr(e.dataset.tr);
  for (const e of document.querySelectorAll("[data-tip]"))
    setTip(e, tr(e.dataset.tip));
  for (const e of document.querySelectorAll("[data-hint]"))
    e.placeholder = tr(e.dataset.hint);
  for (const e of document.querySelectorAll("[data-label]"))
    e.setAttribute("aria-label", tr(e.dataset.label));
  $("messages").dataset.empty = tr("emptyChat");
  if ($("typing").textContent) $("typing").textContent = tr("typing");
  for (const option of $("devices").options) {
    if (option.value === "") option.text = tr("defaultDevice");
    if (option.dataset.number)
      option.text = tr("microphone") + " " + option.dataset.number;
  }
  // Update timestamps in place. Do not fetch a fresh page or discard a draft.
  for (const b of document.querySelectorAll(".bubble")) {
    const stamp = new Date(Number(b.dataset.stamp));
    const time = b.querySelector("time");
    time.firstChild.nodeValue = clockLabel(stamp);
    b.dataset.day = dayLabel(stamp);
    const ack = time.querySelector("span");
    if (ack) ack.title = tr(ack.textContent === "✓✓" ? "delivered" : "queued");
  }
  dates();
  renderPeople();
  renderChat();
  refreshExtras();
  if (call) {
    updateCallLabels(call);
    if (call.phase === "live" && call.started) metrics(call);
    else $("phase").textContent = callStatus(call.phase);
  }
}
function dayLabel(stamp) {
  return stamp.toLocaleDateString(locale, {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}
function clockLabel(stamp) {
  return stamp.toLocaleTimeString(locale, {
    hour: "2-digit",
    minute: "2-digit",
  });
}
function updateCallLabels(c) {
  setTip(
    $("mute"),
    tr($("mute").classList.contains("selected") ? "unmute" : "mute"),
  );
  if (c.ptt) setTip($("mute"), tr("ptt"));
  setTip(
    $("share"),
    tr(c.fallback ? "requiresWebRTC" : c.display ? "stopShare" : "share"),
  );
}
