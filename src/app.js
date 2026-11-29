// SNAPTIC Modloader — desktop shell logic (direct port behavior)

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, cb) => window.__TAURI__.event.listen(ev, cb);
const win = window.__TAURI__.window.getCurrentWindow();

const $ = (sel) => document.querySelector(sel);
const logEl = $("#log");

function log(line) {
  const t = new Date().toTimeString().slice(0, 5);
  logEl.textContent += `[${t}] ${line}\n`;
  logEl.scrollTop = logEl.scrollHeight;
}

/* ---------- real window controls (granted via capabilities/default.json) ---------- */
function wctl(name, fn) {
  $(name).addEventListener("click", () =>
    fn().catch((e) => log(`window control failed: ${e}`)));
}
wctl("#btn-min", () => win.minimize());
wctl("#btn-max", () => win.toggleMaximize());
wctl("#btn-close", () => win.close());

const titlebar = $("#titlebar");
titlebar.addEventListener("mousedown", (e) => {
  if (e.target.closest("button")) return;
  win.startDragging().catch((e) => log(`drag failed: ${e}`));
});
titlebar.addEventListener("dblclick", (e) => {
  if (e.target.closest("button")) return;
  win.toggleMaximize().catch((e) => log(`maximize failed: ${e}`));
});

/* ---------- in-app windows: drag, collapse, close ---------- */
let zTop = 10;
function raise(el) {
  el.style.zIndex = ++zTop;
  if (el.classList.contains("hidden")) el.classList.remove("hidden");
  markActive(el.id);
}
function markActive(id) {
  document.querySelectorAll(".taskbtn").forEach((b) =>
    b.classList.toggle("active", b.dataset.win === id));
}

let dragState = null;
document.querySelectorAll(".appwin-title").forEach((bar) => {
  bar.addEventListener("mousedown", (e) => {
    if (e.target.closest("button")) return;
    const winEl = document.getElementById(bar.dataset.win);
    if (!winEl || winEl.id === "win-boot") return;
    const rect = winEl.getBoundingClientRect();
    dragState = { winEl, dx: e.clientX - rect.left, dy: e.clientY - rect.top };
    raise(winEl);
    e.preventDefault();
  });
});
document.addEventListener("mousemove", (e) => {
  if (!dragState) return;
  const desk = $("#desktop").getBoundingClientRect();
  dragState.winEl.style.left = e.clientX - desk.left - dragState.dx + "px";
  dragState.winEl.style.top = Math.max(0, e.clientY - desk.top - dragState.dy) + "px";
});
document.addEventListener("mouseup", () => (dragState = null));

document.querySelectorAll(".appwin-min").forEach((btn) => {
  btn.addEventListener("click", () => btn.closest(".appwin").classList.toggle("collapsed"));
});
document.querySelectorAll(".appwin-x").forEach((btn) => {
  btn.addEventListener("click", () => {
    const el = btn.closest(".appwin");
    el.classList.add("hidden");
    markActive(null);
  });
});

/* taskbar: raise or reopen, game-style */
document.querySelectorAll(".taskbtn").forEach((btn) => {
  btn.addEventListener("click", () => {
    const el = document.getElementById(btn.dataset.win);
    raise(el);
  });
});

/* ---------- boot ---------- */
async function boot() {
  const info = await invoke("detect_game");
  if (info) {
    $("#boot-text").textContent = `found SNAPTIC — build ${info.build_id ?? "?"}`;
    setTimeout(() => $("#boot").classList.add("hidden"), 650);
    await refreshAll();
    await autoProvision();
  } else {
    $("#boot-text").textContent = "couldn't find the SNAPTIC demo automatically";
    $("#boot-pick").classList.remove("hidden");
    log("auto-detect: no Steam library with appmanifest_5273300 found");
  }
}

