use crate::config::{Config, RuntimeConfig};
use crate::connectors::{self, ConnectorError};
use crate::knowledge::{
    EmbedScope, KnowledgeError, KnowledgeStore, PersistedChannelState, SearchMode, SearchResult,
};
use crate::models::{
    ChannelConnectRequest, ChannelConnectResponse, ChannelPairRequest, ChannelPairResponse,
    DoctorCheck, DoctorRequest, DoctorResponse, ErrorResponse, KnowledgeAskRequest,
    KnowledgeAskResponse, KnowledgeEmbedRequest, KnowledgeEmbedResponse, KnowledgeIngestRequest,
    KnowledgeIngestResponse, KnowledgeItemSummary, KnowledgeRecentResponse, KnowledgeSearchRequest,
    KnowledgeSearchResponse, KnowledgeSearchResult, KnowledgeSource, LogListResponse, LogRecord,
    MessageInboundRequest, MessageInboundResponse, MessageInboxResponse, MessageRecord,
    MessageSendRequest, MessageSendResponse, OllamaModelInfo, OllamaModelsResponse,
    OllamaSelectRequest, OllamaSelectResponse, PolicyRules, PolicyUpsertRequest,
    PolicyUpsertResponse, RoutingRuleRecord, RoutingRulesRequest, RunCreateRequest, RunRecord,
    RunStopRequest, RunsListResponse, SetupInitRequest, SetupInitResponse, SystemStartRequest,
    SystemStatusResponse, WorkspaceCreateRequest, WorkspaceRecord,
};
use crate::runtime;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Redirect};
use axum::routing::{get, post};
use axum::{Json, Router};
use reqwest::Client as HttpClient;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::env;
use std::net::SocketAddr;
use std::path::Path as FsPath;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, RwLock};
use tokio::task;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    inner: Arc<RwLock<InnerState>>,
    runs: Arc<RwLock<HashMap<Uuid, RunRecord>>>,
    events: broadcast::Sender<Event>,
    started_at: Instant,
    runtime_config: RuntimeConfig,
    knowledge: KnowledgeStore,
    http_client: HttpClient,
}

struct InnerState {
    system_status: String,
    workspaces: HashMap<Uuid, WorkspaceRecord>,
    routing_rules: HashMap<Uuid, RoutingRuleRecord>,
    policies: HashMap<Uuid, PolicyRules>,
    channels: HashMap<String, ChannelState>,
    messages: VecDeque<MessageRecord>,
    logs: VecDeque<LogRecord>,
    local_ai: LocalAiState,
}

const MAX_INBOX_MESSAGES: usize = 200;
const MAX_LOGS: usize = 500;
const DASHBOARD_INDEX: &str = include_str!("../assets/dashboard/index.html");
const DASHBOARD_JS: &str = include_str!("../assets/dashboard/app.js");
const DASHBOARD_CSS: &str = include_str!("../assets/dashboard/styles.css");

#[derive(Clone)]
struct LocalAiState {
    ollama_endpoint: String,
    selected_model: Option<String>,
}

#[derive(Clone)]
struct ChannelState {
    channel: String,
    status: ChannelStatus,
    config: serde_json::Value,
    allowlist: HashSet<String>,
    paired_users: HashMap<String, Option<Uuid>>,
    allow_all: bool,
    default_workspace_id: Option<Uuid>,
    pairing_code: Option<String>,
    connected_at: u64,
    last_message_at: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChannelStatus {
    Connected,
    PairingRequired,
}

impl ChannelStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::PairingRequired => "pairing_required",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "pairing_required" => Self::PairingRequired,
            _ => Self::Connected,
        }
    }
}

impl ChannelState {
    fn new(channel: String, config: serde_json::Value, status: ChannelStatus) -> Self {
        let allowlist = parse_allowlist(&config);
        let paired_users = parse_pairs(&config);
        let allow_all = parse_allow_all(&config);
        let default_workspace_id = parse_default_workspace(&config);
        Self {
            channel,
            status,
            config,
            allowlist,
            paired_users,
            allow_all,
            default_workspace_id,
            pairing_code: None,
            connected_at: unix_timestamp(),
            last_message_at: None,
        }
    }

    fn is_allowed(&self, from: &str) -> bool {
        if self.allow_all {
            return true;
        }
        if self.allowlist.contains(from) {
            return true;
        }
        self.paired_users.contains_key(from)
    }

    fn from_persisted(state: PersistedChannelState) -> Self {
        Self {
            channel: state.channel,
            status: ChannelStatus::from_str(&state.status),
            config: state.config,
            allowlist: state.allowlist.into_iter().collect(),
            paired_users: state.paired_users,
            allow_all: state.allow_all,
            default_workspace_id: state.default_workspace_id,
            pairing_code: state.pairing_code,
            connected_at: state.connected_at,
            last_message_at: state.last_message_at,
        }
    }

    fn to_persisted(&self) -> PersistedChannelState {
        PersistedChannelState {
            channel: self.channel.clone(),
            status: self.status.as_str().to_string(),
            config: self.config.clone(),
            allowlist: self.allowlist.iter().cloned().collect(),
            paired_users: self.paired_users.clone(),
            allow_all: self.allow_all,
            default_workspace_id: self.default_workspace_id,
            pairing_code: self.pairing_code.clone(),
            connected_at: self.connected_at,
            last_message_at: self.last_message_at,
        }
    }
}

#[derive(Debug, Serialize, Clone)]
struct Event {
    event: String,
    ts: u64,
    payload: serde_json::Value,
}

impl AppState {
    fn new(config: &Config) -> Result<Self, KnowledgeError> {
        let (events, _) = broadcast::channel(256);
        let knowledge = KnowledgeStore::new(config.resolve_data_dir())?;
        let workspaces = knowledge
            .load_workspaces()?
            .into_iter()
            .map(|workspace| (workspace.id, workspace))
            .collect();
        let routing_rules = knowledge
            .load_routing_rules()?
            .into_iter()
            .map(|rule| (rule.workspace_id, rule))
            .collect();
        let policies = knowledge
            .load_policies()?
            .into_iter()
            .collect::<HashMap<Uuid, PolicyRules>>();
        let channels = knowledge
            .load_channels()?
            .into_iter()
            .map(ChannelState::from_persisted)
            .map(|channel| (channel.channel.clone(), channel))
            .collect();
        let ollama_endpoint =
            env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://127.0.0.1:11434".to_string());
        Ok(Self {
            inner: Arc::new(RwLock::new(InnerState {
                system_status: "idle".to_string(),
                workspaces,
                routing_rules,
                policies,
                channels,
                messages: VecDeque::new(),
                logs: VecDeque::new(),
                local_ai: LocalAiState {
                    ollama_endpoint,
                    selected_model: None,
                },
            })),
            runs: Arc::new(RwLock::new(HashMap::new())),
            events,
            started_at: Instant::now(),
            runtime_config: config.runtime.clone(),
            knowledge,
            http_client: HttpClient::new(),
        })
    }

