"use strict";

const element = (id) => document.getElementById(id);
const message = element("message");
let importedConfig = null;
let status = { running: false, quests: [] };
let showAll = false;
let polling = false;
let rendered = "";
let renderedLogs = "";
let busy = false;
let lastError = null;
let statusGeneration = 0;
const timings = [["poll-interval", "POLL_INTERVAL", 60], ["heartbeat-interval", "HEARTBEAT_INTERVAL", 20]];
const booleanSettings = [["auto-accept", "AUTO_ACCEPT", true], ["auto-launch", "AUTO_LAUNCH", true], ["log-progress", "LOG_PROGRESS", true], ["debug-mode", "DEBUG", false]];

function accountCards() {
  return [...document.querySelectorAll("[data-account-card]")];
}

function accountValues() {
  return accountCards().map((card) => {
    const token = card.querySelector(".account-token").value.trim();
    const country = card.querySelector(".account-country").value.trim();
    return country ? {token, country} : {token};
  });
}

function updateAccountCount() {
  const count = accountCards().length;
  element("account-count").textContent = `${count} ${count === 1 ? "account" : "accounts"}`;
}

function setTokenVisibility(input, button, show) {
  input.type = show ? "text" : "password";
  button.textContent = show ? "Hide token" : "Show token";
  button.setAttribute("aria-pressed", String(show));
}

function createAccountCard(index, account = {}) {
  const card = document.createElement("div");
  card.className = "account-card";
  card.dataset.accountCard = String(index);

  const heading = document.createElement("div");
  heading.className = "account-card-heading";
  heading.append(textNode("h3", `Account ${index}`), textNode("span", "In memory", "account-note"));

  const tokenId = index === 1 ? "token" : `token-${index}`;
  const tokenLabel = textNode("label", "Discord session token");
  tokenLabel.htmlFor = tokenId;
  const secret = document.createElement("div");
  secret.className = "secret-field";
  const token = document.createElement("input");
  token.id = tokenId;
  token.className = "account-token";
  token.name = `account_token_${index}`;
  token.type = "password";
  token.autocomplete = "current-password";
  token.autocorrect = "off";
  token.autocapitalize = "none";
  token.spellcheck = false;
  token.enterKeyHint = "next";
  token.required = true;
  token.value = account.token ?? "";
  token.setAttribute("aria-invalid", "false");
  const show = textNode("button", "Show", "secondary compact-button account-show");
  show.type = "button";
  show.setAttribute("aria-pressed", "false");
  show.setAttribute("aria-controls", tokenId);
  secret.append(token, show);

  const tokenHelp = textNode("p", index === 1 ? "Paste the current token from your own account. It is never saved in the app package." : "Paste the current token for this account.", "hint");
  tokenHelp.id = `token-help-${index}`;
  token.setAttribute("aria-describedby", tokenHelp.id);

  const countryId = `country-${index}`;
  const countryLabel = textNode("label", "Country code ");
  countryLabel.htmlFor = countryId;
  countryLabel.append(textNode("span", "optional", "optional"));
  const country = document.createElement("input");
  country.id = countryId;
  country.className = "account-country";
  country.name = `account_country_${index}`;
  country.type = "text";
  country.maxLength = 8;
  country.autocomplete = "country";
  country.autocorrect = "off";
  country.autocapitalize = "characters";
  country.spellcheck = false;
  country.placeholder = "e.g. US";
  country.value = account.country ?? "";
  const countryHelp = textNode("p", "Used for config compatibility. Mobile connections stay direct.", "hint");
  countryHelp.id = `country-help-${index}`;
  country.setAttribute("aria-describedby", countryHelp.id);

  const remove = textNode("button", `Remove account ${index}`, "secondary account-remove");
  remove.type = "button";
  remove.hidden = index === 1;

  card.append(heading, tokenLabel, secret, tokenHelp, countryLabel, country, countryHelp, remove);
  return card;
}

function renderAccounts(accounts) {
  const list = element("accounts-list");
  list.replaceChildren(...accounts.map((account, index) => createAccountCard(index + 1, account)));
  updateAccountCount();
}

