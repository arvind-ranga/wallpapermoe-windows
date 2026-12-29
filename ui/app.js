const { invoke, convertFileSrc } = window.__TAURI__.core;

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];

let settings = null;
let sourceMeta = [];
let candidates = [];
let selected = null;
let libraryKind = "favorites";
let browseOnly = null; // source id when browsing a single source, else null
let thumbObserver = null;
let savingTimer = null;

const PRESETS = [
  [0, "Off"], [15, "15 min"], [60, "1 hour"], [180, "3 hours"],
  [360, "6 hours"], [720, "12 hours"], [1440, "Daily"], [10080, "Weekly"],
];
const FITS = [
  ["fill", "Fill"], ["fit", "Fit"], ["stretch", "Stretch"],
  ["center", "Center"], ["tile", "Tile"], ["span", "Span"],
];

// Local files are served by Tauri's built-in asset protocol (the reliable
// path — a custom protocol turned out to be rejected by WebView2).
function localimg(path) {
  return convertFileSrc(path);
}
function imgSrc(c) {
  if (c.thumbLocal) return localimg(c.thumbLocal);
  if (c.localPath) return localimg(c.localPath);
  return c.thumb || c.url;
}
function heroSrc(c) {
  if (c.localPath) return localimg(c.localPath);
  return c.url || c.thumb;
}

let toastTimer = null;
function toast(msg, ms = 3200) {
  const t = $("#toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), ms);
}
function setLoading(on, text) {
  $("#loading").hidden = !on;
  if (text) $("#loadingText").textContent = text;
}

async function persist() {
  await invoke("save_settings", { newSettings: settings });
  updateSourceBadge();
}
function persistSoon() {
  clearTimeout(savingTimer);
  savingTimer = setTimeout(() => persist().catch(() => {}), 350);
}

function updateSourceBadge() {
  $("#srcCount").textContent = `${settings.enabledSources.length} on`;
}

// ------------------------------------------------------------------ navigation
function showPage(name) {
  $$("#nav button").forEach((b) => b.classList.toggle("active", b.dataset.page === name));
  $$(".page").forEach((p) => p.classList.toggle("active", p.id === "page-" + name));
  if (name === "library") loadLibrary();
  if (name === "auto") refreshScheduleStatus();
  if (name === "settings") refreshCacheStats();
}
$("#nav").addEventListener("click", (e) => {
  const btn = e.target.closest("button[data-page]");
  if (!btn) return;
  showPage(btn.dataset.page);
});

// ------------------------------------------------------------------ discover
function renderGallery() {
  const grid = $("#gallery");
  grid.innerHTML = "";
  if (!candidates.length) {
    $("#galleryCount").textContent = "";
  } else if (browseOnly) {
    const meta = sourceMeta.find((m) => m.id === browseOnly);
    $("#galleryCount").textContent = `${candidates.length} from ${meta ? meta.name : browseOnly} only`;
  } else {
    $("#galleryCount").textContent = `${candidates.length} wallpapers from ${settings.enabledSources.length} source${settings.enabledSources.length === 1 ? "" : "s"}`;
  }
  $("#galleryEmpty").hidden = candidates.length > 0;
  for (const c of candidates) {
    const card = document.createElement("div");
    card.className = "card" + (selected && selected.id === c.id ? " selected" : "");
    card.innerHTML = `
      <img loading="lazy" src="${imgSrc(c)}" alt="" />
      <div class="meta">
        <div style="min-width:0">
          <div class="t">${escapeHtml(c.title)}</div>
          <div class="s">${escapeHtml(c.sourceName)}</div>
        </div>
        <div class="acts">
          <button class="iconbtn" data-act="apply" title="Apply as wallpaper">✓</button>
          <button class="iconbtn" data-act="fav" title="Save to Favorites">♥</button>
          <button class="iconbtn" data-act="save" title="Save for later (Library)">⤓</button>
          <button class="iconbtn" data-act="download" title="Download full quality to a folder…">⬇</button>
        </div>
      </div>`;
    card.addEventListener("click", (e) => {
      const actBtn = e.target.closest("[data-act]");
      if (actBtn) {
        e.stopPropagation();
        handleCardAction(actBtn.dataset.act, c, actBtn);
        return;
      }
      selectCandidate(c, true);
    });
    grid.appendChild(card);
  }
}

function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (ch) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch])
  );
}