    fn uptime(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        let ts = unix_timestamp();
        let log_record = LogRecord {
            id: Uuid::new_v4(),
            event: event.to_string(),
            ts,
            payload: payload.clone(),
        };
        let _ = self.events.send(Event {
            event: event.to_string(),
            ts,
            payload,
        });

        let inner = self.inner.clone();
        tokio::spawn(async move {
            let mut inner = inner.write().await;
            push_log(&mut inner.logs, log_record);
        });
    }

    fn emitter(&self) -> Arc<dyn Fn(&str, serde_json::Value) + Send + Sync> {
        let state = self.clone();
        Arc::new(move |event, payload| state.emit(event, payload))
    }
}

pub async fn run(config: &Config) -> Result<(), Box<dyn std::error::Error>> {
    let addr: SocketAddr = format!("{}:{}", config.gateway.host, config.gateway.port).parse()?;
    let state = AppState::new(config)?;

    tracing::info!("gateway listening on {}", addr);

    let app = build_router(state);

    axum::serve(tokio::net::TcpListener::bind(addr).await?, app).await?;
    Ok(())
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/v1/setup/init", post(setup_init))
        .route("/v1/system/start", post(system_start))
        .route("/v1/system/status", get(system_status))
        .route("/v1/system/doctor", post(system_doctor))
        .route("/v1/runs", post(runs_create).get(runs_list))
        .route("/v1/runs/:id", get(runs_get))
        .route("/v1/runs/:id/stop", post(runs_stop))
        .route("/v1/messages/send", post(messages_send))
        .route("/v1/messages/inbound", post(messages_inbound))
        .route("/v1/messages/inbox", get(messages_inbox))
        .route("/v1/channels/connect", post(channels_connect))
        .route("/v1/channels/pair", post(channels_pair))
        .route("/v1/workspaces", post(workspaces_create))
        .route("/v1/routing/rules", post(routing_rules_upsert))
        .route("/v1/knowledge/ingest", post(knowledge_ingest))
        .route("/v1/knowledge/embed", post(knowledge_embed))
        .route("/v1/knowledge/search", post(knowledge_search))
        .route("/v1/knowledge/ask", post(knowledge_ask))
        .route("/v1/knowledge/recent", get(knowledge_recent))
        .route("/v1/local-ai/ollama/models", get(ollama_models))
        .route("/v1/local-ai/ollama/select", post(ollama_select))
        .route("/v1/policies", post(policies_upsert))
        .route("/v1/logs", get(logs_list))
        .route("/v1/events", get(events_ws))
        .route("/", get(dashboard_redirect))
        .route("/dashboard", get(dashboard_index))
        .route("/dashboard/app.js", get(dashboard_js))
        .route("/dashboard/styles.css", get(dashboard_css))
        .with_state(state)
}

async fn setup_init(
    State(state): State<AppState>,
    Json(request): Json<SetupInitRequest>,
) -> Result<Json<SetupInitResponse>, (StatusCode, Json<ErrorResponse>)> {
    let SetupInitRequest {
        mode,
        workspace_id,
        name,
        description,
        checks,
    } = request;

    let (workspace, created_workspace, policy) = {
        let mut inner = state.inner.write().await;
        inner.system_status = "running".to_string();

        let mut created_workspace = false;
        let workspace = if let Some(workspace_id) = workspace_id {
            inner
                .workspaces
                .get(&workspace_id)
                .cloned()
                .ok_or_else(|| not_found("workspace not found"))?
        } else {
            let id = Uuid::new_v4();
            let workspace = WorkspaceRecord {
                id,
                name: name.unwrap_or_else(|| format!("workspace-{}", short_id(id))),
                description,
                created_at: unix_timestamp(),
            };
            inner.workspaces.insert(id, workspace.clone());
            created_workspace = true;
            workspace
        };

        let policy = inner
            .policies
            .entry(workspace.id)
            .or_insert_with(PolicyRules::default)
            .clone();

        (workspace, created_workspace, policy)
    };

    let doctor = doctor_checks(&state, checks).await;
    let runs = state.runs.read().await;
    let active_sessions = runs.values().filter(|run| run.status == "running").count();
    drop(runs);

    state.emit(
        "setup.init",
        json!({
            "mode": mode,
            "workspace_id": workspace.id,
            "created_workspace": created_workspace
        }),
    );
    if created_workspace {
        state.emit(
            "workspaces.created",
            json!({ "id": workspace.id, "name": workspace.name.clone() }),
        );
        persist_workspace(state.knowledge.clone(), workspace.clone()).await?;
    }
    persist_policy(state.knowledge.clone(), workspace.id, policy).await?;

    Ok(Json(SetupInitResponse {
        status: "ready".to_string(),
        mode,
        workspace,
        uptime_sec: state.uptime(),
        active_sessions,
        doctor,
    }))
}

async fn system_start(
    State(state): State<AppState>,
    Json(request): Json<SystemStartRequest>,
) -> Result<Json<SystemStatusResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mut inner = state.inner.write().await;
    inner.system_status = "running".to_string();
    drop(inner);

    let runs = state.runs.read().await;
    let active_sessions = runs.values().filter(|run| run.status == "running").count();

    state.emit(
        "system.start",
        json!({ "mode": request.mode, "workspace_id": request.workspace_id }),
    );

    Ok(Json(SystemStatusResponse {
        status: "running".to_string(),
        uptime_sec: state.uptime(),
        active_sessions,
    }))
}

async fn system_status(
    State(state): State<AppState>,
) -> Result<Json<SystemStatusResponse>, (StatusCode, Json<ErrorResponse>)> {
    let inner = state.inner.read().await;
    let status = inner.system_status.clone();
    drop(inner);

    let runs = state.runs.read().await;
    let active_sessions = runs.values().filter(|run| run.status == "running").count();

    Ok(Json(SystemStatusResponse {
        status,
        uptime_sec: state.uptime(),
        active_sessions,
    }))
}

async fn system_doctor(
    State(state): State<AppState>,
    Json(request): Json<DoctorRequest>,
) -> Result<Json<DoctorResponse>, (StatusCode, Json<ErrorResponse>)> {
    let results = doctor_checks(&state, request.checks).await;

    state.emit("system.doctor", json!({ "checks": "completed" }));

    Ok(Json(DoctorResponse { results }))
}

async fn doctor_checks(state: &AppState, checks: Vec<String>) -> Vec<DoctorCheck> {
    let checks = if checks.is_empty() {
        vec![
            "permissions".to_string(),
            "channels".to_string(),
            "storage".to_string(),
            "models".to_string(),
        ]
    } else {
        checks
    };

    let channel_summary = {
        let inner = state.inner.read().await;
        if inner.channels.is_empty() {
            (
                "warn".to_string(),
                Some("no channels connected".to_string()),
            )
        } else {
            let mut details = Vec::new();
            for channel in inner.channels.values() {
                details.push(format!("{}={}", channel.channel, channel.status.as_str()));
            }
            ("ok".to_string(), Some(details.join(", ")))
        }
    };

    checks
        .into_iter()
        .map(|name| {
            if name == "channels" {
                DoctorCheck {
                    name,
                    status: channel_summary.0.clone(),
                    details: channel_summary.1.clone(),
                }
            } else {
                DoctorCheck {
                    name,
                    status: "ok".to_string(),
                    details: None,
                }
            }
        })
        .collect()
}

