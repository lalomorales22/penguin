use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct SystemStartRequest {
    pub mode: String,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SetupInitRequest {
    pub mode: String,
    pub workspace_id: Option<Uuid>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub checks: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SetupInitResponse {
    pub status: String,
    pub mode: String,
    pub workspace: WorkspaceRecord,
    pub uptime_sec: u64,
    pub active_sessions: usize,
    pub doctor: Vec<DoctorCheck>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SystemStatusResponse {
    pub status: String,
    pub uptime_sec: u64,
    pub active_sessions: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DoctorRequest {
    pub checks: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DoctorResponse {
    pub results: Vec<DoctorCheck>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DoctorCheck {
    pub name: String,
    pub status: String,
    pub details: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunCreateRequest {
    pub task: String,
    pub mode: String,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunStopRequest {
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RunRecord {
    pub id: Uuid,
    pub task: String,
    pub mode: String,
    pub workspace_id: Option<Uuid>,
    pub status: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub loop_count: u32,
    pub exit_signal: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageSendRequest {
    pub channel: String,
    pub to: String,
    pub message: String,
    pub thread: Option<String>,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageSendResponse {
    pub status: String,
    pub message_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChannelConnectRequest {
    pub channel: String,
    pub config: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChannelConnectResponse {
    pub status: String,
    pub channel: String,
    pub pairing_code: Option<String>,
    pub details: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChannelPairRequest {
    pub channel: String,
    pub user: String,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChannelPairResponse {
    pub status: String,
    pub paired: bool,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageInboundRequest {
    pub channel: String,
    pub from: String,
    pub message: String,
    pub thread: Option<String>,
    pub workspace_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageInboundResponse {
    pub status: String,
    pub routed: bool,
    pub workspace_id: Option<Uuid>,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MessageRecord {
    pub id: Uuid,
    pub direction: String,
    pub channel: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub thread: Option<String>,
    pub message: String,
    pub workspace_id: Option<Uuid>,
    pub status: String,
    pub created_at: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageInboxResponse {
    pub messages: Vec<MessageRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkspaceCreateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WorkspaceRecord {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RoutingRulesRequest {
    pub workspace_id: Uuid,
    pub rules: Value,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RoutingRuleRecord {
    pub workspace_id: Uuid,
    pub rules: Value,
    pub updated_at: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeIngestRequest {
    pub path: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeIngestResponse {
    pub status: String,
    pub files: usize,
    pub chunks: usize,
    pub skipped: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeEmbedRequest {
    pub scope: String,
    pub path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeEmbedResponse {
    pub status: String,
    pub embedded: usize,
    pub skipped: usize,
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeSearchRequest {
    pub query: String,
    pub mode: String,
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeSearchResult {
    pub id: Uuid,
    pub score: f32,
    pub source_path: String,
    pub chunk_index: u32,
    pub preview: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeSearchResponse {
    pub results: Vec<KnowledgeSearchResult>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeItemSummary {
    pub id: Uuid,
    pub source_path: String,
    pub source_type: String,
    pub chunk_index: u32,
    pub preview: String,
    pub tags: Vec<String>,
    pub updated_at: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeRecentResponse {
    pub items: Vec<KnowledgeItemSummary>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeAskRequest {
    pub question: String,
    pub top_k: Option<u32>,
    pub mode: String,
    pub model: Option<String>,
    pub provider: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeAskResponse {
    pub answer: String,
    pub sources: Vec<KnowledgeSource>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KnowledgeSource {
    pub id: Uuid,
    pub score: f32,
    pub source_path: String,
    pub chunk_index: u32,
    pub preview: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OllamaModelInfo {
    pub name: String,
    pub size: Option<u64>,
    pub modified_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OllamaModelsResponse {
    pub status: String,
    pub endpoint: String,
    pub selected_model: Option<String>,
    pub models: Vec<OllamaModelInfo>,
    pub details: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OllamaSelectRequest {
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OllamaSelectResponse {
    pub status: String,
    pub selected_model: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PolicyUpsertRequest {
    pub workspace_id: Uuid,
    pub rules: PolicyRules,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PolicyRules {
    pub read: bool,
    pub write: bool,
    pub exec: Vec<String>,
}

impl Default for PolicyRules {
    fn default() -> Self {
        Self {
            read: true,
            write: false,
            exec: vec!["echo".to_string()],
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PolicyUpsertResponse {
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunsListResponse {
    pub runs: Vec<RunRecord>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LogRecord {
    pub id: Uuid,
    pub event: String,
    pub ts: u64,
    pub payload: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LogListResponse {
    pub logs: Vec<LogRecord>,
}
