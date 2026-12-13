#![allow(async_fn_in_trait)]

#[macro_use]
extern crate tracing;

#[cfg(all(feature = "dev", not(debug_assertions)))]
compile_error!(
    "The dev feature is enabled, which is not intended for production use. Please disable it before deploying."
);

pub mod db;
mod error;
mod logging;
mod routes;
pub mod services;
#[cfg(test)]
mod tests;

use std::env;
use std::sync::Arc;

pub use error::{Error, Result};
use rocket::{Build, Rocket, routes};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

use crate::db::PostgresDb;
use crate::services::{Data as DataService, GroupService, TokenService};

const CF_TEAM_NAME: &str = "DATAANS_WEB_SERVER_CF_TEAM_NAME";
const CF_AUD: &str = "DATAANS_WEB_CF_AUD";
const DATABASE_URL: &str = "DATAANS_WEB_SERVER_DATABASE_URL";
const GROUP_TOKEN_KEY: &str = "DATAANS_WEB_SERVER_GROUP_TOKEN_KEY";

pub struct State<D, S> {
    pub cf_team_name: String,
    pub cf_aud: String,
    pub data_service: DataService<D>,
    pub group_service: GroupService<D, S>,
    pub file_saver: Arc<S>,
}

// Tests always use the local file system storage.
#[cfg(any(feature = "fs", test))]
pub type WebServerState = State<PostgresDb, crate::services::Fs>;

#[cfg(any(feature = "fs", test))]
async fn prepare_file_loader() -> crate::services::Fs {
    use std::path::PathBuf;

    const FILES_DIR: &str = "DATAANS_WEB_SERVER_FILES_DIR";

    let files_dir = PathBuf::from(env::var(FILES_DIR).unwrap_or_else(|_| String::from("dist")));
    if !files_dir.exists() {
        std::fs::create_dir_all(&files_dir)
            .inspect_err(|err| {
                error!(?err, ?files_dir, "Failed to create files directory");
            })
            .expect("Failed to create files directory");
    }

    crate::services::Fs::new(files_dir)
}

#[cfg(all(feature = "tigris", not(feature = "fs"), not(test)))]
async fn prepare_file_loader() -> crate::services::Tigris {
    use aws_config::{BehaviorVersion, load_defaults};

    const BUCKET_NAME: &str = "DATAANS_WEB_SERVER_S3_BUCKET";

    crate::services::Tigris::new(
        load_defaults(BehaviorVersion::latest()).await,
        env::var(BUCKET_NAME).expect("S3 bucket name env var should be set"),
    )
}

#[cfg(all(feature = "tigris", not(feature = "fs"), not(test)))]
pub type WebServerState = State<PostgresDb, crate::services::Tigris>;

impl WebServerState {
    pub async fn new() -> WebServerState {
        #[cfg(not(feature = "dev"))]
        let (cf_team_name, cf_aud) = (
            env::var(CF_TEAM_NAME).expect("Cloudflare team name env var should be set"),
            env::var(CF_AUD).expect("Cloudflare AUD env var should be set"),
        );
        // The `dev` build does not verify authentication tokens, so Cloudflare settings are not needed.
        #[cfg(feature = "dev")]
        let (cf_team_name, cf_aud) = (
            env::var(CF_TEAM_NAME).unwrap_or_default(),
            env::var(CF_AUD).unwrap_or_default(),
        );

        let pool = PgPoolOptions::new()
            .max_connections(16)
            .min_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(3))
            .connect_lazy(&env::var(DATABASE_URL).expect("database url env var should be set"))
            .expect("can not connect to postgresql db");

        sqlx::migrate!().run(&pool).await.expect("Failed to run migrations");

        #[cfg(not(feature = "dev"))]
        let group_token_key = env::var(GROUP_TOKEN_KEY).expect("group token signing key env var should be set");
        // The `dev` build uses a well-known key, so it does not need to be configured.
        #[cfg(feature = "dev")]
        let group_token_key =
            env::var(GROUP_TOKEN_KEY).unwrap_or_else(|_| String::from("dataans-dev-group-token-signing-key"));
        let token_service =
            TokenService::new(group_token_key.as_bytes()).expect("group token signing key should be valid");

        Self::with(cf_team_name, cf_aud, pool, prepare_file_loader().await, token_service)
    }
}

impl<S> State<PostgresDb, S> {
    pub fn with(
        cf_team_name: String,
        cf_aud: String,
        pool: PgPool,
        file_saver: S,
        token_service: TokenService,
    ) -> Self {
        let db = Arc::new(PostgresDb::new(pool));
        let file_saver = Arc::new(file_saver);

        Self {
            cf_team_name,
            cf_aud,
            data_service: DataService::new(Arc::clone(&db)),
            group_service: GroupService::new(db, Arc::clone(&file_saver), token_service),
            file_saver,
        }
    }
}

/// Builds the web server with all routes mounted.
fn build_rocket(state: WebServerState) -> Rocket<Build> {
    rocket::build()
        .manage(state)
        .mount(
            "/data",
            routes![
                routes::blocks,
                routes::operations,
                routes::add_operations,
                routes::purge_operations,
            ],
        )
        .mount("/file", file_routes())
        .mount(
            "/group",
            routes![routes::create_group, routes::authenticate_group, routes::delete_group,],
        )
        .mount(
            "/health",
            routes![routes::health, routes::health_auth, routes::cf_token],
        )
}

fn file_routes() -> Vec<rocket::Route> {
    // TODO(#222): remove legacy file routes when all clients have migrated their files to groups.
    #[allow(deprecated)]
    let legacy_routes = routes![routes::download_legacy, routes::delete_legacy];

    let mut file_routes = routes![routes::upload, routes::download, routes::exists, routes::delete,];
    file_routes.extend(legacy_routes);

    file_routes
}

#[rocket::main]
async fn main() -> std::result::Result<(), Box<rocket::Error>> {
    logging::init_tracing();

    #[cfg(feature = "dev")]
    warn!("The dev feature is enabled: authentication is disabled and a dummy authorization page is served");

    let state = WebServerState::new().await;

    let _rocket = build_rocket(state).launch().await?;

    Ok(())
}