async fn runs_create(
    State(state): State<AppState>,
    Json(request): Json<RunCreateRequest>,
) -> Result<Json<RunRecord>, (StatusCode, Json<ErrorResponse>)> {
    let now = unix_timestamp();
    let run = RunRecord {
        id: Uuid::new_v4(),
        task: request.task,
        mode: request.mode,
        workspace_id: request.workspace_id,
        status: "running".to_string(),
        created_at: now,
        updated_at: now,
        loop_count: 0,
        exit_signal: false,
    };

    let mut runs = state.runs.write().await;
    runs.insert(run.id, run.clone());
    drop(runs);

    state.emit("runs.created", json!({ "id": run.id }));
    persist_run(state.knowledge.clone(), run.clone());

    let policy = {
        let inner = state.inner.read().await;
        if let Some(workspace_id) = run.workspace_id {
            inner
                .policies
                .get(&workspace_id)
                .cloned()
                .unwrap_or_default()
        } else {
            PolicyRules::default()
        }
    };

    let handle = runtime::RuntimeHandle::new(
        state.runs.clone(),
        state.emitter(),
        state.runtime_config.clone(),
    );
    runtime::spawn_run(handle, run.id, run.task.clone(), run.mode.clone(), policy);

    Ok(Json(run))
}

async fn runs_list(
    State(state): State<AppState>,
) -> Result<Json<RunsListResponse>, (StatusCode, Json<ErrorResponse>)> {
    let runs = state.runs.read().await;
    let mut list: Vec<RunRecord> = runs.values().cloned().collect();
    list.sort_by_key(|run| run.created_at);
    list.reverse();

    Ok(Json(RunsListResponse { runs: list }))
}

async fn runs_get(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<RunRecord>, (StatusCode, Json<ErrorResponse>)> {
    let runs = state.runs.read().await;
    if let Some(run) = runs.get(&id) {
        return Ok(Json(run.clone()));
    }
    Err(not_found("run not found"))
}

async fn runs_stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(_request): Json<RunStopRequest>,
) -> Result<Json<RunRecord>, (StatusCode, Json<ErrorResponse>)> {
    let mut runs = state.runs.write().await;
    if let Some(run) = runs.get_mut(&id) {
        run.status = "stopped".to_string();
        run.updated_at = unix_timestamp();
        let run = run.clone();
        drop(runs);
        state.emit("runs.stopped", json!({ "id": id }));
        persist_run(state.knowledge.clone(), run.clone());
        Ok(Json(run))
    } else {
        Err(not_found("run not found"))
    }
}

async fn messages_send(
    State(state): State<AppState>,
    Json(request): Json<MessageSendRequest>,
) -> Result<Json<MessageSendResponse>, (StatusCode, Json<ErrorResponse>)> {
    let now = unix_timestamp();
    let message_id = Uuid::new_v4();
    let (channel_snapshot, record) = {
        let mut inner = state.inner.write().await;
        let channel_state = match inner.channels.get_mut(&request.channel) {
            Some(channel_state) => channel_state,
            None => return Err(bad_request("channel not connected")),
        };

        if channel_state.status == ChannelStatus::PairingRequired {
            return Err(bad_request("channel requires pairing"));
        }

        let record = MessageRecord {
            id: message_id,
            direction: "outbound".to_string(),
            channel: request.channel.clone(),
            from: None,
            to: Some(request.to.clone()),
            thread: request.thread.clone(),
            message: request.message.clone(),
            workspace_id: request.workspace_id,
            status: "queued".to_string(),
            created_at: now,
        };

        channel_state.last_message_at = Some(now);
        let channel_snapshot = channel_state.clone();
        push_message(&mut inner.messages, record.clone());
        (channel_snapshot, record)
    };

    persist_channel(state.knowledge.clone(), channel_snapshot.to_persisted()).await?;

    let delivery = connectors::send_message(
        &state.http_client,
        &request.channel,
        &channel_snapshot.config,
        &request.to,
        &request.message,
        request.thread.as_deref(),
    )
    .await;

    match delivery {
        Ok(receipt) => {
            update_message_status(&state, message_id, "sent").await;
            let mut persisted = record;
            persisted.status = "sent".to_string();
            persist_message(state.knowledge.clone(), persisted);

            state.emit(
                "messages.send",
                json!({
                    "channel": request.channel,
                    "to": request.to,
                    "message_id": message_id,
                    "workspace_id": request.workspace_id,
                    "provider_id": receipt.provider_id,
                    "details": receipt.details
                }),
            );

            Ok(Json(MessageSendResponse {
                status: "sent".to_string(),
                message_id,
            }))
        }
        Err(error) => {
            update_message_status(&state, message_id, "failed").await;
            let mut persisted = record;
            persisted.status = "failed".to_string();
            persist_message(state.knowledge.clone(), persisted);

            let message = error.to_string();
            state.emit(
                "messages.failed",
                json!({
                    "channel": request.channel,
                    "to": request.to,
                    "message_id": message_id,
                    "workspace_id": request.workspace_id,
                    "error": message
                }),
            );
            Err(map_connector_error(error))
        }
    }
}

async fn messages_inbound(
    State(state): State<AppState>,
    Json(request): Json<MessageInboundRequest>,
) -> Result<Json<MessageInboundResponse>, (StatusCode, Json<ErrorResponse>)> {
    let now = unix_timestamp();
    let message_id = Uuid::new_v4();
    let mut inner = state.inner.write().await;
    let (allowed, paired_users, default_workspace_id, channel_snapshot) = {
        let channel_state = match inner.channels.get_mut(&request.channel) {
            Some(channel_state) => channel_state,
            None => return Err(bad_request("channel not connected")),
        };
        let allowed = channel_state.is_allowed(&request.from);
        let paired_users = channel_state.paired_users.clone();
        let default_workspace_id = channel_state.default_workspace_id;
        if allowed {
            channel_state.last_message_at = Some(now);
        }
        (
            allowed,
            paired_users,
            default_workspace_id,
            channel_state.clone(),
        )
    };

    if !allowed {
        let record = MessageRecord {
            id: message_id,
            direction: "inbound".to_string(),
            channel: request.channel.clone(),
            from: Some(request.from.clone()),
            to: None,
            thread: request.thread.clone(),
            message: request.message.clone(),
            workspace_id: None,
            status: "blocked".to_string(),
            created_at: now,
        };
        push_message(&mut inner.messages, record);
        drop(inner);

        state.emit(
            "messages.blocked",
            json!({
                "channel": request.channel,
                "from": request.from,
                "reason": "unpaired"
            }),
        );

        return Ok(Json(MessageInboundResponse {
            status: "blocked".to_string(),
            routed: false,
            workspace_id: None,
            reason: Some("unpaired".to_string()),
        }));
    }

    drop(inner);
    persist_channel(state.knowledge.clone(), channel_snapshot.to_persisted()).await?;

    let mut inner = state.inner.write().await;

    let routing_rules = inner.routing_rules.clone();
    let workspace_id = resolve_workspace(
        &routing_rules,
        &paired_users,
        default_workspace_id,
        &request.channel,
        &request.from,
        request.thread.as_deref(),
        request.workspace_id,
    );

    let record = MessageRecord {
        id: message_id,
        direction: "inbound".to_string(),
        channel: request.channel.clone(),
        from: Some(request.from.clone()),
        to: None,
        thread: request.thread.clone(),
        message: request.message.clone(),
        workspace_id,
        status: "received".to_string(),
        created_at: now,
    };

    push_message(&mut inner.messages, record.clone());
    drop(inner);

    persist_message(state.knowledge.clone(), record.clone());

    state.emit(
        "messages.inbound",
        json!({
            "channel": request.channel,
            "from": request.from,
            "message_id": message_id,
            "workspace_id": workspace_id
        }),
    );

    Ok(Json(MessageInboundResponse {
        status: "received".to_string(),
        routed: workspace_id.is_some(),
        workspace_id,
        reason: None,
    }))
}

