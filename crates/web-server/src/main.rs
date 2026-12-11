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

use std::env;
use std::sync::Arc;

pub use error::{Error, Result};
use rocket::routes;
use sqlx::postgres::PgPoolOptions;

use crate::db::PostgresDb;
use crate::services::{Data as DataService, UserService};

const CF_TEAM_NAME: &str = "DATAANS_WEB_SERVER_CF_TEAM_NAME";
const CF_AUD: &str = "DATAANS_WEB_CF_AUD";
const DATABASE_URL: &str = "DATAANS_WEB_SERVER_DATABASE_URL";

pub struct State<D, S> {
    pub cf_team_name: String,
    pub cf_aud: String,
    pub data_service: DataService<D>,
    pub user_service: UserService<D>,
    pub file_saver: S,
}

#[cfg(feature = "fs")]
pub type WebServerState = State<PostgresDb, crate::services::Fs>;

#[cfg(feature = "fs")]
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

#[cfg(feature = "tigris")]
async fn prepare_file_loader() -> crate::services::Tigris {
    use aws_config::{BehaviorVersion, load_defaults};

    const BUCKET_NAME: &str = "DATAANS_WEB_SERVER_S3_BUCKET";

    crate::services::Tigris::new(
        load_defaults(BehaviorVersion::latest()).await,
        env::var(BUCKET_NAME).expect("S3 bucket name env var should be set"),
    )
}

#[cfg(feature = "tigris")]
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

        let db = Arc::new(PostgresDb::new(pool));

        Self {
            cf_team_name,
            cf_aud,
            data_service: DataService::new(Arc::clone(&db)),
            user_service: UserService::new(Arc::clone(&db)),
            file_saver: prepare_file_loader().await,
        }
    }
}

#[rocket::main]
async fn main() -> std::result::Result<(), Box<rocket::Error>> {
    logging::init_tracing();

    #[cfg(feature = "dev")]
    warn!("The dev feature is enabled: authentication is disabled and a dummy authorization page is served");

    let state = WebServerState::new().await;

    let _rocket = rocket::build()
        .manage(state)
        .mount(
            "/data",
            routes![routes::blocks, routes::operations, routes::add_operations,],
        )
        .mount("/file", routes![routes::upload, routes::download, routes::exists,])
        .mount("/user", routes![routes::get_user, routes::init_user,])
        .mount(
            "/health",
            routes![routes::health, routes::health_auth, routes::cf_token],
        )
        .launch()
        .await?;

    Ok(())
}