function selectCandidate(c, fromCard) {
  selected = c;
  $("#heroImg").src = heroSrc(c);
  $("#heroAmbient").style.backgroundImage = `url("${heroSrc(c)}")`;
  $("#heroSource").textContent = c.sourceName;
  $("#heroTitle").textContent = c.title;
  $("#heroDesc").textContent = "Ready when you are — hit Apply, or save it to your library first.";
  $$("#gallery .card").forEach((el) => el.classList.remove("selected"));
  if (fromCard) {
    const idx = candidates.indexOf(c);
    const el = $("#gallery").children[idx];
    if (el) el.classList.add("selected");
  }
}

async function handleCardAction(act, c, btn) {
  if (act === "apply") return applyCandidate(c);
  if (act === "fav") return saveCandidate(c, "favorites", btn);
  if (act === "save") return saveCandidate(c, "saved", btn);
  if (act === "download") return downloadCandidate(c);
}

/// "Download hi-res": pick a folder (remembered for next time), save full quality there.
async function downloadCandidate(c) {
  setLoading(true, "Choosing folder…");
  let folder;
  try {
    folder = await invoke("pick_folder", { initial: settings.lastDownloadFolder || null });
  } finally {
    setLoading(false);
  }
  if (!folder) return;
  settings.lastDownloadFolder = folder;
  await persist().catch(() => {});
  setLoading(true, "Downloading full-quality image…");
  try {
    const path = await invoke("save_to_folder", { candidate: c, folder });
    toast(`⬇ Saved hi-res to ${path}`, 5000);
  } catch (e) {
    toast("Download failed: " + e, 5000);
  } finally {
    setLoading(false);
  }
}

async function applyCandidate(c) {
  setLoading(true, "Applying wallpaper…");
  try {
    const info = await invoke("apply_candidate", { candidate: c });
    settings.lastAppliedTitle = info.title;
    settings.lastAppliedSource = info.sourceName;
    updateLastApplied();
    toast(`✓ Wallpaper applied — ${info.title}`);
  } catch (e) {
    toast("Couldn't apply: " + e, 5000);
  } finally {
    setLoading(false);
  }
}

async function saveCandidate(c, kind, btn) {
  try {
    const path = await invoke("save_to_library", { candidate: c, kind });
    if (btn) {
      btn.classList.add("faved");
      setTimeout(() => btn.classList.remove("faved"), 1600);
    }
    toast(kind === "favorites" ? "♥ Saved to Favorites" : "⤓ Saved for later");
    return path;
  } catch (e) {
    toast("Save failed: " + e, 5000);
  }
}

let refreshing = false;

async function loadDiscover(force = false) {
  if (refreshing) return;
  // Instant path: show the cached gallery (same sources/query/quality) right
  // away, then re-fetch in the background. The full-screen spinner is never
  // used for browsing — only the Refresh button label shows progress.
  if (!force && !candidates.length) {
    try {
      const cached = await invoke("cached_discover", { only: browseOnly || null });
      if (cached && cached.candidates && cached.candidates.length) {
        candidates = cached.candidates;
        if (cached.errors && cached.errors.length) showErrors(cached.errors);
        if (!selected) selectCandidate(candidates[0], false);
        renderGallery();
      }
    } catch {}
  }
  const btn = $("#btnRefresh");
  const hadGallery = candidates.length > 0;
  if (!hadGallery) $("#galleryCount").textContent = "Fetching wallpapers…";
  refreshing = true;
  btn.disabled = true;
  const oldLabel = btn.textContent;
  btn.textContent = "↻ Refreshing…";
  try {
    const res = await invoke("discover", { only: browseOnly || null });
    candidates = res.candidates || [];
    showErrors(res.errors);
    if (selected && !candidates.some((c) => c.id === selected.id)) selected = null;
    if (candidates.length && !selected) selectCandidate(candidates[0], false);
    renderGallery();
  } catch (e) {
    if (!candidates.length) toast("Discover failed: " + e, 5000);
  } finally {
    refreshing = false;
    btn.disabled = false;
    btn.textContent = oldLabel;
  }
}