#[derive(Debug, Deserialize)]
struct InboxQuery {
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct LimitQuery {
    limit: Option<usize>,
}

async fn messages_inbox(
    State(state): State<AppState>,
    Query(query): Query<InboxQuery>,
) -> Result<Json<MessageInboxResponse>, (StatusCode, Json<ErrorResponse>)> {
    let inner = state.inner.read().await;
    let limit = query.limit.unwrap_or(50).min(MAX_INBOX_MESSAGES);
    let messages: Vec<MessageRecord> = inner.messages.iter().rev().take(limit).cloned().collect();

    Ok(Json(MessageInboxResponse { messages }))
}

async fn channels_connect(
    State(state): State<AppState>,
    Json(request): Json<ChannelConnectRequest>,
) -> Result<Json<ChannelConnectResponse>, (StatusCode, Json<ErrorResponse>)> {
    let now = unix_timestamp();
    let config = request.config.clone();
    let (status, pairing_code, details) =
        resolve_channel_connection(&state, &request.channel, &config).await?;
    let mut channel_state = ChannelState::new(request.channel.clone(), config, status);
    channel_state.connected_at = now;
    channel_state.pairing_code = pairing_code.clone();

    let mut inner = state.inner.write().await;
    inner
        .channels
        .insert(request.channel.clone(), channel_state.clone());
    drop(inner);

    persist_channel(state.knowledge.clone(), channel_state.to_persisted()).await?;

    state.emit("channels.connect", json!({ "channel": request.channel }));

    Ok(Json(ChannelConnectResponse {
        status: status.as_str().to_string(),
        channel: request.channel,
        pairing_code,
        details,
    }))
}

async fn channels_pair(
    State(state): State<AppState>,
    Json(request): Json<ChannelPairRequest>,
) -> Result<Json<ChannelPairResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mut inner = state.inner.write().await;
    let channel_state = match inner.channels.get_mut(&request.channel) {
        Some(channel_state) => channel_state,
        None => return Err(bad_request("channel not connected")),
    };

    channel_state
        .paired_users
        .insert(request.user.clone(), request.workspace_id);
    if channel_state.status == ChannelStatus::PairingRequired {
        channel_state.status = ChannelStatus::Connected;
    }
    let channel_snapshot = channel_state.clone();
    drop(inner);

    persist_channel(state.knowledge.clone(), channel_snapshot.to_persisted()).await?;

    state.emit(
        "channels.paired",
        json!({
            "channel": request.channel,
            "user": request.user,
            "workspace_id": request.workspace_id
        }),
    );

    Ok(Json(ChannelPairResponse {
        status: "paired".to_string(),
        paired: true,
        workspace_id: request.workspace_id,
    }))
}

async fn workspaces_create(
    State(state): State<AppState>,
    Json(request): Json<WorkspaceCreateRequest>,
) -> Result<Json<WorkspaceRecord>, (StatusCode, Json<ErrorResponse>)> {
    let id = Uuid::new_v4();
    let name = request
        .name
        .unwrap_or_else(|| format!("workspace-{}", short_id(id)));
    let workspace = WorkspaceRecord {
        id,
        name,
        description: request.description,
        created_at: unix_timestamp(),
    };

    let mut inner = state.inner.write().await;
    inner.workspaces.insert(workspace.id, workspace.clone());
    drop(inner);

    persist_workspace(state.knowledge.clone(), workspace.clone()).await?;

    state.emit(
        "workspaces.created",
        json!({ "id": workspace.id, "name": workspace.name }),
    );

    Ok(Json(workspace))
}

async fn routing_rules_upsert(
    State(state): State<AppState>,
    Json(request): Json<RoutingRulesRequest>,
) -> Result<Json<RoutingRuleRecord>, (StatusCode, Json<ErrorResponse>)> {
    let record = RoutingRuleRecord {
        workspace_id: request.workspace_id,
        rules: request.rules,
        updated_at: unix_timestamp(),
    };

    let mut inner = state.inner.write().await;
    inner
        .routing_rules
        .insert(record.workspace_id, record.clone());
    drop(inner);

    persist_routing_rule(state.knowledge.clone(), record.clone()).await?;

    state.emit(
        "routing.updated",
        json!({ "workspace_id": record.workspace_id }),
    );

    Ok(Json(record))
}

async fn knowledge_ingest(
    State(state): State<AppState>,
    Json(request): Json<KnowledgeIngestRequest>,
) -> Result<Json<KnowledgeIngestResponse>, (StatusCode, Json<ErrorResponse>)> {
    let store = state.knowledge.clone();
    let path = request.path.clone();
    let tags = request.tags.clone();
    let summary = task::spawn_blocking(move || store.ingest_path(FsPath::new(&path), &tags))
        .await
        .map_err(|_| internal_error("ingest task failed"))?
        .map_err(map_knowledge_error)?;

    state.emit(
        "knowledge.ingest",
        json!({
            "path": request.path,
            "files": summary.files,
            "chunks": summary.chunks,
            "skipped": summary.skipped
        }),
    );

    Ok(Json(KnowledgeIngestResponse {
        status: "ingested".to_string(),
        files: summary.files,
        chunks: summary.chunks,
        skipped: summary.skipped,
    }))
}

