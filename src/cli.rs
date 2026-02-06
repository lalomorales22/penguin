use clap::{Args, Parser, Subcommand};
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(
    name = "penguin",
    version,
    about = "Local-first AI agent CLI and gateway"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    #[command(alias = "start", about = "Start gateway and open the dashboard")]
    Launch(LaunchArgs),
    Hatch(HatchArgs),
    Walk,
    Look(LookArgs),
    Fish(FishArgs),
    #[command(subcommand)]
    Swim(SwimCommand),
    #[command(subcommand)]
    Slide(SlideCommand),
    #[command(subcommand)]
    Nest(NestCommand),
    Huddle(HuddleArgs),
    Preen(PreenArgs),
    #[command(subcommand)]
    Stash(StashCommand),
    Reel(ReelArgs),
}

#[derive(Args, Debug)]
pub struct LaunchArgs {
    /// Start gateway without opening the dashboard in a browser.
    #[arg(long)]
    pub no_open: bool,
}

#[derive(Args, Debug)]
pub struct HatchArgs {
    #[arg(long, default_value = "interactive")]
    pub mode: String,
    #[arg(long)]
    pub workspace: Option<Uuid>,
    #[arg(long)]
    pub name: Option<String>,
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub checks: Option<String>,
}

#[derive(Args, Debug)]
pub struct LookArgs {
    #[arg(long)]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct FishArgs {
    #[arg(long)]
    pub channel: String,
    #[arg(long)]
    pub message: String,
    #[arg(long)]
    pub to: Option<String>,
    #[arg(long)]
    pub from: Option<String>,
    #[arg(long)]
    pub inbound: bool,
    #[arg(long)]
    pub thread: Option<String>,
    #[arg(long)]
    pub workspace: Option<Uuid>,
}

#[derive(Subcommand, Debug)]
pub enum SwimCommand {
    Connect(SwimConnectArgs),
    Pair(SwimPairArgs),
}

#[derive(Subcommand, Debug)]
pub enum SlideCommand {
    Start(SlideStartArgs),
    List,
    Show(SlideShowArgs),
    Stop(SlideStopArgs),
}

#[derive(Args, Debug)]
pub struct SlideStartArgs {
    #[arg(long)]
    pub task: String,
    #[arg(long, default_value = "autonomous")]
    pub mode: String,
    #[arg(long)]
    pub workspace: Option<Uuid>,
}

#[derive(Args, Debug)]
pub struct SlideShowArgs {
    #[arg(long)]
    pub id: Uuid,
}

#[derive(Args, Debug)]
pub struct SlideStopArgs {
    #[arg(long)]
    pub id: Uuid,
    #[arg(long, default_value = "user_request")]
    pub reason: String,
}

#[derive(Subcommand, Debug)]
pub enum NestCommand {
    Create(NestCreateArgs),
    Policy(NestPolicyArgs),
}

#[derive(Args, Debug)]
pub struct NestCreateArgs {
    #[arg(long)]
    pub name: Option<String>,
    #[arg(long)]
    pub description: Option<String>,
}

#[derive(Args, Debug)]
pub struct NestPolicyArgs {
    #[arg(long)]
    pub workspace: Uuid,
    #[arg(long)]
    pub read: Option<bool>,
    #[arg(long)]
    pub write: Option<bool>,
    #[arg(long, default_value = "echo")]
    pub exec: String,
}

#[derive(Args, Debug)]
pub struct SwimConnectArgs {
    #[arg(long)]
    pub channel: String,
    #[arg(long)]
    pub token: Option<String>,
    #[arg(long)]
    pub session: Option<String>,
    #[arg(long)]
    pub pairing_code: Option<String>,
    #[arg(long)]
    pub relay: Option<String>,
    #[arg(long)]
    pub bridge_host: Option<String>,
    #[arg(long)]
    pub allow: Option<String>,
    #[arg(long)]
    pub allow_all: bool,
    #[arg(long)]
    pub mock: bool,
    #[arg(long)]
    pub workspace: Option<Uuid>,
}

#[derive(Args, Debug)]
pub struct SwimPairArgs {
    #[arg(long)]
    pub channel: String,
    #[arg(long)]
    pub user: String,
    #[arg(long)]
    pub workspace: Option<Uuid>,
}

#[derive(Args, Debug)]
pub struct HuddleArgs {
    #[arg(long)]
    pub workspace: Uuid,
    #[arg(long)]
    pub channels: Option<String>,
    #[arg(long)]
    pub users: Option<String>,
    #[arg(long)]
    pub threads: Option<String>,
    #[arg(long)]
    pub priority: Option<u32>,
}

#[derive(Args, Debug)]
pub struct PreenArgs {
    #[arg(long)]
    pub checks: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum StashCommand {
    Ingest(StashIngestArgs),
    Embed(StashEmbedArgs),
    Search(StashSearchArgs),
    Ask(StashAskArgs),
    Recent(StashRecentArgs),
}

#[derive(Args, Debug)]
pub struct StashIngestArgs {
    #[arg(long)]
    pub path: String,
    #[arg(long)]
    pub tags: Option<String>,
}

#[derive(Args, Debug)]
pub struct StashEmbedArgs {
    #[arg(long, default_value = "changed")]
    pub scope: String,
    #[arg(long)]
    pub path: Option<String>,
}

#[derive(Args, Debug)]
pub struct StashSearchArgs {
    #[arg(long)]
    pub query: String,
    #[arg(long, default_value = "semantic")]
    pub mode: String,
    #[arg(long, default_value_t = 10)]
    pub limit: u32,
}

#[derive(Args, Debug)]
pub struct StashAskArgs {
    #[arg(long)]
    pub question: String,
    #[arg(long, default_value_t = 5)]
    pub top_k: u32,
    #[arg(long, default_value = "rag")]
    pub mode: String,
    #[arg(long)]
    pub model: Option<String>,
}

#[derive(Args, Debug)]
pub struct StashRecentArgs {
    #[arg(long, default_value_t = 25)]
    pub limit: u32,
}

#[derive(Args, Debug)]
pub struct ReelArgs {
    #[arg(long)]
    pub input: Option<String>,
    #[arg(long, default_value_t = 96)]
    pub width: u32,
    #[arg(long, default_value_t = 54)]
    pub height: u32,
    #[arg(long, default_value_t = 12)]
    pub fps: u32,
    #[arg(long)]
    pub loading: bool,
    #[arg(long, default_value_t = 4)]
    pub duration: u64,
}
