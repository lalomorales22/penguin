use crate::config::LoggingConfig;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

pub struct Telemetry {
    pub run_id: Uuid,
    run_span: tracing::Span,
}

impl Telemetry {
    pub fn enter(&self) -> tracing::span::Entered<'_> {
        self.run_span.enter()
    }
}

pub fn init(logging: &LoggingConfig) -> Telemetry {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(logging.level.clone()));

    if logging.json {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .json()
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .init();
    }

    let run_id = Uuid::new_v4();
    let run_span = tracing::info_span!("run", run_id = %run_id);

    Telemetry { run_id, run_span }
}