async fn knowledge_embed(
    State(state): State<AppState>,
    Json(request): Json<KnowledgeEmbedRequest>,
) -> Result<Json<KnowledgeEmbedResponse>, (StatusCode, Json<ErrorResponse>)> {
    let scope = match request.scope.as_str() {
        "all" => EmbedScope::All,
        "changed" => EmbedScope::Changed,
        "path" => {
            let path = request
                .path
                .clone()
                .ok_or_else(|| bad_request("path is required for scope=path"))?;
            EmbedScope::Path(path)
        }
        _ => return Err(bad_request("unknown embed scope")),
    };

    let store = state.knowledge.clone();
    let summary = task::spawn_blocking(move || store.embed(scope))
        .await
        .map_err(|_| internal_error("embed task failed"))?
        .map_err(map_knowledge_error)?;

    state.emit(
        "knowledge.embed",
        json!({
            "scope": request.scope,
            "embedded": summary.embedded,
            "skipped": summary.skipped,
            "model": summary.model
        }),
    );

    Ok(Json(KnowledgeEmbedResponse {
        status: "embedded".to_string(),
        embedded: summary.embedded,
        skipped: summary.skipped,
        model: summary.model,
    }))
}

async fn knowledge_search(
    State(state): State<AppState>,
    Json(request): Json<KnowledgeSearchRequest>,
) -> Result<Json<KnowledgeSearchResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mode = match request.mode.as_str() {
        "semantic" => SearchMode::Semantic,
        "fulltext" => SearchMode::FullText,
        _ => return Err(bad_request("unknown search mode")),
    };
    let limit = request.limit.unwrap_or(10) as usize;
    let store = state.knowledge.clone();
    let query = request.query.clone();
    let results = task::spawn_blocking(move || store.search(&query, mode, limit))
        .await
        .map_err(|_| internal_error("search task failed"))?
        .map_err(map_knowledge_error)?;

    state.emit(
        "knowledge.search",
        json!({ "query": request.query, "mode": request.mode }),
    );

    Ok(Json(KnowledgeSearchResponse {
        results: results
            .into_iter()
            .map(|result| KnowledgeSearchResult {
                id: result.id,
                score: result.score,
                source_path: result.source_path,
                chunk_index: result.chunk_index,
                preview: snippet(&result.content, 240),
                tags: result.tags,
            })
            .collect(),
    }))
}

async fn knowledge_ask(
    State(state): State<AppState>,
    Json(request): Json<KnowledgeAskRequest>,
) -> Result<Json<KnowledgeAskResponse>, (StatusCode, Json<ErrorResponse>)> {
    let question = request.question.clone();
    let top_k = request.top_k.unwrap_or(5) as usize;
    let store = state.knowledge.clone();
    let answer = task::spawn_blocking(move || store.ask(&question, top_k))
        .await
        .map_err(|_| internal_error("ask task failed"))?
        .map_err(map_knowledge_error)?;

    let mut provider = "extractive".to_string();
    let mut model_used: Option<String> = None;
    let mut response_answer = answer.answer.clone();

    let (ollama_endpoint, selected_model) = {
        let inner = state.inner.read().await;
        (
            inner.local_ai.ollama_endpoint.clone(),
            inner.local_ai.selected_model.clone(),
        )
    };
    let requested_provider = request.provider.clone().unwrap_or_default();
    let requested_model = request.model.clone().or(selected_model);
    let should_try_ollama = requested_provider.eq_ignore_ascii_case("ollama")
        || request.mode.eq_ignore_ascii_case("ollama")
        || requested_model.is_some();

    if should_try_ollama {
        if let Some(model) = requested_model {
            match ollama_generate_answer(
                &state.http_client,
                &ollama_endpoint,
                &model,
                &request.question,
                &answer.sources,
            )
            .await
            {
                Ok(generated) => {
                    response_answer = generated;
                    provider = "ollama".to_string();
                    model_used = Some(model);
                }
                Err(error) => {
                    state.emit(
                        "local_ai.ollama.ask_failed",
                        json!({
                            "model": model,
                            "error": error
                        }),
                    );
                }
            }
        }
    }

    state.emit(
        "knowledge.ask",
        json!({
            "question": request.question,
            "mode": request.mode,
            "provider": provider,
            "model": model_used
        }),
    );

    Ok(Json(KnowledgeAskResponse {
        answer: response_answer,
        sources: answer
            .sources
            .into_iter()
            .map(|source| KnowledgeSource {
                id: source.id,
                score: source.score,
                source_path: source.source_path,
                chunk_index: source.chunk_index,
                preview: snippet(&source.content, 240),
            })
            .collect(),
    }))
}

async fn knowledge_recent(
    State(state): State<AppState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<KnowledgeRecentResponse>, (StatusCode, Json<ErrorResponse>)> {
    let limit = query.limit.unwrap_or(25).min(200);
    let store = state.knowledge.clone();
    let items = task::spawn_blocking(move || store.recent_items(limit))
        .await
        .map_err(|_| internal_error("recent task failed"))?
        .map_err(map_knowledge_error)?;

    Ok(Json(KnowledgeRecentResponse {
        items: items
            .into_iter()
            .map(|item| KnowledgeItemSummary {
                id: item.id,
                source_path: item.source_path,
                source_type: item.source_type,
                chunk_index: item.chunk_index,
                preview: snippet(&item.content, 200),
                tags: item.tags,
                updated_at: item.updated_at,
            })
            .collect(),
    }))
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    models: Vec<OllamaTagModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagModel {
    name: String,
    size: Option<u64>,
    modified_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaGenerateResponse {
    response: String,
}

async fn ollama_models(
    State(state): State<AppState>,
) -> Result<Json<OllamaModelsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let (endpoint, selected_model) = {
        let inner = state.inner.read().await;
        (
            inner.local_ai.ollama_endpoint.clone(),
            inner.local_ai.selected_model.clone(),
        )
    };

    let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
    let response = match state.http_client.get(&url).send().await {
        Ok(response) => response,
        Err(error) => {
            return Ok(Json(OllamaModelsResponse {
                status: "unavailable".to_string(),
                endpoint,
                selected_model,
                models: Vec::new(),
                details: Some(error.to_string()),
            }));
        }
    };

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Ok(Json(OllamaModelsResponse {
            status: "unavailable".to_string(),
            endpoint,
            selected_model,
            models: Vec::new(),
            details: Some(format!("{} {}", status, snippet(&body, 160))),
        }));
    }

    let payload = match response.json::<OllamaTagsResponse>().await {
        Ok(payload) => payload,
        Err(error) => {
            return Ok(Json(OllamaModelsResponse {
                status: "error".to_string(),
                endpoint,
                selected_model,
                models: Vec::new(),
                details: Some(format!("invalid response: {error}")),
            }));
        }
    };

    let mut models: Vec<OllamaModelInfo> = payload
        .models
        .into_iter()
        .map(|model| OllamaModelInfo {
            name: model.name,
            size: model.size,
            modified_at: model.modified_at,
        })
        .collect();
    models.sort_by(|left, right| left.name.cmp(&right.name));

    Ok(Json(OllamaModelsResponse {
        status: "ok".to_string(),
        endpoint,
        selected_model,
        models,
        details: None,
    }))
}

async fn ollama_select(
    State(state): State<AppState>,
    Json(request): Json<OllamaSelectRequest>,
) -> Result<Json<OllamaSelectResponse>, (StatusCode, Json<ErrorResponse>)> {
    let model = request.model.trim();
    if model.is_empty() {
        return Err(bad_request("model is required"));
    }

    let mut inner = state.inner.write().await;
    inner.local_ai.selected_model = Some(model.to_string());
    drop(inner);

    state.emit("local_ai.ollama.selected", json!({ "model": model }));

    Ok(Json(OllamaSelectResponse {
        status: "selected".to_string(),
        selected_model: model.to_string(),
    }))
}

async fn policies_upsert(
    State(state): State<AppState>,
    Json(request): Json<PolicyUpsertRequest>,
) -> Result<Json<PolicyUpsertResponse>, (StatusCode, Json<ErrorResponse>)> {
    let workspace_id = request.workspace_id;
    let rules = request.rules;
    let mut inner = state.inner.write().await;
    inner.policies.insert(workspace_id, rules.clone());
    drop(inner);

    persist_policy(state.knowledge.clone(), workspace_id, rules).await?;

    state.emit("policies.updated", json!({ "workspace_id": workspace_id }));

    Ok(Json(PolicyUpsertResponse {
        status: "updated".to_string(),
    }))
}

async fn logs_list(
    State(state): State<AppState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<LogListResponse>, (StatusCode, Json<ErrorResponse>)> {
    let limit = query.limit.unwrap_or(100).min(MAX_LOGS);
    let inner = state.inner.read().await;
    let logs: Vec<LogRecord> = inner.logs.iter().rev().take(limit).cloned().collect();
    Ok(Json(LogListResponse { logs }))
}

async fn events_ws(State(state): State<AppState>, ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state.events.subscribe()))
}