function showErrors(errors) {
  const errbar = $("#errbar");
  if (errors && errors.length) {
    errbar.hidden = false;
    errbar.innerHTML = errors
      .map(([src, msg]) => `<b>${escapeHtml(src)}</b>: ${escapeHtml(msg)}`)
      .join(" · ");
  } else {
    errbar.hidden = true;
    errbar.innerHTML = "";
  }
}

async function surpriseMe() {
  setLoading(true, "Rolling the dice across your sources…");
  try {
    const info = await invoke("next_random");
    settings.lastAppliedTitle = info.title;
    settings.lastAppliedSource = info.sourceName;
    updateLastApplied();
    toast(`⚄ ${info.title} (${info.sourceName})`);
  } catch (e) {
    toast("Surprise failed: " + e, 5000);
  } finally {
    setLoading(false);
  }
}

function updateLastApplied() {
  $("#lastApplied").textContent = settings.lastAppliedTitle || "Nothing applied yet";
  $("#lastAppliedSrc").textContent = settings.lastAppliedSource || "Pick a wallpaper to begin";
}

// ------------------------------------------------------------------ browse one source
function renderBrowseOptions() {
  const sel = $("#browseSelect");
  if (!sel) return;
  sel.innerHTML = "";
  const all = document.createElement("option");
  all.value = "";
  all.textContent = `All enabled sources (${settings.enabledSources.length})`;
  sel.appendChild(all);
  for (const id of settings.enabledSources) {
    const meta = sourceMeta.find((m) => m.id === id);
    const o = document.createElement("option");
    o.value = id;
    o.textContent = meta ? meta.name : id;
    sel.appendChild(o);
  }
  sel.value = browseOnly || "";
}

$("#browseSelect").addEventListener("change", (e) => {
  browseOnly = e.target.value || null;
  selected = null;
  candidates = []; // let the cached gallery for this selection paint instantly
  loadDiscover();
});

function browseSource(id) {
  browseOnly = id;
  selected = null;
  candidates = [];
  renderBrowseOptions();
  showPage("discover");
  loadDiscover();
}

// ------------------------------------------------------------------ sources page
function renderSources() {
  const grid = $("#sourceGrid");
  grid.innerHTML = "";
  for (const meta of sourceMeta) {
    const on = settings.enabledSources.includes(meta.id);
    const card = document.createElement("div");
    card.className = "source-card" + (on ? " on" : "");
    card.innerHTML = `
      <div class="head">
        <h4>${escapeHtml(meta.name)}</h4>
        <label class="switch"><input type="checkbox" ${on ? "checked" : ""} /><span class="track"></span></label>
      </div>
      <p>${escapeHtml(meta.desc)}</p>
      ${meta.needsKey ? `<span class="key-badge">API key needed ↓</span>` : ""}
      <button class="btn ghost browse-btn" style="margin-top:10px;padding:7px 12px;font-size:12.5px">⌕ Browse only this source</button>`;
    card.querySelector(".browse-btn").addEventListener("click", () => browseSource(meta.id));
    card.querySelector("input").addEventListener("change", async (e) => {
      if (e.target.checked) settings.enabledSources.push(meta.id);
      else settings.enabledSources = settings.enabledSources.filter((x) => x !== meta.id);
      card.classList.toggle("on", e.target.checked);
      await persist();
      toast(
        e.target.checked
          ? `${meta.name} enabled — now part of the mix`
          : `${meta.name} disabled`
      );
    });
    grid.appendChild(card);
  }
  updateSourceBadge();
  renderBrowseOptions();
  renderFolders();
}