function importedAccounts(config) {
  if (Array.isArray(config.ACCOUNTS)) {
    return config.ACCOUNTS.map((account) => {
      if (typeof account === "string") return {token: account};
      if (!account || typeof account !== "object" || typeof account.token !== "string") throw new Error("Invalid account entry.");
      return {token: account.token, ...(typeof account.country === "string" && account.country ? {country: account.country} : {})};
    });
  }
  if (Array.isArray(config.TOKENS)) return config.TOKENS.map((token) => {
    if (typeof token !== "string") throw new Error("Invalid token entry.");
    return {token};
  });
  if (typeof config.TOKEN_DISCORD === "string") return [{token: config.TOKEN_DISCORD}];
  throw new Error("No accounts found in configuration.");
}

function notify(text, error = false) {
  message.textContent = text;
  message.classList.toggle("error", error);
}

function maskToken(show = false) {
  setTokenVisibility(element("token"), element("show-token"), show);
}

function setBusy(value) {
  if (value) statusGeneration++;
  busy = value;
  for (const control of element("start-form").querySelectorAll("input, button")) control.disabled = value;
}

function configuration() {
  const config = {...(importedConfig ?? {})};
  const accounts = accountCards();
  let firstInvalid = null;
  for (const card of accounts) {
    const token = card.querySelector(".account-token");
    token.setCustomValidity(token.value.trim() ? "" : "Enter a token for this account.");
    token.setAttribute("aria-invalid", token.validity.customError ? "true" : "false");
    if (token.validity.customError && !firstInvalid) firstInvalid = token;
  }
  config.ACCOUNTS = accountValues();
  delete config.TOKENS;
  delete config.TOKEN_DISCORD;
  for (const [id, key] of timings) {
    const input = element(id);
    const seconds = input.valueAsNumber;
    input.setCustomValidity(Number.isFinite(seconds) && seconds > 0 ? "" : "Enter a number of seconds greater than zero.");
    config[key] = seconds;
  }
  for (const [id, key] of booleanSettings) config[key] = element(id).checked;
  const valid = element("start-form").reportValidity();
  if (!valid) firstInvalid?.focus();
  return valid ? config : null;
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

function renderDebugLogs() {
  const logs = (status.logs ?? []).slice(-200);
  const key = JSON.stringify(logs);
  const count = element("debug-count");
  count.textContent = `${logs.length} ${logs.length === 1 ? "entry" : "entries"}`;
  if (key === renderedLogs) return;
  renderedLogs = key;

  const viewport = element("debug-log");
  const atBottom = viewport.scrollHeight - viewport.scrollTop <= viewport.clientHeight + 8;
  const previousScrollTop = viewport.scrollTop;
  const entries = element("debug-entries");
  const fragment = document.createDocumentFragment();
  for (const entry of logs) {
    const row = document.createElement("li");
    const line = document.createElement("p");
    line.className = "debug-entry";
    line.append(
      textNode("time", String(entry.timestamp ?? "")),
      textNode("strong", String(entry.account ?? "")),
      textNode("span", String(entry.message ?? "")),
    );
    row.append(line);
    fragment.append(row);
  }
  entries.replaceChildren(fragment);
  element("debug-empty").hidden = logs.length > 0;
  viewport.scrollTop = atBottom ? viewport.scrollHeight : previousScrollTop;
}

function render() {
  renderDebugLogs();
  const scans = status.scans ?? [];
  const failed = scans.some(scan => scan.problem);
  const connected = scans.some(scan => scan.last_success != null && !scan.problem);
  let state = "Stopped";
  if (status.running) {
    state = connected ? "Connected" : "Connecting";
    if (failed || status.error) state = connected ? "Partial access" : "Scan failed";
  }
  element("run-state").textContent = state;
  element("run-state").classList.toggle("running", state === "Connected");
  const summary = scans.map((scan, index) => {
    const account = scans.length > 1 ? `Account ${index + 1}: ` : "";
    const last = scan.last_success == null ? "" : `Last successful scan: ${new Date(scan.last_success * 1000).toLocaleTimeString()}`;
    if (!status.running) return last ? account + last : "";
    const problem = scan.problem && !status.error?.includes(scan.problem) ? scan.problem : "";
    const detail = [problem, last].filter(Boolean).join(" · ");
    if (!detail && scan.problem) return "";
    return account + (detail || "Waiting for the first scan…");
  }).filter(Boolean).join("\n");
  const scanStatus = element("scan-status");
  if (scanStatus.textContent !== summary) scanStatus.textContent = summary;
  scanStatus.classList.toggle("error", status.running && failed);
  element("setup").hidden = status.running;
  element("session-controls").hidden = !status.running;
  const active = status.quests.filter((quest) => quest.active);
  element("quest-count").textContent = status.running && (!failed || connected) ? `${active.length} active` : status.quests.length ? "Saved results" : "0 active";
  const quests = showAll ? status.quests : active;
  const key = JSON.stringify([state, showAll, quests]);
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
  let empty = "Start the runner to scan for quests.";
  if (status.running) {
    if (failed || status.error) empty = "Some results are unavailable. Check the account status above.";
    else if (status.quests.length) empty = "No active quests. Choose All quests to see completed and expired quests.";
    else empty = connected ? "No quests returned by the last scan." : "Connecting and scanning for quests…";
  }
  element("empty").textContent = empty;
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

element("add-account").addEventListener("click", () => {
  if (busy) return;
  const accounts = [...accountValues(), {token: ""}];
  renderAccounts(accounts);
  const input = accountCards().at(-1)?.querySelector(".account-token");
  input?.focus();
});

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
    for (const [, key] of booleanSettings) {
      if (key in config && typeof config[key] !== "boolean") throw new Error("Invalid checkbox setting.");
    }
    const accounts = importedAccounts(config);
    if (!accounts.length) throw new Error("No accounts found in configuration.");
    importedConfig = config;
    renderAccounts(accounts);
    for (const [id, key, fallback] of timings) {
      element(id).value = config[key] ?? fallback;
      element(id).setCustomValidity("");
      element(id).setAttribute("aria-invalid", "false");
    }
    for (const [id, key, fallback] of booleanSettings) element(id).checked = config[key] ?? fallback;
    element("import-state").textContent = "Configuration imported for this run. Nothing is saved to the app.";
    notify("");
  } catch {
    element("import-state").textContent = "Import failed. Choose a valid Auto Quest JSON configuration.";
  } finally {
    event.target.value = "";
  }
});

