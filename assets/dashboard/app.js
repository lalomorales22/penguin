const $ = (id) => document.getElementById(id);

const statusText = $("statusText");
const uptimeText = $("uptimeText");
const activeRunsText = $("activeRunsText");
const runsCount = $("runsCount");
const inboxCount = $("inboxCount");
const memoryCount = $("memoryCount");
const logsCount = $("logsCount");
const runsList = $("runsList");
const inboxList = $("inboxList");
const memoryList = $("memoryList");
const logsList = $("logsList");
const refreshText = $("refreshText");

const searchInput = $("searchInput");
const searchMode = $("searchMode");
const searchButton = $("searchButton");
const askInput = $("askInput");
const askButton = $("askButton");
const hatchNameInput = $("hatchNameInput");
const hatchDescriptionInput = $("hatchDescriptionInput");
const hatchButton = $("hatchButton");
const runTaskInput = $("runTaskInput");
const runModeSelect = $("runModeSelect");
const runStartButton = $("runStartButton");
const preenButton = $("preenButton");
const commandResult = $("commandResult");
const ollamaModelSelect = $("ollamaModelSelect");
const refreshModelsButton = $("refreshModelsButton");
const connectModelButton = $("connectModelButton");
const ollamaStatusText = $("ollamaStatusText");

let activeOllamaModel = "";

async function fetchJson(path, options) {
  const res = await fetch(path, options);
  if (!res.ok) {
    const text = await res.text();
    throw new Error(text || `Request failed: ${res.status}`);
  }
  return res.json();
}

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#039;");
}

function formatTs(ts) {
  if (!ts) return "--";
  return new Date(ts * 1000).toLocaleTimeString();
}

function formatUptime(seconds) {
  if (seconds === undefined || seconds === null) return "--";
  const hrs = Math.floor(seconds / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  return `${hrs}h ${mins}m`;
}

function renderEmpty(target, label) {
  target.innerHTML = `<div class="list-item"><span>${label}</span></div>`;
}

function renderRuns(runs) {
  runsCount.textContent = runs.length;
  if (!runs.length) {
    renderEmpty(runsList, "No runs yet.");
    return;
  }
  runsList.innerHTML = runs
    .slice(0, 8)
    .map((run) => {
      const task = escapeHtml(run.task || "untitled");
      return `<div class="list-item">
        <strong>${task}</strong>
        <span>status: ${run.status}</span>
        <span>loops: ${run.loop_count}</span>
      </div>`;
    })
    .join("");
}

function renderInbox(messages) {
  inboxCount.textContent = messages.length;
  if (!messages.length) {
    renderEmpty(inboxList, "Inbox is empty.");
    return;
  }
  inboxList.innerHTML = messages
    .slice(0, 8)
    .map((msg) => {
      const from = escapeHtml(msg.from || msg.to || "unknown");
      const text = escapeHtml(msg.message || "");
      return `<div class="list-item">
        <strong>${from}</strong>
        <span>${text}</span>
        <span>${msg.channel} · ${formatTs(msg.created_at)}</span>
      </div>`;
    })
    .join("");
}

function renderMemory(items, label) {
  memoryCount.textContent = items.length;
  if (!items.length) {
    renderEmpty(memoryList, label || "No memory items yet.");
    return;
  }
  memoryList.innerHTML = items
    .slice(0, 8)
    .map((item) => {
      const path = escapeHtml(item.source_path || "unknown");
      const preview = escapeHtml(item.preview || "");
      const type = escapeHtml(item.source_type || "file");
      return `<div class="list-item">
        <strong>${path}</strong>
        <span>${preview}</span>
        <span>${type} · chunk ${item.chunk_index}</span>
      </div>`;
    })
    .join("");
}

function renderAsk(answer) {
  const sources = answer.sources || [];
  memoryList.innerHTML = `
    <div class="list-item">
      <strong>Answer</strong>
      <span>${escapeHtml(answer.answer || "No answer.")}</span>
    </div>
    ${sources
      .map((source) => {
        return `<div class="list-item">
          <strong>${escapeHtml(source.source_path || "source")}</strong>
          <span>${escapeHtml(source.preview || "")}</span>
          <span>score ${source.score?.toFixed(2) ?? "0.00"} · chunk ${
          source.chunk_index
        }</span>
        </div>`;
      })
      .join("")}
  `;
}

function renderLogs(logs) {
  logsCount.textContent = logs.length;
  if (!logs.length) {
    renderEmpty(logsList, "No logs yet.");
    return;
  }
  logsList.innerHTML = logs
    .slice(0, 10)
    .map((log) => {
      return `<div class="list-item">
        <strong>${escapeHtml(log.event)}</strong>
        <span>${formatTs(log.ts)}</span>
      </div>`;
    })
    .join("");
}

function setResult(target, text, error = false) {
  if (!target) return;
  target.textContent = text;
  target.classList.toggle("error", error);
}

async function refresh() {
  try {
    const [status, runs, inbox, memory, logs] = await Promise.all([
      fetchJson("/v1/system/status"),
      fetchJson("/v1/runs"),
      fetchJson("/v1/messages/inbox?limit=8"),
      fetchJson("/v1/knowledge/recent?limit=8"),
      fetchJson("/v1/logs?limit=10"),
    ]);

    statusText.textContent = status.status;
    uptimeText.textContent = formatUptime(status.uptime_sec);
    activeRunsText.textContent = status.active_sessions;

    renderRuns(runs.runs || []);
    renderInbox(inbox.messages || []);
    renderMemory(memory.items || []);
    renderLogs(logs.logs || []);

    refreshText.textContent = `Last refresh: ${new Date().toLocaleTimeString()}`;
  } catch (error) {
    statusText.textContent = "offline";
  }
}

async function runSearch() {
  const query = searchInput.value.trim();
  if (!query) {
    return;
  }
  const mode = searchMode.value;
  try {
    const response = await fetchJson("/v1/knowledge/search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ query, mode, limit: 8 }),
    });
    renderMemory(response.results || [], "No matches found.");
  } catch (error) {
    renderEmpty(memoryList, "Search failed.");
  }
}