function renderFolders() {
  const list = $("#folderList");
  list.innerHTML = "";
  if (!settings.localFolders.length) {
    list.innerHTML = `<div class="hint">No folders yet — add one and its pictures join the mix.</div>`;
    return;
  }
  settings.localFolders.forEach((f, i) => {
    const row = document.createElement("div");
    row.className = "folder-item";
    row.innerHTML = `<span>▣</span><span class="p" title="${escapeHtml(f)}">${escapeHtml(f)}</span>`;
    const del = document.createElement("button");
    del.className = "iconbtn";
    del.textContent = "✕";
    del.title = "Remove folder";
    del.addEventListener("click", async () => {
      settings.localFolders.splice(i, 1);
      if (!settings.localFolders.length)
        settings.enabledSources = settings.enabledSources.filter((x) => x !== "local");
      await persist();
      renderSources();
    });
    row.appendChild(del);
    list.appendChild(row);
  });
}

$("#btnAddFolder").addEventListener("click", async () => {
  const picked = await invoke("pick_folder", { initial: null });
  if (!picked) return;
  if (!settings.localFolders.includes(picked)) settings.localFolders.push(picked);
  if (!settings.enabledSources.includes("local")) settings.enabledSources.push("local");
  await persist();
  renderSources();
  toast("Folder added to the mix");
});

// ------------------------------------------------------------------ auto page
function renderPresets() {
  const row = $("#presetRow");
  row.innerHTML = "";
  for (const [mins, label] of PRESETS) {
    const b = document.createElement("button");
    b.className = "preset" + (settings.intervalMinutes === mins ? " active" : "");
    b.textContent = label;
    b.addEventListener("click", async () => {
      settings.intervalMinutes = mins;
      settings.autoEnabled = mins > 0;
      $("#autoToggle").checked = settings.autoEnabled;
      await applyScheduleSetting();
      renderPresets();
    });
    row.appendChild(b);
  }
  $("#autoToggle").checked = !!settings.autoEnabled;
}

async function applyScheduleSetting() {
  setLoading(true, "Updating schedule…");
  try {
    const msg = await invoke("set_schedule", {
      enabled: settings.autoEnabled,
      minutes: settings.intervalMinutes,
    });
    await persist();
    toast(msg, 4500);
  } catch (e) {
    toast("Schedule failed: " + e, 5000);
  } finally {
    setLoading(false);
    refreshScheduleStatus();
  }
}

async function refreshScheduleStatus() {
  try {
    const s = await invoke("schedule_status");
    $("#scheduleStatus").textContent = s;
  } catch {
    $("#scheduleStatus").textContent = "";
  }
}

$("#autoToggle").addEventListener("change", async (e) => {
  settings.autoEnabled = e.target.checked;
  if (settings.autoEnabled && !settings.intervalMinutes) settings.intervalMinutes = 1440;
  if (!settings.autoEnabled) settings.intervalMinutes = 0;
  await applyScheduleSetting();
  renderPresets();
});

$("#btnCustomMinutes").addEventListener("click", async () => {
  const v = parseInt($("#inCustomMinutes").value, 10);
  if (!v || v < 1) return toast("Enter at least 1 minute.");
  settings.intervalMinutes = Math.min(v, 10080);
  settings.autoEnabled = true;
  $("#autoToggle").checked = true;
  await applyScheduleSetting();
  renderPresets();
});

$("#btnNextNow").addEventListener("click", surpriseMe);

// ------------------------------------------------------------------ fit
function renderFits() {
  for (const id of ["#fitSegmented", "#fitSegmented2"]) {
    const el = $(id);
    if (!el) continue;
    el.innerHTML = "";
    for (const [val, label] of FITS) {
      const b = document.createElement("button");
      b.textContent = label;
      b.className = settings.fit === val ? "active" : "";
      b.addEventListener("click", async () => {
        settings.fit = val;
        await persist();
        renderFits();
        toast(`Fit mode: ${label} (applies next time you set a wallpaper)`);
      });
      el.appendChild(b);
    }
  }
}

// ------------------------------------------------------------------ quality
const QUALITY = [
  ["auto", "Auto"],
  ["1080p", "1080p"],
  ["1440p", "2K"],
  ["2160p", "4K"],
];

