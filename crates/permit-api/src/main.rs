#![forbid(unsafe_code)]

use permit_api::{AppState, router};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
};
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "permit_api=info,tower_http=info".into()),
        )
        .init();
    let database = std::env::var_os("PERMIT_MIRROR_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("permit-mirror.sqlite"));
    let frontend = std::env::var_os("PERMIT_MIRROR_FRONTEND")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("frontend/dist"));
    let port = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(8080);
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = tokio::net::TcpListener::bind(address).await?;
    info!(%address, database = %database.display(), "Permit Mirror listening on loopback");
    axum::serve(listener, router(AppState::open(database)?, frontend)).await?;
    Ok(())
}
