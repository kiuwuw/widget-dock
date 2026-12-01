const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let dockData = {
  shortcuts: [],
  edge: "right",
  auto_start: true,
  projects_dir: "D:\\Projekan Ai",
  hidden_count: 0,
};

let isExpanded = false;
let collapseTimer = null;
let shrinkTimer = null;
let modalOpen = false;
let editingId = null; // null = adding new, string = editing existing
let contextTarget = null;

const body = document.body;
const edgeHandle = document.getElementById("edge-handle");
const dockPanel = document.getElementById("dock-panel");
const gridEl = document.getElementById("soundboard-grid");
const emptyEl = document.getElementById("empty-state");
const activeBadge = document.getElementById("active-badge");

const gridView = document.getElementById("grid-view");
const settingsView = document.getElementById("settings-view");
const editorView = document.getElementById("editor-view");
const contextMenu = document.getElementById("context-menu");

function computePanelHeight() {
  const count = Math.max(dockData.shortcuts.length, 2);
  const rows = Math.ceil(count / 2);
  // header (~48) + padding (24) + rows * 100
  const gridHeight = 76 + rows * 100;
  return Math.max(260, Math.min(560, gridHeight));
}

async function expandDock() {
  clearTimeout(collapseTimer);
  clearTimeout(shrinkTimer);
  if (isExpanded) {
    body.classList.remove("is-collapsed");
    body.classList.add("is-expanded");
    return;
  }
  isExpanded = true;
  await refreshData();
  const h = computePanelHeight();
  await invoke("set_dock_expanded", { expanded: true, height: h });
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      if (isExpanded) {
        body.classList.remove("is-collapsed");
        body.classList.add("is-expanded");
      }
    });
  });
}

function scheduleCollapse(delayMs = 320) {
  clearTimeout(collapseTimer);
  clearTimeout(shrinkTimer);
  if (modalOpen || !contextMenu.classList.contains("hidden")) return;
  collapseTimer = setTimeout(() => {
    if (modalOpen || !contextMenu.classList.contains("hidden")) return;
    isExpanded = false;
    body.classList.remove("is-expanded");
    body.classList.add("is-collapsed");
    shrinkTimer = setTimeout(async () => {
      if (!isExpanded) {
        await invoke("set_dock_expanded", { expanded: false, height: null });
      }
    }, 220);
  }, delayMs);
}

async function refreshData() {
  try {
    dockData = await invoke("get_dock_data");
    applyEdgeClass(dockData.edge);
    renderGrid();
    syncSettingsUI();
  } catch (err) {
    console.error("Failed to refresh dock data:", err);
  }
}

function applyEdgeClass(edge) {
  body.classList.remove("edge-left", "edge-right");
  body.classList.add(edge === "left" ? "edge-left" : "edge-right");
}

