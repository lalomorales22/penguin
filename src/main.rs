mod cli;
mod config;
mod connectors;
mod gateway;
mod knowledge;
mod models;
mod reel;
mod runtime;
mod telemetry;

use clap::Parser;
use cli::{
    Cli, Command, FishArgs, HatchArgs, HuddleArgs, LookArgs, NestCommand, NestCreateArgs,
    NestPolicyArgs, PreenArgs, ReelArgs, SlideCommand, SlideShowArgs, SlideStartArgs,
    SlideStopArgs, StashAskArgs, StashCommand, StashEmbedArgs, StashIngestArgs, StashRecentArgs,
    StashSearchArgs, SwimCommand, SwimConnectArgs, SwimPairArgs,
};
use config::Config;
use models::{
    ChannelConnectRequest, ChannelConnectResponse, ChannelPairRequest, ChannelPairResponse,
    DoctorRequest, DoctorResponse, KnowledgeAskRequest, KnowledgeAskResponse,
    KnowledgeEmbedRequest, KnowledgeEmbedResponse, KnowledgeIngestRequest, KnowledgeIngestResponse,
    KnowledgeRecentResponse, KnowledgeSearchRequest, KnowledgeSearchResponse, LogListResponse,
    MessageInboundRequest, MessageInboundResponse, MessageInboxResponse, MessageSendRequest,
    MessageSendResponse, PolicyRules, PolicyUpsertRequest, PolicyUpsertResponse, RoutingRuleRecord,
    RoutingRulesRequest, RunCreateRequest, RunRecord, RunStopRequest, RunsListResponse,
    SetupInitRequest, SetupInitResponse, SystemStatusResponse, WorkspaceCreateRequest,
    WorkspaceRecord,
};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::error::Error;
use std::io;
use std::process::Command as ProcessCommand;
use std::thread;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let (config, source) = Config::load()?;
    let telemetry = telemetry::init(&config.logging);
    let _run_guard = telemetry.enter();

    tracing::info!(
        run_id = %telemetry.run_id,
        config_source = %source,
        data_dir = %config.resolve_data_dir().display(),
        "penguin starting"
    );

    match cli.command {
        None => {
            tracing::info!("launch command invoked (default)");
            launch_gateway(&config, false).await?;
        }
        Some(Command::Launch(args)) => {
            tracing::info!("launch command invoked");
            launch_gateway(&config, args.no_open).await?;
        }
        Some(Command::Hatch(args)) => {
            tracing::info!("hatch command invoked");
            let client = GatewayClient::new(&config);
            handle_hatch(&client, args).await?;
        }
        Some(Command::Walk) => {
            tracing::info!("walk command invoked");
            gateway::run(&config).await?;
        }
        Some(Command::Look(args)) => {
            tracing::info!("look command invoked");
            let client = GatewayClient::new(&config);
            handle_look(&client, args).await?;
        }
        Some(Command::Fish(args)) => {
            tracing::info!("fish command invoked");
            let client = GatewayClient::new(&config);
            handle_fish(&client, args).await?;
        }
        Some(Command::Swim(command)) => {
            tracing::info!("swim command invoked");
            let client = GatewayClient::new(&config);
            handle_swim(&client, command).await?;
        }
        Some(Command::Slide(command)) => {
            tracing::info!("slide command invoked");
            let client = GatewayClient::new(&config);
            handle_slide(&client, command).await?;
        }
        Some(Command::Nest(command)) => {
            tracing::info!("nest command invoked");
            let client = GatewayClient::new(&config);
            handle_nest(&client, command).await?;
        }
        Some(Command::Huddle(args)) => {
            tracing::info!("huddle command invoked");
            let client = GatewayClient::new(&config);
            handle_huddle(&client, args).await?;
        }
        Some(Command::Preen(args)) => {
            tracing::info!("preen command invoked");
            let client = GatewayClient::new(&config);
            handle_preen(&client, args).await?;
        }
        Some(Command::Stash(command)) => {
            tracing::info!("stash command invoked");
            let client = GatewayClient::new(&config);
            handle_stash(&client, command).await?;
        }
        Some(Command::Reel(args)) => {
            tracing::info!("reel command invoked");
            handle_reel(args)?;
        }
    }

    Ok(())
}

async fn launch_gateway(config: &Config, no_open: bool) -> Result<(), Box<dyn Error>> {
    if !no_open {
        open_dashboard(config);
    }
    gateway::run(config).await?;
    Ok(())
}

