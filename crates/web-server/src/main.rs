use web_server::{WebServerState, build_rocket, init_tracing};

#[rocket::main]
async fn main() -> Result<(), Box<rocket::Error>> {
    init_tracing();

    #[cfg(feature = "dev")]
    tracing::warn!("The dev feature is enabled: authentication is disabled and a dummy authorization page is served");

    let state = WebServerState::new().await;

    let _rocket = build_rocket(state).launch().await?;

    Ok(())
}