async function runAsk() {
  const question = askInput.value.trim();
  if (!question) {
    return;
  }
  const model = ollamaModelSelect.value || activeOllamaModel;
  const payload = { question, top_k: 3, mode: model ? "ollama" : "rag" };
  if (model) {
    payload.model = model;
    payload.provider = "ollama";
  }
  try {
    const response = await fetchJson("/v1/knowledge/ask", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    renderAsk(response);
  } catch (error) {
    renderEmpty(memoryList, "Ask failed.");
  }
}

async function runHatch() {
  const payload = {
    mode: "interactive",
    checks: [],
  };
  const name = hatchNameInput.value.trim();
  const description = hatchDescriptionInput.value.trim();
  if (name) payload.name = name;
  if (description) payload.description = description;

  try {
    const response = await fetchJson("/v1/setup/init", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    setResult(
      commandResult,
      `Hatch complete: ${response.workspace?.name || "workspace"} ready.`
    );
    refresh();
  } catch (error) {
    setResult(commandResult, "Hatch failed. Check gateway logs.", true);
  }
}

async function runPreen() {
  try {
    const response = await fetchJson("/v1/system/doctor", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ checks: [] }),
    });
    const failing = (response.results || []).filter((item) => item.status !== "ok");
    if (failing.length) {
      setResult(
        commandResult,
        `Preen found ${failing.length} warning(s): ${failing
          .map((item) => item.name)
          .join(", ")}`,
        true
      );
    } else {
      setResult(commandResult, "Preen passed: all health checks ok.");
    }
  } catch (error) {
    setResult(commandResult, "Preen failed. Check gateway logs.", true);
  }
}

async function runSlideStart() {
  const task = runTaskInput.value.trim();
  if (!task) {
    setResult(commandResult, "Slide start needs a task description.", true);
    return;
  }
  try {
    const response = await fetchJson("/v1/runs", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        task,
        mode: runModeSelect.value || "autonomous",
      }),
    });
    setResult(commandResult, `Run started: ${response.id}`);
    runTaskInput.value = "";
    refresh();
  } catch (error) {
    setResult(commandResult, "Slide start failed. Check gateway logs.", true);
  }
}

function setOllamaStatus(text, isError = false) {
  setResult(ollamaStatusText, text, isError);
}

function renderOllamaModels(models, selectedModel) {
  ollamaModelSelect.innerHTML = "";
  if (!models.length) {
    ollamaModelSelect.innerHTML = '<option value="">No local models found</option>';
    return;
  }
  for (const model of models) {
    const option = document.createElement("option");
    option.value = model.name;
    option.textContent = model.name;
    ollamaModelSelect.appendChild(option);
  }
  if (selectedModel && models.some((item) => item.name === selectedModel)) {
    ollamaModelSelect.value = selectedModel;
    activeOllamaModel = selectedModel;
  }
}

async function loadOllamaModels() {
  try {
    const response = await fetchJson("/v1/local-ai/ollama/models");
    renderOllamaModels(response.models || [], response.selected_model || "");

    if (response.status !== "ok") {
      setOllamaStatus(
        `Ollama unavailable (${response.details || "unknown issue"}).`,
        true
      );
    } else if ((response.models || []).length === 0) {
      setOllamaStatus(
        `Ollama reachable at ${response.endpoint}, but no models are installed.`
      );
    } else if (response.selected_model) {
      activeOllamaModel = response.selected_model;
      setOllamaStatus(
        `Connected to ${response.selected_model} at ${response.endpoint}.`
      );
    } else {
      setOllamaStatus(
        `Ollama ready at ${response.endpoint}. Select a model to connect.`
      );
    }
  } catch (error) {
    setOllamaStatus("Unable to reach local Ollama endpoint.", true);
  }
}

async function connectOllamaModel() {
  const model = ollamaModelSelect.value;
  if (!model) {
    setOllamaStatus("Select a model before connecting.", true);
    return;
  }

  try {
    const response = await fetchJson("/v1/local-ai/ollama/select", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model }),
    });
    activeOllamaModel = response.selected_model;
    setOllamaStatus(`Connected model: ${response.selected_model}.`);
  } catch (error) {
    setOllamaStatus("Failed to select Ollama model.", true);
  }
}

searchButton.addEventListener("click", runSearch);
askButton.addEventListener("click", runAsk);
hatchButton.addEventListener("click", runHatch);
preenButton.addEventListener("click", runPreen);
runStartButton.addEventListener("click", runSlideStart);
refreshModelsButton.addEventListener("click", loadOllamaModels);
connectModelButton.addEventListener("click", connectOllamaModel);
searchInput.addEventListener("keydown", (event) => {
  if (event.key === "Enter") runSearch();
});
askInput.addEventListener("keydown", (event) => {
  if (event.key === "Enter") runAsk();
});
runTaskInput.addEventListener("keydown", (event) => {
  if (event.key === "Enter") runSlideStart();
});

refresh();
loadOllamaModels();
setInterval(refresh, 6000);