function renderGrid() {
  gridEl.innerHTML = "";
  const items = dockData.shortcuts || [];
  const runningCount = items.filter((i) => i.running).length;

  if (runningCount > 0) {
    activeBadge.textContent = `${runningCount} aktif`;
    activeBadge.classList.remove("hidden");
  } else {
    activeBadge.classList.add("hidden");
  }

  if (items.length === 0) {
    emptyEl.classList.remove("hidden");
    return;
  }
  emptyEl.classList.add("hidden");

  for (const item of items) {
    const tile = document.createElement("div");
    tile.className = `pad-tile${item.running ? " is-running" : ""}`;
    tile.style.setProperty("--pad-accent", item.accent || "#1db954");
    tile.title = `${item.name}\n${item.exe_path}${item.running ? "\n(Sedang berjalan — klik untuk fokus)" : ""}`;

    const top = document.createElement("div");
    top.className = "pad-top";

    let iconEl;
    if (item.icon_url) {
      iconEl = document.createElement("img");
      iconEl.className = "pad-icon-img";
      iconEl.src = item.icon_url;
      iconEl.alt = item.name;
      iconEl.draggable = false;
      iconEl.onerror = () => {
        const fallback = document.createElement("span");
        fallback.className = "pad-icon";
        fallback.textContent = item.icon || "⚡";
        iconEl.replaceWith(fallback);
      };
    } else {
      iconEl = document.createElement("span");
      iconEl.className = "pad-icon";
      iconEl.textContent = item.icon || "⚡";
    }

    const badges = document.createElement("div");
    badges.className = "pad-badges";
    if (item.pinned) {
      const pin = document.createElement("span");
      pin.className = "pin-mark";
      pin.textContent = "📌";
      badges.appendChild(pin);
    }
    const dot = document.createElement("span");
    dot.className = "status-dot";
    badges.appendChild(dot);

    top.appendChild(iconEl);
    top.appendChild(badges);

    const killBtn = document.createElement("button");
    killBtn.className = "kill-btn";
    killBtn.textContent = "✕";
    killBtn.title = "Tutup proses";
    killBtn.addEventListener("click", async (e) => {
      e.stopPropagation();
      await invoke("kill_running_app", { exePath: item.exe_path });
      setTimeout(refreshData, 220);
    });

    const label = document.createElement("div");
    label.className = "pad-label";
    label.textContent = item.name;

    tile.appendChild(top);
    tile.appendChild(killBtn);
    tile.appendChild(label);

    tile.addEventListener("click", async () => {
      hideContextMenu();
      await invoke("launch_or_focus_app", { exePath: item.exe_path });
      setTimeout(refreshData, 350);
    });

    tile.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      showContextMenu(e.clientX, e.clientY, item);
    });

    gridEl.appendChild(tile);
  }
}

function syncSettingsUI() {
  document.getElementById("edge-left").classList.toggle("active", dockData.edge === "left");
  document.getElementById("edge-right").classList.toggle("active", dockData.edge !== "left");
  document.getElementById("toggle-autostart").checked = !!dockData.auto_start;
  document.getElementById("projects-dir-label").textContent = dockData.projects_dir;

  const unhideBtn = document.getElementById("btn-unhide-all");
  const hiddenCount = document.getElementById("hidden-count");
  if (dockData.hidden_count > 0) {
    hiddenCount.textContent = dockData.hidden_count;
    unhideBtn.classList.remove("hidden");
  } else {
    unhideBtn.classList.add("hidden");
  }
}

function showView(viewName) {
  gridView.classList.toggle("hidden", viewName !== "grid");
  settingsView.classList.toggle("hidden", viewName !== "settings");
  editorView.classList.toggle("hidden", viewName !== "editor");
  modalOpen = viewName !== "grid";
  if (isExpanded) {
    const h = viewName === "grid" ? computePanelHeight() : 320;
    invoke("set_dock_expanded", { expanded: true, height: h });
  }
}

function showContextMenu(x, y, item) {
  contextTarget = item;
  const killItem = contextMenu.querySelector('[data-action="kill"]');
  const pinItem = contextMenu.querySelector('[data-action="pin"]');
  const hideItem = contextMenu.querySelector('[data-action="hide"]');

  killItem.classList.toggle("hidden", !item.running);
  pinItem.textContent = item.pinned ? "Lepas Pin" : "Pin ke Atas";
  hideItem.textContent = item.is_custom ? "Hapus Shortcut" : "Sembunyikan";

  contextMenu.classList.remove("hidden");
  const maxX = window.innerWidth - 156;
  const maxY = window.innerHeight - 170;
  contextMenu.style.left = `${Math.max(8, Math.min(x, maxX))}px`;
  contextMenu.style.top = `${Math.max(8, Math.min(y, maxY))}px`;
}

function hideContextMenu() {
  contextMenu.classList.add("hidden");
  contextTarget = null;
}

// ===== Event Listeners =====
edgeHandle.addEventListener("mouseenter", expandDock);
edgeHandle.addEventListener("click", expandDock);

dockPanel.addEventListener("mouseenter", () => {
  clearTimeout(collapseTimer);
  clearTimeout(shrinkTimer);
  if (isExpanded) {
    body.classList.remove("is-collapsed");
    body.classList.add("is-expanded");
  }
});
document.documentElement.addEventListener("mouseleave", () => scheduleCollapse(280));

