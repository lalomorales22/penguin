use crate::models::{MessageRecord, PolicyRules, RoutingRuleRecord, RunRecord, WorkspaceRecord};
use rusqlite::{params, Connection};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

const EMBED_DIM: usize = 128;
const EMBED_MODEL: &str = "hash-128";
const CHUNK_SIZE: usize = 800;
const CHUNK_OVERLAP: usize = 200;
const MAX_FILE_BYTES: usize = 2_000_000;

#[derive(Debug)]
pub enum KnowledgeError {
    Io(std::io::Error),
    Sql(rusqlite::Error),
    Parse(String),
    InvalidInput(String),
}

impl std::fmt::Display for KnowledgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io error: {err}"),
            Self::Sql(err) => write!(f, "sql error: {err}"),
            Self::Parse(err) => write!(f, "parse error: {err}"),
            Self::InvalidInput(err) => write!(f, "invalid input: {err}"),
        }
    }
}

impl std::error::Error for KnowledgeError {}

impl From<std::io::Error> for KnowledgeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<rusqlite::Error> for KnowledgeError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sql(err)
    }
}

#[derive(Clone)]
pub struct KnowledgeStore {
    db_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct IngestSummary {
    pub files: usize,
    pub chunks: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone)]
pub struct EmbedSummary {
    pub embedded: usize,
    pub skipped: usize,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub id: Uuid,
    pub source_path: String,
    pub chunk_index: u32,
    pub score: f32,
    pub content: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct KnowledgeItem {
    pub id: Uuid,
    pub source_path: String,
    pub source_type: String,
    pub chunk_index: u32,
    pub content: String,
    pub tags: Vec<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct AskResult {
    pub answer: String,
    pub sources: Vec<SearchResult>,
}

#[derive(Debug, Clone)]
pub enum SearchMode {
    Semantic,
    FullText,
}

#[derive(Debug, Clone)]
pub enum EmbedScope {
    All,
    Changed,
    Path(String),
}

#[derive(Debug, Clone)]
pub struct PersistedChannelState {
    pub channel: String,
    pub status: String,
    pub config: serde_json::Value,
    pub allowlist: Vec<String>,
    pub paired_users: HashMap<String, Option<Uuid>>,
    pub allow_all: bool,
    pub default_workspace_id: Option<Uuid>,
    pub pairing_code: Option<String>,
    pub connected_at: u64,
    pub last_message_at: Option<u64>,
}

impl KnowledgeStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, KnowledgeError> {
        fs::create_dir_all(&data_dir)?;
        let store = Self {
            db_path: data_dir.join("penguin.db"),
        };
        store.init()?;
        Ok(store)
    }

    pub fn ingest_path(
        &self,
        path: &Path,
        tags: &[String],
    ) -> Result<IngestSummary, KnowledgeError> {
        let files = collect_files(path)?;
        if files.is_empty() {
            return Err(KnowledgeError::InvalidInput(format!(
                "no readable files found at {}",
                path.display()
            )));
        }

        let mut summary = IngestSummary {
            files: 0,
            chunks: 0,
            skipped: 0,
        };

        let mut conn = self.open()?;
        for file in files {
            match ingest_file(&mut conn, &file, tags) {
                Ok(chunks) => {
                    summary.files += 1;
                    summary.chunks += chunks;
                }
                Err(_) => {
                    summary.skipped += 1;
                }
            }
        }

        Ok(summary)
    }

    pub fn embed(&self, scope: EmbedScope) -> Result<EmbedSummary, KnowledgeError> {
        let conn = self.open()?;
        let items = select_embedding_targets(&conn, scope)?;
        let mut embedded = 0;
        let mut skipped = 0;

        for item in items {
            if item.content.trim().is_empty() {
                skipped += 1;
                continue;
            }
            let vector = embed_text(&item.content);
            let vector_json = serde_json::to_string(&vector)
                .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
            conn.execute(
                "INSERT INTO embeddings (item_id, vector, model, dim, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(item_id) DO UPDATE SET
                    vector = excluded.vector,
                    model = excluded.model,
                    dim = excluded.dim,
                    created_at = excluded.created_at",
                params![
                    item.id.to_string(),
                    vector_json,
                    EMBED_MODEL,
                    EMBED_DIM as u32,
                    unix_timestamp()
                ],
            )?;
            embedded += 1;
        }

        Ok(EmbedSummary {
            embedded,
            skipped,
            model: EMBED_MODEL.to_string(),
        })
    }

    pub fn search(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<SearchResult>, KnowledgeError> {
        let conn = self.open()?;
        match mode {
            SearchMode::Semantic => semantic_search(&conn, query, limit),
            SearchMode::FullText => fulltext_search(&conn, query, limit),
        }
    }

    pub fn ask(&self, question: &str, top_k: usize) -> Result<AskResult, KnowledgeError> {
        let conn = self.open()?;
        let mut sources = semantic_search(&conn, question, top_k)?;
        if sources.is_empty() {
            sources = fulltext_search(&conn, question, top_k)?;
        }

        let answer = if sources.is_empty() {
            "No relevant sources found.".to_string()
        } else {
            build_extractive_answer(&sources)
        };

        Ok(AskResult { answer, sources })
    }

    pub fn recent_items(&self, limit: usize) -> Result<Vec<KnowledgeItem>, KnowledgeError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare(
            "SELECT id, source_path, source_type, chunk_index, content, tags, updated_at
            FROM knowledge_items
            ORDER BY updated_at DESC
            LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(KnowledgeItem {
                id: parse_uuid(row.get::<_, String>(0)?),
                source_path: row.get(1)?,
                source_type: row.get(2)?,
                chunk_index: row.get::<_, i64>(3)? as u32,
                content: row.get(4)?,
                tags: parse_tags(row.get::<_, Option<String>>(5)?),
                updated_at: row.get::<_, i64>(6)? as u64,
            })
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn store_message(&self, record: &MessageRecord) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        conn.execute(
            "INSERT OR REPLACE INTO messages
            (id, direction, channel, sender, recipient, thread, message, workspace_id, status, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.id.to_string(),
                record.direction,
                record.channel,
                record.from,
                record.to,
                record.thread,
                record.message,
                record.workspace_id.map(|id| id.to_string()),
                record.status,
                record.created_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn store_run(&self, record: &RunRecord) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        conn.execute(
            "INSERT OR REPLACE INTO runs
            (id, task, mode, status, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                record.id.to_string(),
                record.task,
                record.mode,
                record.status,
                record.created_at as i64,
                record.updated_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn load_workspaces(&self) -> Result<Vec<WorkspaceRecord>, KnowledgeError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, created_at
            FROM workspaces
            ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WorkspaceRecord {
                id: parse_uuid(row.get::<_, String>(0)?),
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get::<_, i64>(3)? as u64,
            })
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn store_workspace(&self, record: &WorkspaceRecord) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        conn.execute(
            "INSERT OR REPLACE INTO workspaces (id, name, description, created_at)
            VALUES (?1, ?2, ?3, ?4)",
            params![
                record.id.to_string(),
                &record.name,
                &record.description,
                record.created_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn load_routing_rules(&self) -> Result<Vec<RoutingRuleRecord>, KnowledgeError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare(
            "SELECT workspace_id, rules, updated_at
            FROM routing_rules
            ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let rules_json: String = row.get(1)?;
            let rules = serde_json::from_str(&rules_json).unwrap_or(serde_json::Value::Null);
            Ok(RoutingRuleRecord {
                workspace_id: parse_uuid(row.get::<_, String>(0)?),
                rules,
                updated_at: row.get::<_, i64>(2)? as u64,
            })
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn store_routing_rule(&self, record: &RoutingRuleRecord) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        let rules_json = serde_json::to_string(&record.rules)
            .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
        conn.execute(
            "INSERT OR REPLACE INTO routing_rules (workspace_id, rules, updated_at)
            VALUES (?1, ?2, ?3)",
            params![
                record.workspace_id.to_string(),
                rules_json,
                record.updated_at as i64
            ],
        )?;
        Ok(())
    }

    pub fn load_policies(&self) -> Result<Vec<(Uuid, PolicyRules)>, KnowledgeError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare(
            "SELECT workspace_id, read, write, exec
            FROM policies",
        )?;
        let rows = stmt.query_map([], |row| {
            let exec_json: String = row.get(3)?;
            let exec = serde_json::from_str::<Vec<String>>(&exec_json).unwrap_or_default();
            Ok((
                parse_uuid(row.get::<_, String>(0)?),
                PolicyRules {
                    read: row.get::<_, i64>(1)? != 0,
                    write: row.get::<_, i64>(2)? != 0,
                    exec,
                },
            ))
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn store_policy(
        &self,
        workspace_id: Uuid,
        rules: &PolicyRules,
    ) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        let exec_json = serde_json::to_string(&rules.exec)
            .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
        conn.execute(
            "INSERT OR REPLACE INTO policies (workspace_id, read, write, exec, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                workspace_id.to_string(),
                if rules.read { 1 } else { 0 },
                if rules.write { 1 } else { 0 },
                exec_json,
                unix_timestamp() as i64
            ],
        )?;
        Ok(())
    }

    pub fn load_channels(&self) -> Result<Vec<PersistedChannelState>, KnowledgeError> {
        let conn = self.open()?;
        let mut stmt = conn.prepare(
            "SELECT
                channel,
                status,
                config,
                allowlist,
                paired_users,
                allow_all,
                default_workspace_id,
                pairing_code,
                connected_at,
                last_message_at
            FROM channels",
        )?;
        let rows = stmt.query_map([], |row| {
            let config_json: String = row.get(2)?;
            let allowlist_json: String = row.get(3)?;
            let paired_users_json: String = row.get(4)?;
            let default_workspace_raw: Option<String> = row.get(6)?;
            let paired_users_raw =
                serde_json::from_str::<HashMap<String, Option<String>>>(&paired_users_json)
                    .unwrap_or_default();
            let paired_users = paired_users_raw
                .into_iter()
                .map(|(user, workspace)| (user, workspace.and_then(|id| Uuid::parse_str(&id).ok())))
                .collect();

            Ok(PersistedChannelState {
                channel: row.get(0)?,
                status: row.get(1)?,
                config: serde_json::from_str(&config_json).unwrap_or(serde_json::Value::Null),
                allowlist: serde_json::from_str(&allowlist_json).unwrap_or_default(),
                paired_users,
                allow_all: row.get::<_, i64>(5)? != 0,
                default_workspace_id: default_workspace_raw
                    .and_then(|id| Uuid::parse_str(&id).ok()),
                pairing_code: row.get(7)?,
                connected_at: row.get::<_, i64>(8)? as u64,
                last_message_at: row.get::<_, Option<i64>>(9)?.map(|value| value as u64),
            })
        })?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn store_channel(&self, state: &PersistedChannelState) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        let config_json = serde_json::to_string(&state.config)
            .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
        let allowlist_json = serde_json::to_string(&state.allowlist)
            .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
        let paired_users_raw: HashMap<String, Option<String>> = state
            .paired_users
            .iter()
            .map(|(user, workspace)| (user.clone(), workspace.map(|id| id.to_string())))
            .collect();
        let paired_users_json = serde_json::to_string(&paired_users_raw)
            .map_err(|err| KnowledgeError::Parse(err.to_string()))?;
        conn.execute(
            "INSERT OR REPLACE INTO channels (
                channel,
                status,
                config,
                allowlist,
                paired_users,
                allow_all,
                default_workspace_id,
                pairing_code,
                connected_at,
                last_message_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &state.channel,
                &state.status,
                config_json,
                allowlist_json,
                paired_users_json,
                if state.allow_all { 1 } else { 0 },
                state.default_workspace_id.map(|id| id.to_string()),
                &state.pairing_code,
                state.connected_at as i64,
                state.last_message_at.map(|value| value as i64)
            ],
        )?;
        Ok(())
    }

    fn init(&self) -> Result<(), KnowledgeError> {
        let conn = self.open()?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS runs (
                id TEXT PRIMARY KEY,
                task TEXT,
                mode TEXT,
                status TEXT,
                created_at INTEGER,
                updated_at INTEGER
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                direction TEXT,
                channel TEXT,
                sender TEXT,
                recipient TEXT,
                thread TEXT,
                message TEXT,
                workspace_id TEXT,
                status TEXT,
                created_at INTEGER
            );
            CREATE TABLE IF NOT EXISTS knowledge_items (
                id TEXT PRIMARY KEY,
                source_path TEXT NOT NULL,
                source_type TEXT NOT NULL,
                title TEXT,
                content TEXT NOT NULL,
                chunk_index INTEGER NOT NULL,
                tags TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_knowledge_source
                ON knowledge_items(source_path);
            CREATE TABLE IF NOT EXISTS embeddings (
                item_id TEXT PRIMARY KEY,
                vector TEXT NOT NULL,
                model TEXT NOT NULL,
                dim INTEGER NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workspaces (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS routing_rules (
                workspace_id TEXT PRIMARY KEY,
                rules TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS policies (
                workspace_id TEXT PRIMARY KEY,
                read INTEGER NOT NULL,
                write INTEGER NOT NULL,
                exec TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS channels (
                channel TEXT PRIMARY KEY,
                status TEXT NOT NULL,
                config TEXT NOT NULL,
                allowlist TEXT NOT NULL,
                paired_users TEXT NOT NULL,
                allow_all INTEGER NOT NULL,
                default_workspace_id TEXT,
                pairing_code TEXT,
                connected_at INTEGER NOT NULL,
                last_message_at INTEGER
            );",
        )?;
        Ok(())
    }

    fn open(&self) -> Result<Connection, KnowledgeError> {
        Ok(Connection::open(&self.db_path)?)
    }
}

struct EmbeddingTarget {
    id: Uuid,
    content: String,
    updated_at: u64,
}

fn collect_files(path: &Path) -> Result<Vec<PathBuf>, KnowledgeError> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file() {
            files.push(entry.path().to_path_buf());
        }
    }
    Ok(files)
}

fn ingest_file(
    conn: &mut Connection,
    path: &Path,
    tags: &[String],
) -> Result<usize, KnowledgeError> {
    let source_type = source_type_for(path);
    let metadata = fs::metadata(path)?;
    if source_type != "audio" && metadata.len() as usize > MAX_FILE_BYTES {
        return Err(KnowledgeError::InvalidInput(format!(
            "file too large: {}",
            path.display()
        )));
    }
    let chunks = if source_type == "audio" {
        vec![format!(
            "Audio file: {}. Transcription pending.",
            path.display()
        )]
    } else {
        let bytes = fs::read(path)?;
        let content = String::from_utf8(bytes)
            .map_err(|_| KnowledgeError::InvalidInput("non-text file".to_string()))?;
        chunk_text(&content)
    };
    if chunks.is_empty() {
        return Err(KnowledgeError::InvalidInput("empty content".to_string()));
    }

    let now = unix_timestamp();
    let tags_json =
        serde_json::to_string(tags).map_err(|err| KnowledgeError::Parse(err.to_string()))?;

    let source_path = path.display().to_string();
    conn.execute(
        "DELETE FROM embeddings WHERE item_id IN (
            SELECT id FROM knowledge_items WHERE source_path = ?1
        )",
        params![source_path.clone()],
    )?;
    conn.execute(
        "DELETE FROM knowledge_items WHERE source_path = ?1",
        params![source_path],
    )?;

    let chunk_count = chunks.len();
    let tx = conn.transaction()?;
    for (index, chunk) in chunks.into_iter().enumerate() {
        tx.execute(
            "INSERT INTO knowledge_items
            (id, source_path, source_type, title, content, chunk_index, tags, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                Uuid::new_v4().to_string(),
                path.display().to_string(),
                source_type,
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("file"),
                chunk,
                index as u32,
                tags_json,
                now,
                now
            ],
        )?;
    }
    tx.commit()?;
    Ok(chunk_count)
}

fn select_embedding_targets(
    conn: &Connection,
    scope: EmbedScope,
) -> Result<Vec<EmbeddingTarget>, KnowledgeError> {
    let mut targets = Vec::new();
    match scope {
        EmbedScope::All => {
            let mut stmt = conn.prepare("SELECT id, content, updated_at FROM knowledge_items")?;
            let rows = stmt.query_map([], |row| {
                Ok(EmbeddingTarget {
                    id: parse_uuid(row.get::<_, String>(0)?),
                    content: row.get(1)?,
                    updated_at: row.get::<_, i64>(2)? as u64,
                })
            })?;
            for row in rows {
                targets.push(row?);
            }
        }
        EmbedScope::Changed => {
            let mut stmt = conn.prepare(
                "SELECT ki.id, ki.content, ki.updated_at, e.created_at
                FROM knowledge_items ki
                LEFT JOIN embeddings e ON e.item_id = ki.id",
            )?;
            let rows = stmt.query_map([], |row| {
                let updated_at = row.get::<_, i64>(2)? as u64;
                let embedded_at: Option<i64> = row.get(3)?;
                Ok((
                    EmbeddingTarget {
                        id: parse_uuid(row.get::<_, String>(0)?),
                        content: row.get(1)?,
                        updated_at,
                    },
                    embedded_at.map(|ts| ts as u64),
                ))
            })?;
            for row in rows {
                let (target, embedded_at) = row?;
                if embedded_at.map(|ts| ts < target.updated_at).unwrap_or(true) {
                    targets.push(target);
                }
            }
        }
        EmbedScope::Path(path) => {
            let pattern = if Path::new(&path).is_dir() {
                format!("{path}%")
            } else {
                path.clone()
            };
            let mut stmt = conn.prepare(
                "SELECT id, content, updated_at FROM knowledge_items
                WHERE source_path LIKE ?1",
            )?;
            let rows = stmt.query_map(params![pattern], |row| {
                Ok(EmbeddingTarget {
                    id: parse_uuid(row.get::<_, String>(0)?),
                    content: row.get(1)?,
                    updated_at: row.get::<_, i64>(2)? as u64,
                })
            })?;
            for row in rows {
                targets.push(row?);
            }
        }
    }
    Ok(targets)
}

fn semantic_search(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<SearchResult>, KnowledgeError> {
    let query_vector = embed_text(query);
    let mut stmt = conn.prepare(
        "SELECT ki.id, ki.source_path, ki.chunk_index, ki.content, ki.tags, e.vector
        FROM embeddings e
        JOIN knowledge_items ki ON ki.id = e.item_id",
    )?;
    let rows = stmt.query_map([], |row| {
        let vector_json: String = row.get(5)?;
        let vector: Vec<f32> = serde_json::from_str(&vector_json).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
        })?;
        Ok((
            SearchResult {
                id: parse_uuid(row.get::<_, String>(0)?),
                source_path: row.get(1)?,
                chunk_index: row.get::<_, i64>(2)? as u32,
                score: 0.0,
                content: row.get(3)?,
                tags: parse_tags(row.get::<_, Option<String>>(4)?),
            },
            vector,
        ))
    })?;

    let mut scored = Vec::new();
    for row in rows {
        let (mut result, vector) = row?;
        result.score = dot(&query_vector, &vector);
        scored.push(result);
    }

    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    scored.truncate(limit);
    Ok(scored)
}

fn fulltext_search(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<SearchResult>, KnowledgeError> {
    let terms = tokenize(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }

    let mut params_list: Vec<String> = Vec::new();
    let mut where_clauses = Vec::new();
    for term in &terms {
        where_clauses.push("lower(content) LIKE ?".to_string());
        params_list.push(format!("%{}%", term));
    }
    let where_clause = where_clauses.join(" AND ");
    let sql = format!(
        "SELECT id, source_path, chunk_index, content, tags FROM knowledge_items WHERE {}",
        where_clause
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params_list.iter()), |row| {
        Ok(SearchResult {
            id: parse_uuid(row.get::<_, String>(0)?),
            source_path: row.get(1)?,
            chunk_index: row.get::<_, i64>(2)? as u32,
            score: 0.0,
            content: row.get(3)?,
            tags: parse_tags(row.get::<_, Option<String>>(4)?),
        })
    })?;

    let mut results = Vec::new();
    for row in rows {
        results.push(row?);
    }

    for result in &mut results {
        let text = result.content.to_lowercase();
        let mut matches = 0;
        for term in &terms {
            if text.contains(term) {
                matches += 1;
            }
        }
        result.score = matches as f32 / terms.len() as f32;
    }

    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    results.truncate(limit);
    Ok(results)
}

fn build_extractive_answer(sources: &[SearchResult]) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Found {} relevant sources.", sources.len()));
    for (idx, source) in sources.iter().take(3).enumerate() {
        let preview = snippet(&source.content, 200);
        lines.push(format!(
            "{}. {} [{}#{}]",
            idx + 1,
            preview,
            source.source_path,
            source.chunk_index
        ));
    }
    lines.join("\n")
}

fn chunk_text(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < chars.len() {
        let end = (start + CHUNK_SIZE).min(chars.len());
        let chunk: String = chars[start..end].iter().collect();
        chunks.push(chunk);
        if end == chars.len() {
            break;
        }
        start = end.saturating_sub(CHUNK_OVERLAP);
    }
    chunks
}

fn source_type_for(path: &Path) -> &'static str {
    if is_audio_file(path) {
        "audio"
    } else if is_chat_log(path) {
        "chat"
    } else {
        "file"
    }
}

fn is_audio_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg"
    )
}

fn is_chat_log(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name.contains("chat") || name.ends_with(".jsonl") || name.ends_with(".log")
}

fn embed_text(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0f32; EMBED_DIM];
    for token in tokenize(text) {
        let mut hasher = DefaultHasher::new();
        token.hash(&mut hasher);
        let idx = (hasher.finish() as usize) % EMBED_DIM;
        vector[idx] += 1.0;
    }
    normalize(&mut vector);
    vector
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn normalize(vector: &mut [f32]) {
    let mut sum = 0.0;
    for value in vector.iter() {
        sum += value * value;
    }
    let norm = sum.sqrt();
    if norm > 0.0 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn parse_tags(raw: Option<String>) -> Vec<String> {
    raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default()
}

fn parse_uuid(raw: String) -> Uuid {
    Uuid::parse_str(&raw).unwrap_or_else(|_| Uuid::new_v4())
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

fn unix_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_secs())
        .unwrap_or(0)
}
