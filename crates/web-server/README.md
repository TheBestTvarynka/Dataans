# web-server

This crate implements the sync/back up server.

The purpose of this sync server is to back up user's data and sync this data between devices. More info: [`sync_server.md`](../../doc/sync_server.md).

## Local development

1. Preparations:
  ```bash
  # Set up local Postgres database. For example, using Docker:
  docker run -d --name dataans-pg -e POSTGRES_PASSWORD=<password> -v <local dir path>:/var/lib/postgresql/data -p 5432:5432 postgres

  # Logging level
  export DATAANS_WEB_SERVER_LOG=trace

  # Set up database URL:
  export DATAANS_WEB_SERVER_DATABASE_URL=<postgres connection url>
  ```
2. Set up files storage.
  1. If you plan to use your local file system as file storage, then do the following:
     ```bash
     export files_dir=<dir for user files>
     mkdir $files_dir
     export DATAANS_WEB_SERVER_FILES_DIR=$files_dir
     ```
  2. Or if you plan to use any AWS S3 compatible object storage for storing user's files, then do the following:
     ```bash
     export DATAANS_WEB_SERVER_S3_BUCKET=<bucket name>
     export AWS_ACCESS_KEY_ID=<key id>
     export AWS_ENDPOINT_URL_S3=<endpoint url>
     export AWS_REGION=<region>
     export AWS_SECRET_ACCESS_KEY=<secret>
     export BUCKET_NAME=<bucket name>
     ```
3. Run the sync server (from this directory, so the `Rocket.toml` is picked up; the server listens on `http://localhost:8000`):
  1. If you decided to use local fs as file storage:
     ```bash
     cargo run --no-default-features --features fs,dev
     ```
  2. If you decided to use AWS S3 compatible storage:
     ```bash
     cargo run --features dev
     ```

The `dev` feature (debug builds only):

* Disables authentication: requests without the Cloudflare Access token are accepted.
  The `DATAANS_WEB_SERVER_CF_TEAM_NAME` and `DATAANS_WEB_CF_AUD` env vars are not required.
* Serves [`authorize.dev.html`](./authorize.dev.html) instead of [`authorize.html`](./authorize.html).
  This page generates a dummy (unsigned) JWT, so the Dataans app can sign in without Cloudflare Access.

Group tokens and the `dataans_version` header are still checked in the `dev` build.
Set the hex-encoded group token signing key (at least 32 bytes, i.e. 64 hex characters) before running the server:

```bash
export DATAANS_WEB_SERVER_GROUP_TOKEN_KEY=$(openssl rand -hex 32)
```

### Tests

The integration tests run the whole web server against a fresh PostgreSQL database per test (created with `sqlx::test`).
Point `DATABASE_URL` to a PostgreSQL server where the user can create databases:

```bash
DATABASE_URL=postgres://postgres:<password>@localhost:5432/postgres cargo test
```

Tests always use the local file system as file storage.

### Database queries

The `.sqlx` directory contains query metadata for offline builds (`SQLX_OFFLINE=true`).
Regenerate it after changing SQL queries or migrations:

```bash
cargo install sqlx-cli --no-default-features --features postgres,rustls
# Create a new migration file:
sqlx migrate add <name>
# Apply migrations and regenerate the query metadata:
DATABASE_URL=<postgres connection url> sqlx migrate run
DATABASE_URL=<postgres connection url> cargo sqlx prepare -- --no-default-features --features fs,dev
```

### Testing with the Dataans app

Run a test Dataans instance with its own data directory, so your everyday app data (configs, database, files, profile, logs) stays untouched:

```bash
cd dataans
DATAANS_APP_DATA_DIR=/tmp/dataans-test-1 cargo tauri dev
```

Then open the *App info* window, enter `http://localhost:8000/` in the sync server URL field, click the cloud button, and sign in.
The app prefills this field with the `sync-server-url` value from the `[app]` section of its config (`$DATAANS_APP_DATA_DIR/configs/config.toml`).

To test synchronization between devices, run one more instance with a different data directory.
It reuses the debug binary and the frontend served by the first instance's `trunk`:

```bash
DATAANS_APP_DATA_DIR=/tmp/dataans-test-2 ../target/debug/dataans
```

For the second instance, use the same password and the passphrase generated during the first sign-in.
All instances try to register the same global visibility shortcut, so set a different `app-toggle` in the `[app]` section of each test instance config (`$DATAANS_APP_DATA_DIR/configs/config.toml`).

## Deployment

Currently, the app is deployed using the [fly.io](https://fly.io/) cloud provider. Thus, this guide is focused on deployment using fly.io.
If you want to deploy the sync server anywhere else, then you need to alter the guide manually.

1. Prepare the Postgres database. You can use [Fly Postgres](https://fly.io/docs/postgres/) or any other database provided. For example, [Neon](https://neon.com/). Note the Postgres connection URL.
2. Install `fly` CLI: https://fly.io/docs/flyctl/install/.
3. Launch the app:
   ```bash
   fly launch
   ```
4. Set all needed secrets:
   ```bash
   # Auth
   fly secrets set DATAANS_WEB_SERVER_CF_TEAM_NAME=<team name>
   fly secrets set DATAANS_WEB_CF_AUD=<AUD>

   # Group access tokens signing key: hex-encoded, at least 32 bytes (64 hex characters).
   # For example, `openssl rand -hex 32`.
   fly secrets set DATAANS_WEB_SERVER_GROUP_TOKEN_KEY=<hex-encoded key>

   # Database
   fly secrets set DATAANS_WEB_SERVER_DATABASE_URL=<postgres connection url>

   # Files (object) storage
   fly secrets set DATAANS_WEB_SERVER_S3_BUCKET=<bucket name>
   fly secrets set AWS_ACCESS_KEY_ID=<key id>
   fly secrets set AWS_ENDPOINT_URL_S3=<endpoint url>
   fly secrets set AWS_REGION=<region>
   fly secrets set AWS_SECRET_ACCESS_KEY=<secret>
   fly secrets set BUCKET_NAME=<bucket name>
   ```
5. Deploy the app:
   ```bash
   fly deploy
   ```
6. Set the server URL in the `[app]` section of the Dataans app config on every device, so the app offers this server when signing in:
   ```toml
   sync-server-url = "https://<your domain>/"
   ```
