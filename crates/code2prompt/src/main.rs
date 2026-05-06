use anyhow::Result;
use clap::Parser;

#[cfg(feature = "logging")]
fn init_logging() {
    use tracing_subscriber::{EnvFilter, fmt};
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();
}

// ──────────────────────────────────────────────────────────────
//  Entry point
// ──────────────────────────────────────────────────────────────
fn main() -> Result<()> {
    #[cfg(feature = "logging")]
    init_logging();
    let args = code2prompt::ui::cli::Cli::parse();
    code2prompt::app_controller::run(args)
}
