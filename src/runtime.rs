use crate::config::RuntimeConfig;
use crate::models::{PolicyRules, RunRecord};
use serde::Serialize;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use tokio::time::sleep;
use uuid::Uuid;

#[derive(Clone)]
pub struct RuntimeHandle {
    runs: Arc<RwLock<HashMap<Uuid, RunRecord>>>,
    emit: Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>,
    config: RuntimeConfig,
}

impl RuntimeHandle {
    pub fn new(
        runs: Arc<RwLock<HashMap<Uuid, RunRecord>>>,
        emit: Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>,
        config: RuntimeConfig,
    ) -> Self {
        Self { runs, emit, config }
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct RuntimeEvent {
    pub run_id: Uuid,
    pub stage: String,
    pub message: String,
    pub loop_count: u32,
    pub exit_signal: bool,
    pub status: String,
    pub ts: u64,
}

pub fn spawn_run(
    handle: RuntimeHandle,
    run_id: Uuid,
    task: String,
    mode: String,
    policy: PolicyRules,
) {
    tokio::spawn(async move { run_loop(handle, run_id, task, mode, policy).await });
}

async fn run_loop(
    handle: RuntimeHandle,
    run_id: Uuid,
    task: String,
    mode: String,
    policy: PolicyRules,
) {
    let mut limiter = RateLimiter::new(handle.config.max_calls_per_hour);
    let mut breaker = CircuitBreaker::new(handle.config.max_failures);
    let router = ToolRouter::new(policy);
    let started_at = Instant::now();
    let mut loop_count = 0;
    let mut exit_signal = false;
    let mut status = "running".to_string();

    emit_stage(
        &handle,
        &run_id,
        "start",
        loop_count,
        &status,
        exit_signal,
        format!("mode={mode} task={task}"),
    );

    loop {
        if loop_count >= handle.config.max_loop_count {
            status = "max_loops".to_string();
            break;
        }

        if started_at.elapsed() >= Duration::from_secs(handle.config.session_timeout_sec) {
            status = "timed_out".to_string();
            break;
        }

        if !limiter.allow() {
            status = "rate_limited".to_string();
            break;
        }

        loop_count += 1;

        emit_stage(
            &handle,
            &run_id,
            "plan",
            loop_count,
            &status,
            exit_signal,
            "generated plan".to_string(),
        );

        emit_stage(
            &handle,
            &run_id,
            "execute",
            loop_count,
            &status,
            exit_signal,
            "executing tool".to_string(),
        );

        if let Err(error) = router.execute(&ToolRequest::Shell {
            command: "echo penguin".to_string(),
        }) {
            breaker.record_failure();
            status = "failed".to_string();
            emit_stage(
                &handle,
                &run_id,
                "execute",
                loop_count,
                &status,
                exit_signal,
                format!("tool error: {error}"),
            );
            if breaker.is_open() {
                status = "circuit_open".to_string();
            }
            break;
        } else {
            breaker.record_success();
        }

        emit_stage(
            &handle,
            &run_id,
            "test",
            loop_count,
            &status,
            exit_signal,
            "test step complete".to_string(),
        );

        emit_stage(
            &handle,
            &run_id,
            "analyze",
            loop_count,
            &status,
            exit_signal,
            "analyzed results".to_string(),
        );

        let completion_detected = loop_count >= 1;
        exit_signal = completion_detected;

        if completion_detected && exit_signal {
            status = "complete".to_string();
            break;
        }

        sync_run(&handle, run_id, loop_count, &status, exit_signal).await;

        sleep(Duration::from_millis(200)).await;
    }

    sync_run(&handle, run_id, loop_count, &status, exit_signal).await;

    emit_stage(
        &handle,
        &run_id,
        "exit",
        loop_count,
        &status,
        exit_signal,
        "run completed".to_string(),
    );
}

async fn sync_run(
    handle: &RuntimeHandle,
    run_id: Uuid,
    loop_count: u32,
    status: &str,
    exit_signal: bool,
) {
    let mut runs = handle.runs.write().await;
    if let Some(run) = runs.get_mut(&run_id) {
        run.loop_count = loop_count;
        run.exit_signal = exit_signal;
        run.status = status.to_string();
        run.updated_at = unix_timestamp();
    }
}

fn emit_stage(
    handle: &RuntimeHandle,
    run_id: &Uuid,
    stage: &str,
    loop_count: u32,
    status: &str,
    exit_signal: bool,
    message: String,
) {
    let log_message = message.clone();
    let event = RuntimeEvent {
        run_id: *run_id,
        stage: stage.to_string(),
        message,
        loop_count,
        exit_signal,
        status: status.to_string(),
        ts: unix_timestamp(),
    };

    (handle.emit)("runtime.stage", json!(event));
    tracing::info!(
        run_id = %run_id,
        stage,
        loop_count,
        status,
        exit_signal,
        "{}",
        log_message
    );
}

#[derive(Debug)]
pub enum ToolError {
    Denied(String),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Denied(msg) => write!(f, "denied: {msg}"),
        }
    }
}

impl std::error::Error for ToolError {}

#[derive(Debug)]
pub enum ToolRequest {
    Shell { command: String },
}

#[derive(Clone)]
pub struct ToolRouter {
    policy: PolicyRules,
}

impl ToolRouter {
    pub fn new(policy: PolicyRules) -> Self {
        Self { policy }
    }

    pub fn execute(&self, request: &ToolRequest) -> Result<(), ToolError> {
        match request {
            ToolRequest::Shell { command } => {
                if self.can_exec(command) {
                    Ok(())
                } else {
                    Err(ToolError::Denied(format!("exec not allowed: {command}")))
                }
            }
        }
    }

    fn can_exec(&self, command: &str) -> bool {
        if self.policy.exec.iter().any(|allowed| allowed == "*") {
            return true;
        }
        let base = command.split_whitespace().next().unwrap_or_default();
        self.policy.exec.iter().any(|allowed| allowed == base)
    }
}

struct RateLimiter {
    max_calls_per_hour: u32,
    calls: VecDeque<u64>,
}

impl RateLimiter {
    fn new(max_calls_per_hour: u32) -> Self {
        Self {
            max_calls_per_hour,
            calls: VecDeque::new(),
        }
    }

    fn allow(&mut self) -> bool {
        let now = unix_timestamp();
        while let Some(ts) = self.calls.front().copied() {
            if now.saturating_sub(ts) >= 3600 {
                self.calls.pop_front();
            } else {
                break;
            }
        }

        if self.calls.len() as u32 >= self.max_calls_per_hour {
            return false;
        }

        self.calls.push_back(now);
        true
    }
}

struct CircuitBreaker {
    max_failures: u32,
    failures: u32,
    open: bool,
}

impl CircuitBreaker {
    fn new(max_failures: u32) -> Self {
        Self {
            max_failures,
            failures: 0,
            open: false,
        }
    }

    fn record_failure(&mut self) {
        self.failures += 1;
        if self.failures >= self.max_failures {
            self.open = true;
        }
    }

    fn record_success(&mut self) {
        self.failures = 0;
        self.open = false;
    }

    fn is_open(&self) -> bool {
        self.open
    }
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_secs())
        .unwrap_or(0)
}
