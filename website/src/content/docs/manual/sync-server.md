---
title: Run your own sync server
description: Requirements, settings and deployment of a personal Dataans sync server.
---

The sync server is a small program written in Rust. Its source code is in the same repository as the app, in the [`crates/web-server`](https://github.com/TheBestTvarynka/Dataans/tree/main/crates/web-server) directory.

This page is for people who know how to deploy a web application.

## Read this first

> [!WARNING]
> The app can sign in only to `https://backup.dataans.com` and to a server on `localhost`. This list is built into the app. If your server has another domain, you must change one file and [build the app yourself](#allow-your-domain-in-the-app).

Other things to know:

* **One server is for one person.** The server has no user accounts. Everyone who passes Cloudflare Access uses the same storage.
* **You need Cloudflare Access.** It is the only supported way of sign-in in release builds.
* **The versions must match.** The app and the server must have the same major and minor version.

## What you need

| Part | Purpose |
| --- | --- |
| PostgreSQL database | Keeps groups and encrypted operations |
| File storage | Keeps encrypted files. An S3 compatible storage or a local directory |
| Domain on Cloudflare | Cloudflare Access protects this domain |
| A place to run the server | [fly.io](https://fly.io/) or any other machine |

```mermaid
flowchart LR
  App[Dataans app] --> CF[Cloudflare Access]
  CF --> S[Sync server]
  S --> DB[(PostgreSQL)]
  S --> F[(S3 or local files)]
```

## Step 1. Set up Cloudflare Access

1. Add your domain to Cloudflare. The traffic to the server must go through Cloudflare.
2. In the Cloudflare Zero Trust dashboard, create a **self-hosted** application for the server domain.
3. Add a policy that allows only your own email.
4. Do not turn on the **HTTP Only** cookie setting for the application. The server sign-in page must read this cookie.
5. Write down the **team name**. It is the first part of `<team name>.cloudflareaccess.com`.
6. Write down the **Application Audience (AUD) tag** of the application.

The server checks the Cloudflare token of the requests itself. It uses the team name and the AUD tag for that.

## Step 2. Choose the file storage

The storage is chosen when the server is built:

| Cargo feature | Storage | How to build |
| --- | --- | --- |
| `tigris` (default) | Any S3 compatible storage, for example Tigris or AWS S3 | `cargo build --release -p web-server` |
| `fs` | A local directory | `cargo build --release -p web-server --no-default-features --features fs` |

The `web-server` files on the [releases page](https://github.com/TheBestTvarynka/Dataans/releases) and the `Dockerfile` in the repository use the default S3 storage.

## Step 3. Set the environment variables

The server has no config file for these settings. It reads environment variables.

| Variable | Required | Meaning |
| --- | --- | --- |
| `DATAANS_WEB_SERVER_DATABASE_URL` | Yes | PostgreSQL connection URL |
| `DATAANS_WEB_SERVER_GROUP_TOKEN_KEY` | Yes | The key that signs group access tokens. At least 32 bytes in hex, which is 64 characters |
| `DATAANS_WEB_SERVER_CF_TEAM_NAME` | Yes | Cloudflare team name |
| `DATAANS_WEB_CF_AUD` | Yes | Cloudflare Access AUD tag. The name has no `SERVER` part |
| `DATAANS_WEB_SERVER_S3_BUCKET` | For S3 | Bucket name |
| `AWS_ACCESS_KEY_ID` | For S3 | Access key id |
| `AWS_SECRET_ACCESS_KEY` | For S3 | Secret access key |
| `AWS_ENDPOINT_URL_S3` | For S3 | Endpoint URL of the storage |
| `AWS_REGION` | For S3 | Storage region |
| `DATAANS_WEB_SERVER_FILES_DIR` | No | Directory for files when the server is built with `fs`. The default is `dist` |
| `DATAANS_WEB_SERVER_LOG` | No | Log level. The default is `trace`. Logs go to the standard output. It works only in release builds |
| `ROCKET_ADDRESS` | No | Address to listen on. The default is `127.0.0.1`, or `0.0.0.0` when you start the server from `crates/web-server`. Use `0.0.0.0` in a container |
| `ROCKET_PORT` | No | Port to listen on. The default is `8000` |

Generate the group token key with this command:

```bash
openssl rand -hex 32
```

You do not need to create database tables. The server does it when it starts.

## Step 4. Deploy to fly.io

The repository root has a `Dockerfile` and a `fly.toml`. Run all commands from the repository root.

1. Create a PostgreSQL database and an S3 bucket.
2. [Install the `fly` command](https://fly.io/docs/flyctl/install/).
3. Open `fly.toml`. Change `app` to your own name and `primary_region` to a region near you.
4. Create the application:

   ```bash
   fly launch --no-deploy
   ```

5. Set the secrets:

   ```bash
   fly secrets set DATAANS_WEB_SERVER_DATABASE_URL=<postgres url>
   fly secrets set DATAANS_WEB_SERVER_GROUP_TOKEN_KEY=<hex key>
   fly secrets set DATAANS_WEB_SERVER_CF_TEAM_NAME=<team name>
   fly secrets set DATAANS_WEB_CF_AUD=<aud tag>
   fly secrets set DATAANS_WEB_SERVER_S3_BUCKET=<bucket name>
   fly secrets set AWS_ACCESS_KEY_ID=<key id>
   fly secrets set AWS_SECRET_ACCESS_KEY=<secret>
   fly secrets set AWS_ENDPOINT_URL_S3=<endpoint url>
   fly secrets set AWS_REGION=<region>
   ```

6. Deploy the server:

   ```bash
   fly deploy
   ```

7. Point your domain to the application and keep the Cloudflare proxy turned on.

To check the server, open `https://<your domain>/health` in a browser. After the Cloudflare sign-in, you should see `ok`.

You can use another provider. Build the server or the Docker image, set the same variables and open the port.

## Allow your domain in the app

1. [Get the source code](https://github.com/TheBestTvarynka/Dataans) of the version that your server uses.
2. Open `dataans/src-tauri/capabilities/cf-auth.json`.
3. Replace `https://backup.dataans.com` in `urls` with the address of your server.
4. Build the app. See [Install Dataans](./install.md).

Do this for every operating system that you use. After an app update, repeat these steps.

Then enter your server URL in the app and [sign in](./synchronization.md#sign-in).

## Run the server locally

A local server is useful for development and for tests. The `dev` feature turns the authentication off, so Cloudflare is not needed. It works only in debug builds.

1. Start PostgreSQL. For example, with Docker:

   ```bash
   docker run -d --name dataans-pg -e POSTGRES_PASSWORD=<password> -p 5432:5432 postgres
   ```

2. Set the variables:

   ```bash
   export DATAANS_WEB_SERVER_DATABASE_URL=postgres://postgres:<password>@localhost:5432/postgres
   export DATAANS_WEB_SERVER_GROUP_TOKEN_KEY=$(openssl rand -hex 32)
   export DATAANS_WEB_SERVER_FILES_DIR=/tmp/dataans-files
   ```

3. Start the server:

   ```bash
   cd crates/web-server
   cargo run --no-default-features --features fs,dev
   ```

The server listens on `http://localhost:8000`.

Use a test app with its own data directory. Then your real notes are safe:

```bash
cd dataans
DATAANS_APP_DATA_DIR=/tmp/dataans-test-1 cargo tauri dev
```

In the test app, enter `http://localhost:8000/` as the sync server URL and sign in.

> [!WARNING]
> Never put a server with the `dev` feature on the internet. It accepts requests from everyone.

## Back up the server

The server data is in two places: the PostgreSQL database and the file storage. Back up both. Everything inside is encrypted with the group keys, so a server backup is useless without the group password.