function renderQuality() {
  const sel = $("#qualitySelect");
  sel.innerHTML = "";
  for (const [val, label] of QUALITY) {
    const o = document.createElement("option");
    o.value = val;
    o.textContent = label + (val === "auto" ? " quality" : "");
    sel.appendChild(o);
  }
  sel.value = settings.quality || "auto";
  const seg = $("#qualitySegmented");
  if (seg) {
    seg.innerHTML = "";
    for (const [val, label] of QUALITY) {
      const b = document.createElement("button");
      b.textContent = label;
      b.className = (settings.quality || "auto") === val ? "active" : "";
      b.addEventListener("click", () => setQuality(val));
      seg.appendChild(b);
    }
  }
}

async function setQuality(val) {
  settings.quality = val;
  renderQuality();
  await persist();
  const label = QUALITY.find(([v]) => v === val)?.[1] || val;
  toast(`Quality: ${label} — refreshing gallery`);
  loadDiscover();
}

$("#qualitySelect").addEventListener("change", (e) => setQuality(e.target.value));

// ------------------------------------------------------------------ cache admin
async function refreshCacheStats() {
  try {
    const s = await invoke("cache_info");
    $("#cacheStats").textContent =
      `${s.files} files · ${s.sizeMb.toFixed(1)} MB total ` +
      `(wallpapers ${s.imagesMb.toFixed(1)} MB · thumbnails ${s.thumbsMb.toFixed(1)} MB) — stored beside the app in cache/.`;
  } catch {
    $("#cacheStats").textContent = "";
  }
}

$("#btnPrune24").addEventListener("click", async () => {
  setLoading(true, "Pruning older cache…");
  try {
    const [removed, freed] = await invoke("prune_cache_old", { hours: 24 });
    await refreshCacheStats();
    toast(`Cache pruned: removed ${removed} file(s), freed ${freed.toFixed(1)} MB. Kept the last 24 hours (and your current wallpaper).`, 5000);
  } catch (e) {
    toast("Prune failed: " + e, 5000);
  } finally {
    setLoading(false);
  }
});

// ------------------------------------------------------------------ library
$("#libraryTabs").addEventListener("click", (e) => {
  const btn = e.target.closest("button[data-kind]");
  if (!btn) return;
  libraryKind = btn.dataset.kind;
  $$("#libraryTabs button").forEach((b) => b.classList.toggle("active", b === btn));
  loadLibrary();
});

async function loadLibrary() {
  const grid = $("#libraryGrid");
  grid.innerHTML = "";
  let items = [];
  try {
    items = await invoke("list_library", { kind: libraryKind });
  } catch (e) {
    toast("Library failed: " + e);
  }
  $("#libraryEmpty").hidden = items.length > 0;
  $("#libraryEmptyText").innerHTML =
    libraryKind === "folders"
      ? "No folders added yet.<br />Add one in Sources and its images appear here."
      : libraryKind === "saved"
        ? "Nothing saved for later yet.<br />Press ⤓ on any wallpaper to park it here."
        : "No favorites yet.<br />Hover a wallpaper and press ♥ to keep it forever.";
  // Images load lazily straight from disk via the asset protocol; the
  // browser decodes/resizes them natively. No backend round-trips per card,
  // so switching to Library is instant.
  const manageable = libraryKind === "favorites" || libraryKind === "saved";
  for (const item of items) {
    const card = document.createElement("div");
    card.className = "card";
    card.innerHTML = `
      <img loading="lazy" decoding="async" src="${localimg(item.thumbPath || item.path)}" alt="" />
      <div class="meta">
        <div style="min-width:0">
          <div class="t">${escapeHtml(item.name)}</div>
          <div class="s">${escapeHtml(item.folder)}</div>
        </div>
        <div class="acts">
          <button class="iconbtn" data-act="apply" title="Apply as wallpaper">✓</button>
          <button class="iconbtn" data-act="open" title="Open original">↗</button>
          ${manageable ? `<button class="iconbtn danger-btn" data-act="remove" title="Remove from library">✕</button>` : ""}
        </div>
      </div>`;
    card.addEventListener("click", async (e) => {
      const actBtn = e.target.closest("[data-act]");
      if (actBtn) {
        e.stopPropagation();
        const act = actBtn.dataset.act;
        if (act === "open") {
          await invoke("open_external", { target: item.path });
          return;
        }
        if (act === "remove") {
          try {
            await invoke("delete_library_file", { path: item.path, kind: libraryKind });
            card.remove();
            toast(`Removed “${item.name}” from ${libraryKind === "favorites" ? "Favorites" : "Saved"}`);
          } catch (err) {
            toast(String(err), 5000);
          }
          return;
        }
      }
      await applyCandidate({
        id: "lib-" + item.path,
        title: item.name,
        sourceId: "library",
        sourceName: "Library",
        url: "",
        thumb: "",
        localPath: item.path,
      });
    });
    grid.appendChild(card);
  }
}