/* install whatever tools are missing (gore, GDRE, GDPatch loader) */
async function autoProvision() {
  const s = STATUS;
  if (!s.tools.gore || !s.tools.gdre || !s.tools.gdpatch) {
    log("tools missing — downloading (gore, GDRE Tools, GDPatch loader)…");
    try {
      await invoke("ensure_tools");
    } catch (e) {
      log("tool download failed: " + e);
    }
  }
}

$("#boot-pick").addEventListener("click", async () => {
  const path = await window.__TAURI__.dialog
    .open({ title: "Find snaptic.exe", filters: [{ name: "SNAPTIC demo", extensions: ["exe"] }] })
    .catch((e) => { log("file picker failed: " + e); return null; });
  if (!path) return;
  try {
    const info = await invoke("set_game_path", { path });
    $("#boot").classList.add("hidden");
    log(`game set: ${info.exe_path}`);
    await refreshAll();
    await autoProvision();
  } catch (e) {
    $("#boot-text").textContent = String(e);
  }
});

/* ---------- status ---------- */
let STATUS = null;

async function refreshAll() {
  STATUS = await invoke("get_status");
  renderStatus();
  renderModsList();
}

function renderStatus() {
  const s = STATUS;
  const g = s.game;
  $("#game-path").textContent = g ? g.exe_path : "not set";
  $("#game-build").textContent = g ? (g.build_id ?? "?") : "—";
  $("#game-status").textContent = s.decompiled
    ? "decompiled — ready to mod"
    : "detected — not decompiled yet";
  $("#game-runner").textContent = s.runner ? s.runner.name : "none found";

  $("#btn-decompile").disabled = !g || s.decompiled || !s.tools.gore || !s.tools.gdre;
  $("#btn-open-project").disabled = !s.decompiled;
  $("#btn-vanilla").disabled = !g;
  $("#btn-modded").disabled = !g || !s.runner || s.installed.filter((m) => m.enabled).length === 0;
  $("#btn-restore").disabled = !s.staged;

  const warns = [];
  if (!s.tools.gore || !s.tools.gdre)
    warns.push("RE tools missing — decompile disabled (auto-download should fix this)");
  if (!s.tools.gdpatch)
    warns.push("GDPatch loader missing — modded launch disabled");
  if (!s.runner)
    warns.push('no wine/Proton — launch via Steam with WINEDLLOVERRIDES="winmm=n,b" %command%');
  $("#env-warn").innerHTML = warns.map((w) => `<div class="warn">${w}</div>`).join("");
}

/* ---------- decompile ---------- */
$("#btn-decompile").addEventListener("click", async () => {
  $("#btn-decompile").disabled = true;
  $("#game-status").textContent = "decompiling… (~30s)";
  log("--- decompile started ---");
  try {
    await invoke("decompile");
  } catch (e) {
    log("decompile error: " + e);
    $("#game-status").textContent = "decompile failed";
  }
});

listen("decompile-log", (e) => log(e.payload));
listen("decompile-done", (e) => {
  const rep = e.payload;
  log("--- decompile complete ---");
  log(`key: ${rep.key}`);
  log(`files: ${rep.files}`);
  log(`project: ${rep.project_dir}`);
  $("#game-status").textContent = "decompiled — ready to mod";
  refreshAll();
});
listen("decompile-error", (e) => {
  log("DECOMPILE FAILED: " + e.payload);
  $("#game-status").textContent = "decompile failed";
});

$("#btn-open-project").addEventListener("click", () =>
  invoke("open_project").catch((e) => log(String(e))));

/* ---------- tools auto-download events ---------- */
listen("tools-log", (e) => log(e.payload));
listen("tools-ready", (e) => {
  log(`tools ready in ${e.payload.tools_dir}`);
  refreshAll();
});
listen("tools-error", (e) => log("TOOLS ERROR: " + e.payload));

/* ---------- repo & mods ---------- */
$("#repo-apply").addEventListener("click", async () => {
  await invoke("repo_set_url", { url: $("#repo-url").value });
  renderModsList();
});
$("#repo-refresh").addEventListener("click", () => renderModsList());