document.addEventListener("click", (e) => {
  if (!contextMenu.contains(e.target)) {
    hideContextMenu();
  }
});

document.getElementById("btn-rescan").addEventListener("click", refreshData);

document.getElementById("btn-settings").addEventListener("click", () => {
  hideContextMenu();
  showView(settingsView.classList.contains("hidden") ? "settings" : "grid");
});

document.getElementById("btn-close-settings").addEventListener("click", () => showView("grid"));

document.getElementById("edge-left").addEventListener("click", async () => {
  await invoke("update_settings", { edge: "left", autoStart: null });
  await refreshData();
});

document.getElementById("edge-right").addEventListener("click", async () => {
  await invoke("update_settings", { edge: "right", autoStart: null });
  await refreshData();
});

document.getElementById("toggle-autostart").addEventListener("change", async (e) => {
  await invoke("update_settings", { edge: null, autoStart: e.target.checked });
  await refreshData();
});

document.getElementById("btn-unhide-all").addEventListener("click", async () => {
  await invoke("unhide_all_apps");
  await refreshData();
});

// Add / Edit Editor
document.getElementById("btn-add").addEventListener("click", () => {
  hideContextMenu();
  editingId = null;
  document.getElementById("editor-title").textContent = "Tambah Shortcut";
  document.getElementById("exe-picker-group").classList.remove("hidden");
  document.getElementById("input-exe").value = "";
  document.getElementById("input-icon").value = "🚀";
  document.getElementById("input-name").value = "";
  showView("editor");
});

document.getElementById("btn-cancel-editor").addEventListener("click", () => showView("grid"));

document.getElementById("btn-browse-exe").addEventListener("click", async () => {
  const path = await invoke("pick_exe_dialog");
  if (path) {
    document.getElementById("input-exe").value = path;
    const nameInput = document.getElementById("input-name");
    if (!nameInput.value.trim()) {
      const base = path.split(/[/\\]/).pop().replace(/\.exe$/i, "");
      nameInput.value = base;
    }
  }
});

document.getElementById("btn-save-editor").addEventListener("click", async () => {
  const icon = document.getElementById("input-icon").value.trim() || "🚀";
  const name = document.getElementById("input-name").value.trim();

  if (editingId) {
    await invoke("update_app_meta", { id: editingId, name, icon });
  } else {
    const exePath = document.getElementById("input-exe").value.trim();
    if (!exePath) return;
    await invoke("add_custom_app", { name: name || "App", icon, exePath });
  }
  showView("grid");
  await refreshData();
});

// Context Menu Actions
contextMenu.addEventListener("click", async (e) => {
  const btn = e.target.closest("button");
  if (!btn || !contextTarget) return;
  const action = btn.dataset.action;
  const item = contextTarget;
  hideContextMenu();

  if (action === "launch") {
    await invoke("launch_or_focus_app", { exePath: item.exe_path });
    setTimeout(refreshData, 350);
  } else if (action === "kill") {
    await invoke("kill_running_app", { exePath: item.exe_path });
    setTimeout(refreshData, 220);
  } else if (action === "pin") {
    await invoke("toggle_pin_app", { id: item.id });
    await refreshData();
  } else if (action === "edit") {
    editingId = item.id;
    document.getElementById("editor-title").textContent = "Ubah Nama & Ikon";
    document.getElementById("exe-picker-group").classList.add("hidden");
    document.getElementById("input-icon").value = item.icon;
    document.getElementById("input-name").value = item.name;
    showView("editor");
  } else if (action === "folder") {
    await invoke("open_project_folder", { exePath: item.exe_path });
  } else if (action === "hide") {
    if (item.is_custom) {
      await invoke("remove_custom_app", { id: item.id });
    } else {
      await invoke("hide_app", { id: item.id });
    }
    await refreshData();
  }
});

// Tray Events
listen("tray-toggle", () => {
  if (isExpanded) {
    scheduleCollapse(10);
  } else {
    expandDock();
  }
});

listen("tray-rescan", refreshData);

// Periodic status refresh while expanded
setInterval(() => {
  if (isExpanded) refreshData();
}, 2000);

// Initial load
refreshData();
