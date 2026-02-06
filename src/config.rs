use directories::ProjectDirs;
use serde::Deserialize;
use std::{env, fs, path::PathBuf};

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub gateway: GatewayConfig,
    pub logging: LoggingConfig,
    #[serde(default)]
    pub runtime: RuntimeConfig,
    pub data_dir: Option<PathBuf>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GatewayConfig {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Deserialize, Clone)]
pub struct LoggingConfig {
    pub level: String,
    pub json: bool,
}

#[derive(Debug, Deserialize, Clone)]
pub struct RuntimeConfig {
    pub max_calls_per_hour: u32,
    pub max_failures: u32,
    pub session_timeout_sec: u64,
    pub max_loop_count: u32,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            max_calls_per_hour: 100,
            max_failures: 3,
            session_timeout_sec: 86_400,
            max_loop_count: 12,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ConfigSource {
    Env(PathBuf),
    Local(PathBuf),
    User(PathBuf),
    Default,
}

impl std::fmt::Display for ConfigSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Env(path) => write!(f, "env({})", path.display()),
            Self::Local(path) => write!(f, "local({})", path.display()),
            Self::User(path) => write!(f, "user({})", path.display()),
            Self::Default => write!(f, "default"),
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(toml::de::Error),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "config IO error: {err}"),
            Self::Parse(err) => write!(f, "config parse error: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(err: toml::de::Error) -> Self {
        Self::Parse(err)
    }
}

impl Config {
    pub fn load() -> Result<(Self, ConfigSource), ConfigError> {
        if let Ok(path) = env::var("PENGUIN_CONFIG") {
            let path = PathBuf::from(path);
            let config = Self::from_path(&path)?;
            return Ok((config, ConfigSource::Env(path)));
        }

        for path in local_paths() {
            if path.exists() {
                let config = Self::from_path(&path)?;
                return Ok((config, ConfigSource::Local(path)));
            }
        }

        if let Some(user_path) = user_config_path() {
            if user_path.exists() {
                let config = Self::from_path(&user_path)?;
                return Ok((config, ConfigSource::User(user_path)));
            }
        }

        Ok((Self::default(), ConfigSource::Default))
    }

    pub fn resolve_data_dir(&self) -> PathBuf {
        self.data_dir.clone().unwrap_or_else(default_data_dir)
    }

    fn from_path(path: &PathBuf) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path)?;
        Ok(toml::from_str(&raw)?)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gateway: GatewayConfig {
                host: "127.0.0.1".to_string(),
                port: 18_789,
            },
            logging: LoggingConfig {
                level: "info".to_string(),
                json: false,
            },
            runtime: RuntimeConfig::default(),
            data_dir: None,
        }
    }
}

fn local_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        paths.push(cwd.join("penguin.toml"));
        paths.push(cwd.join("configs").join("penguin.toml"));
    }
    paths
}

fn user_config_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("com", "penguin", "Penguin")?;
    Some(dirs.config_dir().join("config.toml"))
}

fn default_data_dir() -> PathBuf {
    ProjectDirs::from("com", "penguin", "Penguin")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".penguin"))
}