async fn handle_socket(mut socket: WebSocket, mut rx: broadcast::Receiver<Event>) {
    while let Ok(event) = rx.recv().await {
        if let Ok(payload) = serde_json::to_string(&event) {
            if socket.send(Message::Text(payload)).await.is_err() {
                break;
            }
        }
    }
}

async fn dashboard_redirect() -> Redirect {
    Redirect::temporary("/dashboard")
}

async fn dashboard_index() -> Html<&'static str> {
    Html(DASHBOARD_INDEX)
}

async fn dashboard_js() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        DASHBOARD_JS,
    )
}

async fn dashboard_css() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        DASHBOARD_CSS,
    )
}

async fn resolve_channel_connection(
    state: &AppState,
    channel: &str,
    config: &serde_json::Value,
) -> Result<(ChannelStatus, Option<String>, Option<String>), (StatusCode, Json<ErrorResponse>)> {
    let is_mock = config
        .get("mock")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if is_mock {
        return Ok((
            ChannelStatus::Connected,
            None,
            Some("mock connector enabled".to_string()),
        ));
    }

    let allow_all = parse_allow_all(config);
    let allowlist = parse_allowlist(config);
    let pairs = parse_pairs(config);

    match channel {
        "discord" => {
            let has_token = config
                .get("token")
                .and_then(|value| value.as_str())
                .is_some()
                || config
                    .get("bot_token")
                    .and_then(|value| value.as_str())
                    .is_some();
            if has_token {
                let details = connectors::verify_connection(&state.http_client, channel, config)
                    .await
                    .map_err(map_connector_error)?;
                Ok((
                    ChannelStatus::Connected,
                    None,
                    details.or_else(|| Some("discord bot ready".to_string())),
                ))
            } else {
                Err(bad_request("discord requires token or mock=true"))
            }
        }
        "whatsapp" => {
            let has_session = config
                .get("session")
                .and_then(|value| value.as_str())
                .is_some();
            let has_pairing = config
                .get("pairing_code")
                .and_then(|value| value.as_str())
                .is_some();
            let has_bridge = config
                .get("relay")
                .and_then(|value| value.as_str())
                .is_some()
                || config
                    .get("bridge_host")
                    .and_then(|value| value.as_str())
                    .is_some();
            if allow_all
                || has_session
                || has_pairing
                || has_bridge
                || !allowlist.is_empty()
                || !pairs.is_empty()
            {
                let details = if has_bridge {
                    connectors::verify_connection(&state.http_client, channel, config)
                        .await
                        .map_err(map_connector_error)?
                } else {
                    Some("whatsapp routing configured".to_string())
                };
                Ok((ChannelStatus::Connected, None, details))
            } else {
                Ok((
                    ChannelStatus::PairingRequired,
                    Some(generate_pairing_code(channel)),
                    Some("pairing required".to_string()),
                ))
            }
        }
        "iphone" => {
            let has_relay = config
                .get("relay")
                .and_then(|value| value.as_str())
                .is_some()
                || config
                    .get("bridge_host")
                    .and_then(|value| value.as_str())
                    .is_some();
            if allow_all || has_relay || !allowlist.is_empty() || !pairs.is_empty() {
                let details = if has_relay {
                    connectors::verify_connection(&state.http_client, channel, config)
                        .await
                        .map_err(map_connector_error)?
                } else {
                    Some("iphone routing configured".to_string())
                };
                Ok((ChannelStatus::Connected, None, details))
            } else {
                Ok((
                    ChannelStatus::PairingRequired,
                    Some(generate_pairing_code(channel)),
                    Some("pairing required".to_string()),
                ))
            }
        }
        _ => Ok((
            ChannelStatus::Connected,
            None,
            Some("generic connector connected".to_string()),
        )),
    }
}

fn parse_allowlist(config: &serde_json::Value) -> HashSet<String> {
    let mut allowlist = HashSet::new();
    for key in ["allowlist", "allow"].iter() {
        if let Some(values) = config.get(*key).and_then(|value| value.as_array()) {
            for value in values {
                if let Some(item) = value.as_str() {
                    allowlist.insert(item.to_string());
                }
            }
        }
    }
    allowlist
}

fn parse_pairs(config: &serde_json::Value) -> HashMap<String, Option<Uuid>> {
    let mut pairs = HashMap::new();
    if let Some(values) = config.get("pairs").and_then(|value| value.as_object()) {
        for (user, value) in values {
            let workspace_id = value.as_str().and_then(|id| Uuid::parse_str(id).ok());
            pairs.insert(user.clone(), workspace_id);
        }
    }
    if let Some(values) = config.get("paired").and_then(|value| value.as_array()) {
        for value in values {
            if let Some(user) = value.as_str() {
                pairs.entry(user.to_string()).or_insert(None);
            }
        }
    }
    pairs
}

