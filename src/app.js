// SNAPTIC Modloader — desktop shell logic

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, cb) => window.__TAURI__.event.listen(ev, cb);
const win = window.__TAURI__.window.getCurrentWindow();

const $ = (sel) => document.querySelector(sel);
const logEl = $("#log");

function log(line) {
  logEl.textContent += line + "\n";
  logEl.scrollTop = logEl.scrollHeight;
}

/* ---------- real window controls ---------- */
$("#btn-min").onclick = () => win.minimize();
$("#btn-max").onclick = () => win.toggleMaximize();
$("#btn-close").onclick = () => win.close();

const titlebar = $("#titlebar");
titlebar.addEventListener("mousedown", (e) => {
  if (e.target.closest("button")) return;
  win.startDragging();
});
titlebar.addEventListener("dblclick", (e) => {
  if (e.target.closest("button")) return;
  win.toggleMaximize();
});

/* ---------- in-app window dragging ---------- */
let dragState = null;
document.querySelectorAll(".appwin-title").forEach((bar) => {
  bar.addEventListener("mousedown", (e) => {
    if (e.target.closest("button")) return;
    const winEl = document.getElementById(bar.dataset.win);
    const rect = winEl.getBoundingClientRect();
    dragState = { winEl, dx: e.clientX - rect.left, dy: e.clientY - rect.top };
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

/* collapse buttons */
document.querySelectorAll(".appwin-min").forEach((btn) => {
  btn.onclick = () => btn.closest(".appwin").classList.toggle("collapsed");
});

/* taskbar toggles */
document.querySelectorAll(".taskbtn").forEach((btn) => {
  btn.onclick = () => {
    const el = document.getElementById(btn.dataset.win);
    el.classList.toggle("collapsed");
    el.style.zIndex = ++zTop;
  };
});
let zTop = 10;

/* clock */
setInterval(() => {
  const d = new Date();
  $("#clock").textContent = d.toTimeString().slice(0, 5);
}, 5000);

/* ---------- boot ---------- */
async function boot() {
  const info = await invoke("detect_game");
  if (info) {
    $("#boot-text").textContent = `found SNAPTIC — build ${info.build_id ?? "?"}`;
    setTimeout(() => $("#boot").classList.add("hidden"), 700);
    await refreshAll();
  } else {
    $("#boot-text").textContent = "couldn't find the SNAPTIC demo automatically";
    $("#boot-pick").classList.remove("hidden");
    log("auto-detect: no Steam library with appmanifest_5273300 found");
  }
}

$("#boot-pick").onclick = async () => {
  const path = await window.__TAURI__.dialog.open({
    title: "Find snaptic.exe",
    filters: [{ name: "SNAPTIC demo", extensions: ["exe"] }],
  });
  if (!path) return;
  try {
    const info = await invoke("set_game_path", { path });
    $("#boot").classList.add("hidden");
    log(`game set: ${info.exe_path}`);
    await refreshAll();
  } catch (e) {
    $("#boot-text").textContent = String(e);
  }
};

/* ---------- status ---------- */
let STATUS = null;

async function refreshAll() {
  STATUS = await invoke("get_status");
  renderStatus();
  renderModsList();
  loadRepoUrl();
}

function renderStatus() {
  const s = STATUS;
  const g = s.game;
  $("#game-path").textContent = g ? g.exe_path : "not set";
  $("#game-build").textContent = g ? (g.build_id ?? "?") : "—";
  $("#game-status").textContent = s.decompiled
    ? "decompiled ✓ — ready to mod"
    : "detected — not decompiled yet";

  $("#btn-decompile").disabled = !g || s.decompiled || !s.tools.gore || !s.tools.gdre;
  $("#btn-open-project").disabled = !s.decompiled;
  $("#btn-vanilla").disabled = !g;
  $("#btn-modded").disabled = !g || s.installed.filter((m) => m.enabled).length === 0;
  $("#btn-restore").disabled = !s.staged;

  const warns = [];
  if (!s.tools.gore) warns.push("gore missing from tools/bin — decompile disabled");
  if (!s.tools.gdre) warns.push("GDRE Tools missing from tools/bin — decompile disabled");
  if (!s.tools.gdpatch) warns.push("gdpatch_loader.dll missing — modded launch disabled");
  if (!s.wine && navigator.platform !== "Win32")
    warns.push("Wine not installed — needed to launch this Windows build on Linux");
  $("#env-warn").innerHTML = warns.map((w) => `<div class="warn">⚠ ${w}</div>`).join("");

  $("#taskbar-status").textContent =
    `SNAPTIC ${g ? "found" : "not found"} · ${s.installed.length} mods · ${
      s.decompiled ? "project ready" : "no project"
    }`;
}

/* ---------- decompile ---------- */
$("#btn-decompile").onclick = async () => {
  $("#btn-decompile").disabled = true;
  $("#game-status").textContent = "decompiling… (~30s)";
  log("--- decompile started ---");
  try {
    await invoke("decompile");
  } catch (e) {
    log("decompile error: " + e);
    $("#game-status").textContent = "decompile failed";
    $("#btn-decompile").disabled = false;
  }
};

listen("decompile-log", (e) => log(e.payload));
listen("decompile-done", (e) => {
  const rep = e.payload;
  log(`--- decompile complete ---`);
  log(`key: ${rep.key}`);
  log(`files: ${rep.files}`);
  log(`project: ${rep.project_dir}`);
  $("#game-status").textContent = "decompiled ✓ — ready to mod";
  refreshAll();
});
listen("decompile-error", (e) => {
  log("DECOMPILE FAILED: " + e.payload);
  $("#game-status").textContent = "decompile failed";
  $("#btn-decompile").disabled = false;
});

$("#btn-open-project").onclick = () => invoke("open_project").catch((e) => log(String(e)));

/* ---------- repo & mods ---------- */
function loadRepoUrl() {
  $("#repo-url").value = STATUS.repo_url;
}

$("#repo-apply").onclick = async () => {
  await invoke("repo_set_url", { url: $("#repo-url").value });
  await renderModsList();
};
$("#repo-refresh").onclick = () => renderModsList();

async function renderModsList() {
  const list = $("#mods-list");
  let data;
  try {
    data = await invoke("repo_get");
  } catch (e) {
    list.innerHTML = `<div class="warn">⚠ repo unreachable: ${String(e)}</div>`;
    return;
  }
  const index = data.index;
  const installed = STATUS ? STATUS.installed : [];
  const byId = Object.fromEntries(installed.map((m) => [m.id, m]));

  const rows = index.mods.map((m) => {
    const inst = byId[m.id];
    const verMismatch = inst && inst.version !== m.version;
    const ctl = inst
      ? [
          inst.enabled
            ? `<button class="tiny" data-act="disable" data-id="${m.id}">Disable</button>`
            : `<button class="tiny" data-act="enable" data-id="${m.id}">Enable</button>`,
          `<button class="tiny" data-act="update" data-id="${m.id}">${verMismatch ? "Update" : "Reinstall"}</button>`,
          `<button class="tiny" data-act="remove" data-id="${m.id}">Remove</button>`,
        ]
      : [`<button class="tiny" data-act="install" data-id="${m.id}">Install</button>`];

    const state = inst
      ? `<span class="${inst.enabled ? "state-on" : "state-off"}">${inst.enabled ? "enabled" : "disabled"}${verMismatch ? " · outdated" : ""}</span>`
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
    : `<div class="warn">⚠ no mods in this repo yet — see the repo README for the format</div>`;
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
$("#btn-vanilla").onclick = async () => {
  log("launching vanilla…");
  await invoke("launch", { modded: false });
};
$("#btn-modded").onclick = async () => {
  log("launching modded (GDPatch staged, will clean up on exit)…");
  await invoke("launch", { modded: true });
};
listen("launch-log", (e) => log(e.payload));
listen("launch-done", (e) => {
  const p = e.payload;
  if (p.ok) log(`game exited cleanly (${p.runner})`);
  else log("LAUNCH FAILED: " + p.error);
  refreshAll();
});

$("#btn-restore").onclick = async () => {
  await invoke("restore_vanilla");
  log("game folder restored to vanilla");
  refreshAll();
};

/* ---------- go ---------- */
boot();
