"use strict";

const element = (id) => document.getElementById(id);
const message = element("message");
let importedConfig = null;
let status = { running: false, quests: [] };
let showAll = false;
let polling = false;
let rendered = "";

function notify(text, error = false) {
  message.textContent = text;
  message.classList.toggle("error", error);
}

async function invoke(command, args = {}) {
  if (!window.__TAURI__?.core?.invoke) {
    throw new Error("Open the installed Auto Quest app to connect to the runner.");
  }
  return window.__TAURI__.core.invoke(command, args);
}

function textNode(tag, text, className) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (className) node.className = className;
  return node;
}

function render() {
  element("run-state").textContent = status.running ? "Running" : "Stopped";
  element("run-state").classList.toggle("running", status.running);
  element("setup").hidden = status.running;
  element("session-controls").hidden = !status.running;
  const active = status.quests.filter((quest) => quest.active);
  element("quest-count").textContent = `${active.length} active`;
  const quests = showAll ? status.quests : active;
  const key = JSON.stringify([status.running, showAll, quests]);
  if (key === rendered) return;
  rendered = key;
  const list = element("quests");
  const focused = document.activeElement?.dataset?.control;
  const fragment = document.createDocumentFragment();
  for (const quest of quests) {
    const row = document.createElement("li");
    row.className = quest.completed ? "quest complete" : "quest";
    row.append(textNode("h3", quest.name));
    row.append(textNode("p", `${quest.account} · ${quest.reward}`, "meta"));
    const progress = document.createElement("progress");
    progress.max = quest.target;
    progress.value = quest.progress;
    progress.setAttribute("aria-label", quest.name);
    row.append(progress);
    const unit = quest.task.startsWith("ACHIEVEMENT") ? "milestones" : "seconds";
    row.append(textNode("p", `${Math.floor(quest.progress)} / ${Math.floor(quest.target)} ${unit}`, "progress-label"));
    row.append(textNode("p", quest.completed ? "Completed by Discord" : quest.paused ? "Paused" : quest.status, "status"));
    if (status.running && quest.active) {
      const actions = document.createElement("div");
      actions.className = "actions";
      const control = (label, launch) => {
        const button = textNode("button", label);
        button.type = "button";
        button.dataset.control = `${quest.number}-${launch}`;
        button.addEventListener("click", async () => {
          button.disabled = true;
          try {
            await invoke("control_quest", { number: quest.number, launch });
            notify(launch ? "Opening quest. Check the Discord account in the app that opens." : "Control sent to the runner.");
            await refresh();
          } catch (error) {
            notify(String(error.message ?? error), true);
          } finally {
            button.disabled = false;
          }
        });
        actions.append(button);
      };
      control(quest.paused ? "Resume" : "Pause", false);
      if (quest.can_launch) control("Open quest", true);
      row.append(actions);
    }
    fragment.append(row);
  }
  list.replaceChildren(fragment);
  if (focused) {
    [...list.querySelectorAll("button")].find((button) => button.dataset.control === focused)?.focus({ preventScroll: true });
  }
  element("empty").hidden = quests.length > 0;
  element("empty").textContent = status.running
    ? status.quests.length ? "No active quests. Choose All quests to see completed and expired quests." : "Connecting and scanning for quests…"
    : "Start the runner to scan for quests.";
}

async function refresh() {
  if (polling) return;
  polling = true;
  try {
    status = await invoke("runner_status");
    if (status.error) notify(status.error, true);
    render();
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    polling = false;
  }
}

element("config-file").addEventListener("change", async (event) => {
  importedConfig = null;
  const file = event.target.files?.[0];
  if (!file) return;
  try {
    if (file.size > 1024 * 1024) throw new Error("Choose a configuration smaller than 1 MB.");
    const config = JSON.parse((await file.text()).replace(/^\uFEFF/, ""));
    if (!config || Array.isArray(config) || typeof config !== "object") throw new Error("Choose a JSON configuration object.");
    importedConfig = config;
    element("token").value = "";
    element("token").setCustomValidity("");
    element("auto-accept").checked = config.AUTO_ACCEPT ?? true;
    element("auto-launch").checked = config.AUTO_LAUNCH ?? true;
    element("import-state").textContent = "Configuration imported for this run. Nothing is saved to the app.";
    notify("");
  } catch {
    element("import-state").textContent = "Import failed. Choose a valid Auto Quest JSON configuration.";
  } finally {
    event.target.value = "";
  }
});

element("token").addEventListener("input", () => {
  if (element("token").value) {
    importedConfig = null;
    element("import-state").textContent = "Using the session token entered above.";
  }
  element("token").setCustomValidity("");
});

element("start-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const token = element("token");
  if (!importedConfig && !token.value.trim()) {
    token.setCustomValidity("Enter your session token or import a configuration.");
    token.reportValidity();
    token.focus();
    return;
  }
  const config = { ...(importedConfig ?? { TOKENS: [token.value.trim()] }), AUTO_ACCEPT: element("auto-accept").checked, AUTO_LAUNCH: element("auto-launch").checked };
  element("start").disabled = true;
  try {
    await invoke("start_runner", { config });
    token.value = "";
    importedConfig = null;
    element("import-state").textContent = "No configuration imported.";
    notify("Runner started. Connecting to Discord…");
    await refresh();
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    element("start").disabled = false;
  }
});

element("stop").addEventListener("click", async () => {
  element("stop").disabled = true;
  try {
    await invoke("stop_runner");
    notify("Runner stopped. Enter your credentials again to start a new session.");
    await refresh();
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    element("stop").disabled = false;
  }
});

for (const [id, all] of [["filter-active", false], ["filter-all", true]]) {
  element(id).addEventListener("click", () => {
    showAll = all;
    element("filter-active").setAttribute("aria-pressed", String(!all));
    element("filter-all").setAttribute("aria-pressed", String(all));
    render();
  });
}
document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(); });
render();
refresh();
setInterval(() => { if (!document.hidden) refresh(); }, 2000);