// ------------------------------------------------------------------ wiring
$("#btnRefresh").addEventListener("click", () => loadDiscover(true));
$("#btnShuffle").addEventListener("click", surpriseMe);
$("#btnApplyHero").addEventListener("click", () => {
  if (selected) applyCandidate(selected);
  else toast("Pick a wallpaper first");
});
$("#btnDownloadHero").addEventListener("click", () => selected && downloadCandidate(selected));
$("#btnFavHero").addEventListener("click", () => selected && saveCandidate(selected, "favorites"));
$("#btnSaveHero").addEventListener("click", () => selected && saveCandidate(selected, "saved"));
$("#btnOpenHero").addEventListener("click", async () => {
  if (!selected) return;
  const target = selected.url || selected.localPath;
  if (target) await invoke("open_external", { target });
});
$("#btnOpenData").addEventListener("click", () => invoke("open_data_dir"));
$("#btnClearCache").addEventListener("click", async () => {
  setLoading(true, "Clearing cache…");
  try {
    await invoke("clear_cache");
    await refreshCacheStats();
    toast("Cache cleared (your current wallpaper was kept). The gallery will re-download thumbnails on next refresh.");
  } catch (e) {
    toast("Clear failed: " + e, 5000);
  } finally {
    setLoading(false);
  }
});

$("#inQuery").addEventListener("input", (e) => {
  settings.query = e.target.value;
  persistSoon();
});
$("#inQuery").addEventListener("keydown", (e) => {
  if (e.key === "Enter") loadDiscover();
});
for (const id of ["#inMarket", "#inMarket2"]) {
  $(id).addEventListener("change", async (e) => {
    settings.bingMarket = e.target.value.trim() || "en-US";
    $("#inMarket").value = settings.bingMarket;
    $("#inMarket2").value = settings.bingMarket;
    await persist();
  });
}
$("#inCustom").addEventListener("change", async (e) => {
  settings.customUrl = e.target.value.trim();
  if (settings.customUrl && !settings.enabledSources.includes("custom"))
    settings.enabledSources.push("custom");
  await persist();
  renderSources();
});
$("#inPixabayKey").addEventListener("change", async (e) => {
  settings.pixabayKey = e.target.value.trim();
  await persist();
});
$("#inPexelsKey").addEventListener("change", async (e) => {
  settings.pexelsKey = e.target.value.trim();
  await persist();
});

// ------------------------------------------------------------------ init
(async function init() {
  try {
    settings = await invoke("get_settings");
    sourceMeta = await invoke("source_list");
    $("#inQuery").value = settings.query || "";
    $("#inMarket").value = settings.bingMarket || "en-US";
    $("#inMarket2").value = settings.bingMarket || "en-US";
    $("#inCustom").value = settings.customUrl || "";
    $("#inPixabayKey").value = settings.pixabayKey || "";
    $("#inPexelsKey").value = settings.pexelsKey || "";
    try {
      $("#dataDirLabel").textContent = await invoke("data_dir");
    } catch {}
    updateLastApplied();
    renderSources();
    renderPresets();
    renderFits();
    renderQuality();
    refreshScheduleStatus();
    refreshCacheStats();
    await loadDiscover();
  } catch (e) {
    toast("Startup failed: " + e, 6000);
  }
})();
