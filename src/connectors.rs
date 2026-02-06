use reqwest::Client;
use serde_json::{json, Value};

#[derive(Debug)]
pub enum ConnectorError {
    InvalidConfig(String),
    Transport(String),
    Upstream { status: u16, body: String },
}

impl std::fmt::Display for ConnectorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid connector config: {msg}"),
            Self::Transport(msg) => write!(f, "transport error: {msg}"),
            Self::Upstream { status, body } => {
                write!(f, "upstream error {status}: {body}")
            }
        }
    }
}

impl std::error::Error for ConnectorError {}

#[derive(Debug, Clone)]
pub struct DeliveryReceipt {
    pub provider_id: Option<String>,
    pub details: Option<String>,
}

pub async fn verify_connection(
    client: &Client,
    channel: &str,
    config: &Value,
) -> Result<Option<String>, ConnectorError> {
    if is_mock(config) {
        return Ok(Some("mock connector enabled".to_string()));
    }

    match channel {
        "discord" => verify_discord(client, config).await,
        "whatsapp" | "iphone" => verify_bridge(client, channel, config).await,
        _ => Ok(Some("generic connector connected".to_string())),
    }
}

pub async fn send_message(
    client: &Client,
    channel: &str,
    config: &Value,
    to: &str,
    message: &str,
    thread: Option<&str>,
) -> Result<DeliveryReceipt, ConnectorError> {
    if is_mock(config) {
        return Ok(DeliveryReceipt {
            provider_id: None,
            details: Some("mock send accepted".to_string()),
        });
    }

    match channel {
        "discord" => send_discord(client, config, to, message).await,
        "whatsapp" | "iphone" => send_bridge(client, channel, config, to, message, thread).await,
        _ => Ok(DeliveryReceipt {
            provider_id: None,
            details: Some("generic connector accepted message".to_string()),
        }),
    }
}

async fn verify_discord(client: &Client, config: &Value) -> Result<Option<String>, ConnectorError> {
    let token = discord_token(config)?;
    let response = client
        .get("https://discord.com/api/v10/users/@me")
        .header("Authorization", format!("Bot {token}"))
        .send()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    if !status.is_success() {
        return Err(ConnectorError::Upstream {
            status: status.as_u16(),
            body,
        });
    }

    let details = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|payload| {
            let username = payload
                .get("global_name")
                .and_then(|value| value.as_str())
                .or_else(|| payload.get("username").and_then(|value| value.as_str()));
            username.map(|name| format!("discord bot ready ({name})"))
        })
        .unwrap_or_else(|| "discord bot ready".to_string());

    Ok(Some(details))
}

async fn send_discord(
    client: &Client,
    config: &Value,
    to: &str,
    message: &str,
) -> Result<DeliveryReceipt, ConnectorError> {
    let token = discord_token(config)?;
    if to.trim().is_empty() {
        return Err(ConnectorError::InvalidConfig(
            "discord target channel id is required".to_string(),
        ));
    }

    let url = format!("https://discord.com/api/v10/channels/{to}/messages");
    let response = client
        .post(url)
        .header("Authorization", format!("Bot {token}"))
        .json(&json!({ "content": message }))
        .send()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    if !status.is_success() {
        return Err(ConnectorError::Upstream {
            status: status.as_u16(),
            body,
        });
    }

    let provider_id = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|payload| {
            payload
                .get("id")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())
        });

    Ok(DeliveryReceipt {
        provider_id,
        details: Some("discord message sent".to_string()),
    })
}

async fn verify_bridge(
    client: &Client,
    channel: &str,
    config: &Value,
) -> Result<Option<String>, ConnectorError> {
    let base = bridge_base_url(config)?;
    let response = client
        .get(format!("{base}/health"))
        .send()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    if !status.is_success() {
        return Err(ConnectorError::Upstream {
            status: status.as_u16(),
            body,
        });
    }

    Ok(Some(format!("{channel} bridge connected")))
}

async fn send_bridge(
    client: &Client,
    channel: &str,
    config: &Value,
    to: &str,
    message: &str,
    thread: Option<&str>,
) -> Result<DeliveryReceipt, ConnectorError> {
    let base = bridge_base_url(config)?;
    let payload = json!({
        "channel": channel,
        "to": to,
        "message": message,
        "thread": thread
    });

    let preferred = format!("{base}/{channel}/send");
    if let Ok(receipt) = post_bridge_send(client, &preferred, &payload).await {
        return Ok(receipt);
    }

    let fallback = format!("{base}/send");
    post_bridge_send(client, &fallback, &payload).await
}

async fn post_bridge_send(
    client: &Client,
    url: &str,
    payload: &Value,
) -> Result<DeliveryReceipt, ConnectorError> {
    let response = client
        .post(url)
        .json(payload)
        .send()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| ConnectorError::Transport(err.to_string()))?;
    if !status.is_success() {
        return Err(ConnectorError::Upstream {
            status: status.as_u16(),
            body,
        });
    }

    let provider_id = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|payload| {
            payload
                .get("id")
                .and_then(|value| value.as_str())
                .or_else(|| payload.get("message_id").and_then(|value| value.as_str()))
                .map(|value| value.to_string())
        });

    Ok(DeliveryReceipt {
        provider_id,
        details: Some("bridge message sent".to_string()),
    })
}

fn discord_token(config: &Value) -> Result<&str, ConnectorError> {
    config
        .get("token")
        .and_then(|value| value.as_str())
        .or_else(|| config.get("bot_token").and_then(|value| value.as_str()))
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ConnectorError::InvalidConfig("discord token is required".to_string()))
}

fn bridge_base_url(config: &Value) -> Result<String, ConnectorError> {
    let raw = config
        .get("relay")
        .and_then(|value| value.as_str())
        .or_else(|| config.get("bridge_host").and_then(|value| value.as_str()))
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            ConnectorError::InvalidConfig("relay or bridge_host is required".to_string())
        })?;

    if raw.starts_with("http://") || raw.starts_with("https://") {
        Ok(raw.trim_end_matches('/').to_string())
    } else {
        Ok(format!("http://{}", raw.trim_end_matches('/')))
    }
}

fn is_mock(config: &Value) -> bool {
    config
        .get("mock")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}