fn open_dashboard(config: &Config) {
    let url = format!(
        "http://{}:{}/dashboard",
        config.gateway.host, config.gateway.port
    );
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));

        let launcher = if cfg!(target_os = "macos") {
            Some("open")
        } else if cfg!(target_os = "windows") {
            Some("cmd")
        } else {
            Some("xdg-open")
        };

        if let Some(launcher) = launcher {
            let result = if launcher == "cmd" {
                ProcessCommand::new(launcher)
                    .args(["/C", "start", &url])
                    .spawn()
            } else {
                ProcessCommand::new(launcher).arg(&url).spawn()
            };

            if let Err(error) = result {
                tracing::warn!(%error, "failed to open dashboard automatically");
            }
        }
    });
}

struct GatewayClient {
    base_url: String,
    client: Client,
}

impl GatewayClient {
    fn new(config: &Config) -> Self {
        Self {
            base_url: format!("http://{}:{}", config.gateway.host, config.gateway.port),
            client: Client::new(),
        }
    }

    async fn get_json<R: DeserializeOwned>(&self, path: &str) -> Result<R, Box<dyn Error>> {
        let url = format!("{}{}", self.base_url, path);
        let response = self.client.get(url).send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(Box::new(io::Error::new(
                io::ErrorKind::Other,
                format!("gateway error {status}: {text}"),
            )));
        }
        let parsed = serde_json::from_str(&text)?;
        Ok(parsed)
    }

    async fn get_text(&self, path: &str) -> Result<String, Box<dyn Error>> {
        let url = format!("{}{}", self.base_url, path);
        let response = self.client.get(url).send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(Box::new(io::Error::new(
                io::ErrorKind::Other,
                format!("gateway error {status}: {text}"),
            )));
        }
        Ok(text)
    }

    async fn post_json<T: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &T,
    ) -> Result<R, Box<dyn Error>> {
        let url = format!("{}{}", self.base_url, path);
        let response = self.client.post(url).json(body).send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(Box::new(io::Error::new(
                io::ErrorKind::Other,
                format!("gateway error {status}: {text}"),
            )));
        }
        let parsed = serde_json::from_str(&text)?;
        Ok(parsed)
    }
}