async function renderModsList() {
  const list = $("#mods-list");
  let data;
  try {
    data = await invoke("repo_get");
  } catch (e) {
    list.innerHTML = `<div class="warn">repo unreachable: ${String(e)}</div>`;
    return;
  }
  $("#repo-url").value = data.url;
  const installed = STATUS ? STATUS.installed : [];
  const byId = Object.fromEntries(installed.map((m) => [m.id, m]));

  const rows = data.index.mods.map((m) => {
    const inst = byId[m.id];
    const outdated = inst && inst.version !== m.version;
    const ctl = inst
      ? [
          inst.enabled
            ? `<button class="gbtn tiny" data-act="disable" data-id="${m.id}">Disable</button>`
            : `<button class="gbtn tiny" data-act="enable" data-id="${m.id}">Enable</button>`,
          `<button class="gbtn tiny" data-act="update" data-id="${m.id}">${outdated ? "Update" : "Reinstall"}</button>`,
          `<button class="gbtn tiny" data-act="remove" data-id="${m.id}">Remove</button>`,
        ]
      : [`<button class="gbtn tiny" data-act="install" data-id="${m.id}">Install</button>`];

    const state = inst
      ? `<span class="${inst.enabled ? "state-on" : "state-off"}">${inst.enabled ? "enabled" : "disabled"}${outdated ? " · outdated" : ""}</span>`
      : "";

    return `<div class="modrow" id="mod-${m.id}">
      <div class="top">
        <span class="name">${m.name || m.id}</span>
        <span class="ver">v${m.version}</span>
        ${m.tags.map((t) => `<span class="tag">${t}</span>`).join("")}
        <span class="spacer"></span>${state}
      </div>
      <div class="desc">${m.description || ""}${m.authors.length ? ` — by ${m.authors.join(", ")}` : ""}</div>
      <div class="ctl">${ctl.join("")}</div>
    </div>`;
  });

  list.innerHTML = rows.length
    ? rows.join("")
    : `<div class="warn">no mods in this repo yet — see the repo README for the format</div>`;
}

document.addEventListener("click", async (e) => {
  const btn = e.target.closest("button[data-act]");
  if (!btn) return;
  const id = btn.dataset.id;
  const act = btn.dataset.act;
  try {
    if (act === "install" || act === "update") {
      btn.disabled = true;
      btn.textContent = "…";
      await invoke("mod_install", { id });
    } else if (act === "enable") {
      await invoke("mod_toggle", { id, enabled: true });
    } else if (act === "disable") {
      await invoke("mod_toggle", { id, enabled: false });
    } else if (act === "remove") {
      await invoke("mod_remove", { id });
    }
  } catch (err) {
    log("mod op failed: " + err);
  }
});

listen("modlog", (e) => log(e.payload));
listen("mod-installed", (e) => {
  log(`installed: ${e.payload.id} v${e.payload.version}`);
  refreshAll();
});
listen("mod-error", (e) => log("MOD ERROR: " + e.payload));

/* ---------- launch ---------- */
$("#btn-vanilla").addEventListener("click", async () => {
  log("launching vanilla…");
  await invoke("launch", { modded: false });
});
$("#btn-modded").addEventListener("click", async () => {
  log("launching modded (GDPatch staged, cleaned up on exit)…");
  await invoke("launch", { modded: true });
});
listen("launch-log", (e) => log(e.payload));
listen("launch-done", (e) => {
  const p = e.payload;
  if (p.ok) log(`game exited cleanly (${p.runner})`);
  else log("LAUNCH FAILED: " + p.error);
  refreshAll();
});

$("#btn-restore").addEventListener("click", async () => {
  await invoke("restore_vanilla");
  log("game folder restored to vanilla");
  refreshAll();
});

/* ---------- go ---------- */
boot();