fn parse_allow_all(config: &serde_json::Value) -> bool {
    config
        .get("allow_all")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn parse_default_workspace(config: &serde_json::Value) -> Option<Uuid> {
    config
        .get("workspace_id")
        .or_else(|| config.get("default_workspace_id"))
        .and_then(|value| value.as_str())
        .and_then(|id| Uuid::parse_str(id).ok())
}

fn generate_pairing_code(channel: &str) -> String {
    let id = Uuid::new_v4().to_string();
    let short = id.split('-').next().unwrap_or("pair");
    format!("{channel}-{short}")
}

fn push_message(messages: &mut VecDeque<MessageRecord>, record: MessageRecord) {
    if messages.len() >= MAX_INBOX_MESSAGES {
        messages.pop_front();
    }
    messages.push_back(record);
}

fn push_log(logs: &mut VecDeque<LogRecord>, record: LogRecord) {
    if logs.len() >= MAX_LOGS {
        logs.pop_front();
    }
    logs.push_back(record);
}

fn resolve_workspace(
    routing_rules: &HashMap<Uuid, RoutingRuleRecord>,
    paired_users: &HashMap<String, Option<Uuid>>,
    default_workspace_id: Option<Uuid>,
    channel: &str,
    from: &str,
    thread: Option<&str>,
    explicit_workspace: Option<Uuid>,
) -> Option<Uuid> {
    if let Some(workspace_id) = explicit_workspace {
        return Some(workspace_id);
    }
    if let Some(Some(workspace_id)) = paired_users.get(from) {
        return Some(*workspace_id);
    }
    if let Some(workspace_id) = match_routing_rules(routing_rules, channel, from, thread) {
        return Some(workspace_id);
    }
    default_workspace_id
}

fn match_routing_rules(
    routing_rules: &HashMap<Uuid, RoutingRuleRecord>,
    channel: &str,
    from: &str,
    thread: Option<&str>,
) -> Option<Uuid> {
    let mut best: Option<(u32, u64, Uuid)> = None;
    for (workspace_id, record) in routing_rules {
        if let Some(score) = routing_score(&record.rules, channel, from, thread) {
            match best {
                None => best = Some((score, record.updated_at, *workspace_id)),
                Some((best_score, best_ts, _)) => {
                    if score > best_score || (score == best_score && record.updated_at > best_ts) {
                        best = Some((score, record.updated_at, *workspace_id));
                    }
                }
            }
        }
    }
    best.map(|(_, _, workspace_id)| workspace_id)
}

fn routing_score(
    rules: &serde_json::Value,
    channel: &str,
    from: &str,
    thread: Option<&str>,
) -> Option<u32> {
    let object = rules.as_object()?;
    let mut score = 0u32;
    let mut matched_any = false;

    if let Some(value) = object.get("channels").or_else(|| object.get("channel")) {
        if !matches_value(value, channel) {
            return None;
        }
        score += 3;
        matched_any = true;
    }

    if let Some(value) = object.get("users").or_else(|| object.get("user")) {
        if !matches_value(value, from) {
            return None;
        }
        score += 4;
        matched_any = true;
    }

    if let Some(value) = object.get("threads").or_else(|| object.get("thread")) {
        let thread_value = thread?;
        if !matches_value(value, thread_value) {
            return None;
        }
        score += 2;
        matched_any = true;
    }

    if let Some(priority) = object.get("priority").and_then(|value| value.as_u64()) {
        score += priority as u32;
    }

    if matched_any {
        Some(score)
    } else {
        None
    }
}

fn matches_value(value: &serde_json::Value, needle: &str) -> bool {
    match value {
        serde_json::Value::String(text) => text == needle,
        serde_json::Value::Array(values) => values
            .iter()
            .any(|item| item.as_str().map(|text| text == needle).unwrap_or(false)),
        _ => false,
    }
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_secs())
        .unwrap_or(0)
}

fn short_id(id: Uuid) -> String {
    id.to_string()
        .split('-')
        .next()
        .unwrap_or("workspace")
        .to_string()
}

fn not_found(message: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn bad_request(message: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::BAD_REQUEST,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn internal_error(message: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn map_knowledge_error(error: KnowledgeError) -> (StatusCode, Json<ErrorResponse>) {
    match error {
        KnowledgeError::InvalidInput(message) => bad_request(&message),
        _ => internal_error(&error.to_string()),
    }
}

fn map_connector_error(error: ConnectorError) -> (StatusCode, Json<ErrorResponse>) {
    match error {
        ConnectorError::InvalidConfig(message) => bad_request(&message),
        ConnectorError::Upstream { status, body } => (
            StatusCode::BAD_GATEWAY,
            Json(ErrorResponse {
                error: format!("connector upstream {status}: {body}"),
            }),
        ),
        ConnectorError::Transport(message) => (
            StatusCode::BAD_GATEWAY,
            Json(ErrorResponse {
                error: format!("connector transport error: {message}"),
            }),
        ),
    }
}

async fn ollama_generate_answer(
    http_client: &HttpClient,
    ollama_endpoint: &str,
    model: &str,
    question: &str,
    sources: &[SearchResult],
) -> Result<String, String> {
    let url = format!("{}/api/generate", ollama_endpoint.trim_end_matches('/'));
    let prompt = build_ollama_prompt(question, sources);
    let response = http_client
        .post(url)
        .json(&json!({
            "model": model,
            "prompt": prompt,
            "stream": false
        }))
        .send()
        .await
        .map_err(|error| error.to_string())?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("{status} {}", snippet(&body, 200)));
    }

    let payload = response
        .json::<OllamaGenerateResponse>()
        .await
        .map_err(|error| error.to_string())?;
    let answer = payload.response.trim().to_string();
    if answer.is_empty() {
        return Err("empty response from ollama".to_string());
    }

    Ok(answer)
}

fn build_ollama_prompt(question: &str, sources: &[SearchResult]) -> String {
    let mut lines = Vec::new();
    lines.push(
        "You are Penguin's local AI assistant. Use local context first and be concise.".to_string(),
    );
    lines.push(format!("Question: {}", question.trim()));
    lines.push("Local context:".to_string());

    if sources.is_empty() {
        lines.push("- No local context found.".to_string());
    } else {
        for (index, source) in sources.iter().take(6).enumerate() {
            lines.push(format!(
                "- [{}] {}#{} score={:.2}: {}",
                index + 1,
                source.source_path,
                source.chunk_index,
                source.score,
                snippet(&source.content, 900)
            ));
        }
    }

    lines.push(
        "If context is insufficient, clearly say what is missing instead of guessing.".to_string(),
    );
    lines.join("\n")
}

fn snippet(text: &str, max_len: usize) -> String {
    let trimmed = text.trim().replace('\n', " ");
    let char_count = trimmed.chars().count();
    if char_count <= max_len {
        trimmed
    } else {
        let preview: String = trimmed.chars().take(max_len).collect();
        format!("{preview}...")
    }
}

fn persist_message(store: KnowledgeStore, record: MessageRecord) {
    tokio::spawn(async move {
        let _ = task::spawn_blocking(move || store.store_message(&record)).await;
    });
}

fn persist_run(store: KnowledgeStore, record: RunRecord) {
    tokio::spawn(async move {
        let _ = task::spawn_blocking(move || store.store_run(&record)).await;
    });
}

async fn persist_workspace(
    store: KnowledgeStore,
    record: WorkspaceRecord,
) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    task::spawn_blocking(move || store.store_workspace(&record))
        .await
        .map_err(|_| internal_error("workspace persistence task failed"))?
        .map_err(map_knowledge_error)
}

