mod config;
mod codec;
mod server;
mod resolver;
mod cache;
mod authority;

use anyhow::Result;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let cfg = config::Config::default();
    info!("starting berry-dns bind={:?}", cfg.bind);
    server::run(cfg).await?;
    Ok(())
}
