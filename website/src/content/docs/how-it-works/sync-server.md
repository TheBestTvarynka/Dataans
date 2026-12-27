---
title: Sync server
description: Inside the sync server, its API, its database, and its file storage.
---

The sync server stores encrypted operations and files. It is a small web server written in Rust with [Rocket](https://rocket.rs/) and PostgreSQL. The code is in the [`web-server`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/web-server/README.md) crate.

This page is about how the server works inside. If you want to run it, read [the setup guide](../manual/sync-server.md).

## The main idea

The server is simple on purpose. It does not know what a note is. It cannot read the data, so it cannot merge changes, search, or check anything inside. It does only four things:

1. Checks who sends the request.
2. Stores operations and returns them sorted by time.
3. Computes block checksums.
4. Stores and returns files.

All the smart work is done on the device. So a mistake on the server cannot break your notes in a clever way, and a stolen server does not reveal them.

## Structure

```mermaid
flowchart TD
    A["App"] --> C["Cloudflare Access"]
    C --> R["Routes"]
    R --> S["Services"]
    S --> D["Database layer"]
    S --> F["File storage"]
    D --> P[("PostgreSQL")]
    F --> X["Folder or S3"]
```

| Layer | Folder | What it does |
|---|---|---|
| Routes | `src/routes` | HTTP endpoints and request checks |
| Services | `src/services` | Logic: groups, tokens, operations, files |
| Database | `src/db` | SQL queries |

Request checks are Rocket *request guards*. A guard is a function argument. If a route has the `GroupContext` argument, the route does not run without a valid group token. It is hard to forget a check, because the route needs the group ID from it.

## API

All endpoints except `/health/` need a Cloudflare token. All `/group`, `/data`, and `/file` endpoints also check the app version. Read [Authentication](./authentication.md).

### Health and sign-in

| Endpoint | Purpose |
|---|---|
| `GET /health/` | Returns `ok`. It needs no token |
| `GET /health/auth` | Checks the Cloudflare token |
| `GET /health/authorize.html` | The page for the sign-in window |

### Groups

| Endpoint | Group token | Purpose |
|---|---|---|
| `POST /group/` | No | Register a group |
| `POST /group/auth` | No | Get a group token |
| `DELETE /group/` | Yes | Delete the group and all its data |

### Operations

| Endpoint | Group token | Purpose |
|---|---|---|
| `GET /data/block` | Yes | Block checksums. `items_per_block` sets the block size |
| `GET /data/operation` | Yes | Operations. `operations_to_skip` skips the first ones |
| `POST /data/operation` | Yes | Upload operations |
| `POST /data/operation/purge` | Yes | Erase the data of operations |

### Files

| Endpoint | Group token | Purpose |
|---|---|---|
| `POST /group/file/{id}` | Yes | Upload a file |
| `GET /group/file/{id}` | Yes | Download a file |
| `GET /group/file/{id}/exists` | Yes | Check that the file exists |
| `DELETE /group/file/{id}` | Yes | Delete a file |

There are also `GET /file/{id}` and `DELETE /file/{id}`. They work with files from the time before groups. The app needs them only for the [migration](./migration.md).

### Error codes

| Code | Meaning |
|---|---|
| `400` | The request is wrong, or the app version is different |
| `401` | The Cloudflare token, the group token, or the group credentials are wrong |
| `404` | There is no such file |
| `409` | The group name or ID is already taken |
| `410` | The group was deleted |

## Database

There are only two tables.

```mermaid
erDiagram
    groups ||--o{ operation : has
    groups {
        uuid id PK
        bytea name_hash
        bytea key_hash
        boolean is_deleted
    }
    operation {
        uuid id PK
        uuid group_id FK
        timestamptz created_at
        bytea data
        bytea checksum
    }
```

**`groups`**

- `name_hash` is the SHA-256 hash of the group name. It is unique.
- `key_hash` is the Argon2 hash of the authentication key.
- `is_deleted` marks a deleted group. The database checks that a deleted group has no hashes, and that a normal group has both.

**`operation`**

- `data` is the encrypted operation. It is empty (`null`) when the operation is purged.
- `checksum` is computed by the device. The server cannot check it, because it does not have the key.
- `created_at` is the time from the device, not the time of the upload.

There is an index on `(group_id, created_at)`, because the server always reads operations of one group sorted by time.

There is no table for files. The server knows about a file only from the storage. There is no table for users, because Cloudflare Access does this work. There is no table for devices either.

## How it handles operations

**Upload.** One request is one transaction. The server saves all operations or none.

- The operation is new: save it.
- The operation exists with the same checksum: do nothing. The device probably repeats the request.
- The operation exists with another checksum, or it belongs to another group: reject the whole request.

**Purge.** The server sets `data` to `null`. It keeps the ID, the time, and the checksum. So the block checksums do not change, and other devices do not see a false difference. If one of the operations does not exist in this group, the server rejects the whole request.

**Upload and deletion at the same time.** Imagine that one device deletes the group while another one uploads. The upload locks the group row for sharing, so many uploads can run together. The deletion needs the row only for itself. So it waits for the uploads to finish, and new uploads get `410 Gone`.

**Blocks.** The server reads the checksums of the group sorted by time, splits them, and hashes every part. It computes them on every request and does not store them. Read [Sync algorithm](./sync-algorithm.md).

## File storage

The file storage is chosen when the server is built. Every file has the path `{group id}/{file id}`.

| Cargo feature | Where files are | Settings |
|---|---|---|
| `tigris` (default) | Any S3-compatible storage | `DATAANS_WEB_SERVER_S3_BUCKET` and the standard AWS variables |
| `fs` | A folder on the server | `DATAANS_WEB_SERVER_FILES_DIR`, `dist` by default |

The first feature has the name of [Tigris](https://www.tigrisdata.com/), the storage we use with [fly.io](https://fly.io/). But it uses the normal S3 API.

The `fs` storage is good for a home server. The S3 storage is good for the cloud, where the disk of the server can disappear.

There is also the `dev` feature. It turns off the Cloudflare check for local development. It is not possible to build a release version with it.

## Settings

| Variable | Purpose |
|---|---|
| `DATAANS_WEB_SERVER_DATABASE_URL` | PostgreSQL address |
| `DATAANS_WEB_SERVER_GROUP_TOKEN_KEY` | Key for signing group tokens: hex, at least 32 bytes |
| `DATAANS_WEB_SERVER_CF_TEAM_NAME` | Your Cloudflare team name |
| `DATAANS_WEB_CF_AUD` | The audience of your Cloudflare application |
| `DATAANS_WEB_SERVER_LOG` | Log level |

The server updates the database schema by itself when it starts.

If you change the group token key, all group tokens stop working. Nothing breaks: the app gets a new token by itself.

## Cost

The server does very little work, so a small machine is usually enough. With the S3 storage, the server reads every uploaded file into memory, so large files need more memory. The server does not keep any state between requests, so you can restart it at any time.