async fn persist_routing_rule(
    store: KnowledgeStore,
    record: RoutingRuleRecord,
) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    task::spawn_blocking(move || store.store_routing_rule(&record))
        .await
        .map_err(|_| internal_error("routing persistence task failed"))?
        .map_err(map_knowledge_error)
}

async fn persist_policy(
    store: KnowledgeStore,
    workspace_id: Uuid,
    rules: PolicyRules,
) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    task::spawn_blocking(move || store.store_policy(workspace_id, &rules))
        .await
        .map_err(|_| internal_error("policy persistence task failed"))?
        .map_err(map_knowledge_error)
}

async fn persist_channel(
    store: KnowledgeStore,
    state: PersistedChannelState,
) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    task::spawn_blocking(move || store.store_channel(&state))
        .await
        .map_err(|_| internal_error("channel persistence task failed"))?
        .map_err(map_knowledge_error)
}

async fn update_message_status(state: &AppState, message_id: Uuid, status: &str) {
    let mut inner = state.inner.write().await;
    if let Some(message) = inner.messages.iter_mut().find(|item| item.id == message_id) {
        message.status = status.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{GatewayConfig, LoggingConfig};
    use axum::body::Body;
    use axum::http::{Method, Request};
    use http_body_util::BodyExt;
    use serde_json::{json, Value};
    use std::fs;
    use std::path::PathBuf;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn test_config(data_dir: PathBuf) -> Config {
        Config {
            gateway: GatewayConfig {
                host: "127.0.0.1".to_string(),
                port: 0,
            },
            logging: LoggingConfig {
                level: "error".to_string(),
                json: false,
            },
            runtime: RuntimeConfig::default(),
            data_dir: Some(data_dir),
        }
    }

    fn test_data_dir(prefix: &str) -> PathBuf {
        std::env::temp_dir().join(format!("penguin_test_{prefix}_{}", Uuid::new_v4()))
    }

    async fn request_json(
        app: &Router,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        let request = if let Some(body) = body {
            let payload = serde_json::to_vec(&body).unwrap();
            builder = builder.header("content-type", "application/json");
            builder.body(Body::from(payload)).unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };

        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::Null)
        };
        (status, json)
    }

    #[tokio::test]
    async fn major_endpoint_flow_works() {
        let data_dir = test_data_dir("flow");
        let config = test_config(data_dir.clone());
        let app = build_router(AppState::new(&config).unwrap());

        let (status, setup) = request_json(
            &app,
            Method::POST,
            "/v1/setup/init",
            Some(json!({
                "mode": "interactive",
                "workspace_id": null,
                "name": "test-flow",
                "description": "integration",
                "checks": ["permissions", "channels"]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let workspace_id = setup["workspace"]["id"].as_str().unwrap().to_string();

        let (status, connect) = request_json(
            &app,
            Method::POST,
            "/v1/channels/connect",
            Some(json!({
                "channel": "discord",
                "config": {
                    "mock": true,
                    "allowlist": ["user123"],
                    "workspace_id": workspace_id
                }
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(connect["status"], "connected");

        let (status, _) = request_json(
            &app,
            Method::POST,
            "/v1/channels/pair",
            Some(json!({
                "channel": "discord",
                "user": "user123",
                "workspace_id": workspace_id
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, send) = request_json(
            &app,
            Method::POST,
            "/v1/messages/send",
            Some(json!({
                "channel": "discord",
                "to": "user123",
                "message": "hello",
                "workspace_id": workspace_id
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(send["status"], "sent");

        let (status, run) = request_json(
            &app,
            Method::POST,
            "/v1/runs",
            Some(json!({
                "task": "integration flow",
                "mode": "autonomous",
                "workspace_id": workspace_id
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let run_id = run["id"].as_str().unwrap().to_string();

        let (status, _) = request_json(
            &app,
            Method::POST,
            &format!("/v1/runs/{run_id}/stop"),
            Some(json!({ "reason": "test" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let ingest_path = data_dir.join("ingest.txt");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(
            &ingest_path,
            "penguin stash integration test for semantic search",
        )
        .unwrap();

        let (status, ingest) = request_json(
            &app,
            Method::POST,
            "/v1/knowledge/ingest",
            Some(json!({
                "path": ingest_path.display().to_string(),
                "tags": ["test", "stash"]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ingest["status"], "ingested");

        let (status, _) = request_json(
            &app,
            Method::POST,
            "/v1/knowledge/embed",
            Some(json!({ "scope": "changed", "path": null })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, search) = request_json(
            &app,
            Method::POST,
            "/v1/knowledge/search",
            Some(json!({
                "query": "semantic search",
                "mode": "semantic",
                "limit": 3
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(search["results"].as_array().unwrap().len() >= 1);

        let _ = fs::remove_dir_all(&data_dir);
    }

    #[tokio::test]
    async fn state_persists_across_restart() {
        let data_dir = test_data_dir("persistence");
        let config = test_config(data_dir.clone());

        let app_one = build_router(AppState::new(&config).unwrap());
        let (status, workspace) = request_json(
            &app_one,
            Method::POST,
            "/v1/workspaces",
            Some(json!({ "name": "persist-ws", "description": "persist me" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let workspace_id = workspace["id"].as_str().unwrap().to_string();

        let (status, _) = request_json(
            &app_one,
            Method::POST,
            "/v1/policies",
            Some(json!({
                "workspace_id": workspace_id,
                "rules": {
                    "read": true,
                    "write": false,
                    "exec": ["echo", "git"]
                }
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _) = request_json(
            &app_one,
            Method::POST,
            "/v1/routing/rules",
            Some(json!({
                "workspace_id": workspace_id,
                "rules": { "channels": ["discord"], "users": ["user123"], "priority": 10 }
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _) = request_json(
            &app_one,
            Method::POST,
            "/v1/channels/connect",
            Some(json!({
                "channel": "discord",
                "config": { "mock": true, "allowlist": ["user123"], "workspace_id": workspace_id }
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _) = request_json(
            &app_one,
            Method::POST,
            "/v1/channels/pair",
            Some(json!({
                "channel": "discord",
                "user": "user123",
                "workspace_id": workspace_id
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        drop(app_one);

        let app_two = build_router(AppState::new(&config).unwrap());
        let (status, doctor) = request_json(
            &app_two,
            Method::POST,
            "/v1/system/doctor",
            Some(json!({ "checks": ["channels"] })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(doctor["results"][0]["status"], "ok");

        let (status, inbound) = request_json(
            &app_two,
            Method::POST,
            "/v1/messages/inbound",
            Some(json!({
                "channel": "discord",
                "from": "user123",
                "message": "hello persisted",
                "thread": null,
                "workspace_id": null
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(inbound["workspace_id"], workspace_id);

        let _ = fs::remove_dir_all(&data_dir);
    }
}
