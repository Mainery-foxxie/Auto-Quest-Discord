"use strict";

const element = (id) => document.getElementById(id);
const message = element("message");
let importedConfig = null;
let status = { running: false, quests: [] };
let showAll = false;
let polling = false;
let rendered = "";
let busy = false;
let lastError = null;
let statusGeneration = 0;
const timings = [["poll-interval", "POLL_INTERVAL", 60], ["heartbeat-interval", "HEARTBEAT_INTERVAL", 20]];

function notify(text, error = false) {
  message.textContent = text;
  message.classList.toggle("error", error);
}

function maskToken(show = false) {
  element("token").type = show ? "text" : "password";
  element("show-token").textContent = show ? "Hide token" : "Show token";
  element("show-token").setAttribute("aria-pressed", String(show));
}

function setBusy(value) {
  if (value) statusGeneration++;
  busy = value;
  for (const control of element("start-form").querySelectorAll("input, button")) control.disabled = value;
}

function configuration() {
  const token = element("token");
  if (!importedConfig && !token.value.trim()) {
    token.setCustomValidity("Enter your session token or import a configuration.");
  }
  const config = { ...(importedConfig ?? { TOKENS: [token.value.trim()] }), AUTO_ACCEPT: element("auto-accept").checked, AUTO_LAUNCH: element("auto-launch").checked };
  for (const [id, key] of timings) {
    const input = element(id);
    const seconds = input.valueAsNumber;
    input.setCustomValidity(Number.isFinite(seconds) && seconds > 0 ? "" : "Enter a number of seconds greater than zero.");
    config[key] = seconds;
  }
  return element("start-form").reportValidity() ? config : null;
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
  element("quest-count").textContent = status.running ? `${active.length} active` : status.quests.length ? "Saved results" : "0 active";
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
    row.append(textNode("p", quest.completed ? "Completed by Discord" : quest.stopped ? "Saved result · Account stopped" : !status.running ? "Saved result · Runner stopped" : quest.paused ? "Paused" : quest.status, "status"));
    if (status.running && quest.active && !quest.stopped) {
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
  if (polling || busy) return;
  polling = true;
  const generation = statusGeneration;
  try {
    const nextStatus = await invoke("runner_status");
    if (generation !== statusGeneration) return;
    status = nextStatus;
    if (status.error && status.error !== lastError) notify(status.error, true);
    if (!status.error && lastError && message.classList.contains("error") && message.textContent === lastError) notify("");
    lastError = status.error ?? null;
    render();
  } catch (error) {
    if (generation === statusGeneration) notify(String(error.message ?? error), true);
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
    for (const [, key] of timings) {
      if (key in config && (typeof config[key] !== "number" || !Number.isFinite(config[key]) || config[key] <= 0)) throw new Error("Invalid timing setting.");
    }
    for (const key of ["AUTO_ACCEPT", "AUTO_LAUNCH"]) {
      if (key in config && typeof config[key] !== "boolean") throw new Error("Invalid checkbox setting.");
    }
    importedConfig = config;
    element("token").value = "";
    element("token").setCustomValidity("");
    element("token").setAttribute("aria-invalid", "false");
    maskToken();
    for (const [id, key, fallback] of timings) {
      element(id).value = config[key] ?? fallback;
      element(id).setCustomValidity("");
      element(id).setAttribute("aria-invalid", "false");
    }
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
  element("token").setAttribute("aria-invalid", "false");
});

element("show-token").addEventListener("click", () => maskToken(element("token").type === "password"));
for (const [id] of timings) {
  element(id).addEventListener("input", () => {
    element(id).setCustomValidity("");
    element(id).setAttribute("aria-invalid", "false");
  });
}
element("start-form").addEventListener("invalid", (event) => {
  event.target.setAttribute("aria-invalid", "true");
  if (event.target.closest("details")) element("settings").open = true;
}, true);

element("check-connection").addEventListener("click", async () => {
  if (busy) return;
  const config = configuration();
  if (!config) return;
  setBusy(true);
  notify("Checking login and quest access…");
  try {
    const checks = await invoke("check_connection", { config });
    notify(checks.map((check) => check.message.startsWith(`${check.account}: `)
      ? check.message
      : `${check.account}: ${check.message}`).join("\n"), checks.some((check) => !check.ok));
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    setBusy(false);
  }
});

element("start-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (busy) return;
  const token = element("token");
  const config = configuration();
  if (!config) return;
  setBusy(true);
  try {
    await invoke("start_runner", { config });
    token.value = "";
    maskToken();
    importedConfig = null;
    lastError = null;
    element("session-timing").textContent = `Scans every ${config.POLL_INTERVAL}s; heartbeats every ${config.HEARTBEAT_INTERVAL}s. Discord's cooldowns take priority.`;
    element("import-state").textContent = "No configuration imported.";
    notify("Runner started. Connecting to Discord…");
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    setBusy(false);
    await refresh();
  }
});

element("stop").addEventListener("click", async () => {
  statusGeneration++;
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