async fn handle_hatch(client: &GatewayClient, args: HatchArgs) -> Result<(), Box<dyn Error>> {
    let request = SetupInitRequest {
        mode: args.mode,
        workspace_id: args.workspace,
        name: args.name,
        description: args.description,
        checks: args.checks.as_deref().map(split_csv).unwrap_or_default(),
    };
    let response: SetupInitResponse = client.post_json("/v1/setup/init", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_look(client: &GatewayClient, args: LookArgs) -> Result<(), Box<dyn Error>> {
    let status: SystemStatusResponse = client.get_json("/v1/system/status").await?;
    let runs: RunsListResponse = client.get_json("/v1/runs").await?;
    let inbox: MessageInboxResponse = client.get_json("/v1/messages/inbox?limit=5").await?;
    let memory: KnowledgeRecentResponse = client.get_json("/v1/knowledge/recent?limit=5").await?;
    let logs: LogListResponse = client.get_json("/v1/logs?limit=5").await?;
    let _ = client.get_text("/dashboard").await?;

    println!("status: {}", status.status);
    println!("runs: {}", runs.runs.len());
    println!("inbox: {}", inbox.messages.len());
    println!("memory items: {}", memory.items.len());
    println!("logs: {}", logs.logs.len());
    println!("dashboard: ok");

    if args.verbose {
        println!("\n--- system status ---");
        println!("{}", serde_json::to_string_pretty(&status)?);
        println!("\n--- runs ---");
        println!("{}", serde_json::to_string_pretty(&runs)?);
        println!("\n--- inbox ---");
        println!("{}", serde_json::to_string_pretty(&inbox)?);
        println!("\n--- memory ---");
        println!("{}", serde_json::to_string_pretty(&memory)?);
        println!("\n--- logs ---");
        println!("{}", serde_json::to_string_pretty(&logs)?);
    }

    Ok(())
}

async fn handle_fish(client: &GatewayClient, args: FishArgs) -> Result<(), Box<dyn Error>> {
    if args.inbound {
        let from = args
            .from
            .ok_or_else(|| missing_arg("--from is required when --inbound is set"))?;
        let request = MessageInboundRequest {
            channel: args.channel,
            from,
            message: args.message,
            thread: args.thread,
            workspace_id: args.workspace,
        };
        let response: MessageInboundResponse =
            client.post_json("/v1/messages/inbound", &request).await?;
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        let to = args
            .to
            .ok_or_else(|| missing_arg("--to is required for outbound messages"))?;
        let request = MessageSendRequest {
            channel: args.channel,
            to,
            message: args.message,
            thread: args.thread,
            workspace_id: args.workspace,
        };
        let response: MessageSendResponse = client.post_json("/v1/messages/send", &request).await?;
        println!("{}", serde_json::to_string_pretty(&response)?);
    }
    Ok(())
}

fn handle_reel(args: ReelArgs) -> Result<(), Box<dyn Error>> {
    if args.loading || args.input.is_none() {
        reel::play_loading(args.width, args.height, args.fps, args.duration)?;
    } else if let Some(input) = args.input {
        reel::play_video(&input, args.width, args.height, args.fps)?;
    }
    Ok(())
}

async fn handle_swim(client: &GatewayClient, command: SwimCommand) -> Result<(), Box<dyn Error>> {
    match command {
        SwimCommand::Connect(args) => handle_swim_connect(client, args).await,
        SwimCommand::Pair(args) => handle_swim_pair(client, args).await,
    }
}

async fn handle_slide(client: &GatewayClient, command: SlideCommand) -> Result<(), Box<dyn Error>> {
    match command {
        SlideCommand::Start(args) => handle_slide_start(client, args).await,
        SlideCommand::List => {
            let response: RunsListResponse = client.get_json("/v1/runs").await?;
            println!("{}", serde_json::to_string_pretty(&response)?);
            Ok(())
        }
        SlideCommand::Show(args) => handle_slide_show(client, args).await,
        SlideCommand::Stop(args) => handle_slide_stop(client, args).await,
    }
}

async fn handle_slide_start(
    client: &GatewayClient,
    args: SlideStartArgs,
) -> Result<(), Box<dyn Error>> {
    let request = RunCreateRequest {
        task: args.task,
        mode: args.mode,
        workspace_id: args.workspace,
    };
    let response: RunRecord = client.post_json("/v1/runs", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_slide_show(
    client: &GatewayClient,
    args: SlideShowArgs,
) -> Result<(), Box<dyn Error>> {
    let response: RunRecord = client.get_json(&format!("/v1/runs/{}", args.id)).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_slide_stop(
    client: &GatewayClient,
    args: SlideStopArgs,
) -> Result<(), Box<dyn Error>> {
    let request = RunStopRequest {
        reason: args.reason,
    };
    let response: RunRecord = client
        .post_json(&format!("/v1/runs/{}/stop", args.id), &request)
        .await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_nest(client: &GatewayClient, command: NestCommand) -> Result<(), Box<dyn Error>> {
    match command {
        NestCommand::Create(args) => handle_nest_create(client, args).await,
        NestCommand::Policy(args) => handle_nest_policy(client, args).await,
    }
}

async fn handle_nest_create(
    client: &GatewayClient,
    args: NestCreateArgs,
) -> Result<(), Box<dyn Error>> {
    let request = WorkspaceCreateRequest {
        name: args.name,
        description: args.description,
    };
    let response: WorkspaceRecord = client.post_json("/v1/workspaces", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_nest_policy(
    client: &GatewayClient,
    args: NestPolicyArgs,
) -> Result<(), Box<dyn Error>> {
    let mut exec = split_csv(&args.exec);
    if exec.is_empty() {
        exec.push("echo".to_string());
    }
    let request = PolicyUpsertRequest {
        workspace_id: args.workspace,
        rules: PolicyRules {
            read: args.read.unwrap_or(true),
            write: args.write.unwrap_or(false),
            exec,
        },
    };
    let response: PolicyUpsertResponse = client.post_json("/v1/policies", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_preen(client: &GatewayClient, args: PreenArgs) -> Result<(), Box<dyn Error>> {
    let request = DoctorRequest {
        checks: args.checks.as_deref().map(split_csv).unwrap_or_default(),
    };
    let response: DoctorResponse = client.post_json("/v1/system/doctor", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_stash(client: &GatewayClient, command: StashCommand) -> Result<(), Box<dyn Error>> {
    match command {
        StashCommand::Ingest(args) => handle_stash_ingest(client, args).await,
        StashCommand::Embed(args) => handle_stash_embed(client, args).await,
        StashCommand::Search(args) => handle_stash_search(client, args).await,
        StashCommand::Ask(args) => handle_stash_ask(client, args).await,
        StashCommand::Recent(args) => handle_stash_recent(client, args).await,
    }
}

async fn handle_stash_ingest(
    client: &GatewayClient,
    args: StashIngestArgs,
) -> Result<(), Box<dyn Error>> {
    let request = KnowledgeIngestRequest {
        path: args.path,
        tags: args.tags.as_deref().map(split_csv).unwrap_or_default(),
    };
    let response: KnowledgeIngestResponse =
        client.post_json("/v1/knowledge/ingest", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_stash_embed(
    client: &GatewayClient,
    args: StashEmbedArgs,
) -> Result<(), Box<dyn Error>> {
    let request = KnowledgeEmbedRequest {
        scope: args.scope,
        path: args.path,
    };
    let response: KnowledgeEmbedResponse =
        client.post_json("/v1/knowledge/embed", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_stash_search(
    client: &GatewayClient,
    args: StashSearchArgs,
) -> Result<(), Box<dyn Error>> {
    let request = KnowledgeSearchRequest {
        query: args.query,
        mode: args.mode,
        limit: Some(args.limit),
    };
    let response: KnowledgeSearchResponse =
        client.post_json("/v1/knowledge/search", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_stash_ask(
    client: &GatewayClient,
    args: StashAskArgs,
) -> Result<(), Box<dyn Error>> {
    let request = KnowledgeAskRequest {
        question: args.question,
        top_k: Some(args.top_k),
        mode: args.mode,
        model: args.model.clone(),
        provider: args.model.map(|_| "ollama".to_string()),
    };
    let response: KnowledgeAskResponse = client.post_json("/v1/knowledge/ask", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_stash_recent(
    client: &GatewayClient,
    args: StashRecentArgs,
) -> Result<(), Box<dyn Error>> {
    let response: KnowledgeRecentResponse = client
        .get_json(&format!("/v1/knowledge/recent?limit={}", args.limit))
        .await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_swim_connect(
    client: &GatewayClient,
    args: SwimConnectArgs,
) -> Result<(), Box<dyn Error>> {
    let mut config = serde_json::Map::new();
    if let Some(token) = args.token {
        config.insert("token".to_string(), json!(token));
    }
    if let Some(session) = args.session {
        config.insert("session".to_string(), json!(session));
    }
    if let Some(pairing_code) = args.pairing_code {
        config.insert("pairing_code".to_string(), json!(pairing_code));
    }
    if let Some(relay) = args.relay {
        config.insert("relay".to_string(), json!(relay));
    }
    if let Some(bridge_host) = args.bridge_host {
        config.insert("bridge_host".to_string(), json!(bridge_host));
    }
    if let Some(allow) = args.allow {
        let allowlist = split_csv(&allow);
        config.insert("allowlist".to_string(), json!(allowlist));
    }
    if args.allow_all {
        config.insert("allow_all".to_string(), json!(true));
    }
    if args.mock {
        config.insert("mock".to_string(), json!(true));
    }
    if let Some(workspace_id) = args.workspace {
        config.insert("workspace_id".to_string(), json!(workspace_id));
    }

    let request = ChannelConnectRequest {
        channel: args.channel,
        config: Value::Object(config),
    };
    let response: ChannelConnectResponse =
        client.post_json("/v1/channels/connect", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_swim_pair(
    client: &GatewayClient,
    args: SwimPairArgs,
) -> Result<(), Box<dyn Error>> {
    let request = ChannelPairRequest {
        channel: args.channel,
        user: args.user,
        workspace_id: args.workspace,
    };
    let response: ChannelPairResponse = client.post_json("/v1/channels/pair", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

async fn handle_huddle(client: &GatewayClient, args: HuddleArgs) -> Result<(), Box<dyn Error>> {
    let mut rules = serde_json::Map::new();
    if let Some(channels) = args.channels {
        rules.insert("channels".to_string(), json!(split_csv(&channels)));
    }
    if let Some(users) = args.users {
        rules.insert("users".to_string(), json!(split_csv(&users)));
    }
    if let Some(threads) = args.threads {
        rules.insert("threads".to_string(), json!(split_csv(&threads)));
    }
    if let Some(priority) = args.priority {
        rules.insert("priority".to_string(), json!(priority));
    }

    let request = RoutingRulesRequest {
        workspace_id: args.workspace,
        rules: Value::Object(rules),
    };
    let response: RoutingRuleRecord = client.post_json("/v1/routing/rules", &request).await?;
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}

fn split_csv(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .map(|item| item.to_string())
        .collect()
}

fn missing_arg(message: &str) -> Box<dyn Error> {
    Box::new(io::Error::new(io::ErrorKind::InvalidInput, message))
}