document.addEventListener("input", (event) => {
  const input = event.target;
  if (!input.matches?.(".account-token, .account-country")) return;
  if (input.classList.contains("account-token")) {
    input.setCustomValidity("");
    input.setAttribute("aria-invalid", "false");
    if (!importedConfig && input.value) element("import-state").textContent = "Using session tokens entered above.";
  }
});

document.addEventListener("click", (event) => {
  const show = event.target.closest?.(".account-show");
  if (show) {
    const input = element(show.getAttribute("aria-controls"));
    setTokenVisibility(input, show, input.type === "password");
    return;
  }
  const remove = event.target.closest?.(".account-remove");
  if (remove) {
    const card = remove.closest("[data-account-card]");
    if (accountCards().length > 1) {
      const remaining = accountValues().filter((_, index) => String(index + 1) !== card.dataset.accountCard);
      renderAccounts(remaining);
    }
  }
});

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
  notify("Checking read-only access to the quest list…");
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
  const config = configuration();
  if (!config) return;
  setBusy(true);
  try {
    await invoke("start_runner", { config });
    renderAccounts(config.ACCOUNTS.map((account) => ({country: account.country ?? ""})));
    importedConfig = null;
    lastError = null;
    element("session-timing").textContent = `Scans every ${config.POLL_INTERVAL}s; heartbeats every ${config.HEARTBEAT_INTERVAL}s. Discord's cooldowns take priority.`;
    element("import-state").textContent = "No configuration imported.";
    notify("");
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

element("debug-clear").addEventListener("click", async () => {
  const button = element("debug-clear");
  if (button.disabled) return;
  button.disabled = true;
  statusGeneration++;
  try {
    await invoke("clear_debug_logs");
    status.logs = [];
    renderDebugLogs();
    notify("Debug console cleared.");
  } catch (error) {
    notify(String(error.message ?? error), true);
  } finally {
    button.disabled = false;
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
updateAccountCount();
document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(); });
render();
refresh();
setInterval(() => { if (!document.hidden) refresh(); }, 2000);
