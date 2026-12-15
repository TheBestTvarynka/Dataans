# Overview

The `web-client` crate implements the HTTP API client for the [`web-server`](../web-server/AGENTS.md).
The desktop application uses it for data synchronization.
The Sync Device Groups design is described in [`sync_groups.md`][1].

## Rules

* The client must cover every `web-server` endpoint.
  When an endpoint is added, changed, or removed, update the client and its tests in the same change.
* The crate version must be the same as the `web-server` version.
  The client sends its major and minor versions in the `dataans_version` header, and the server rejects other versions.
* The client must not depend on the environment (env vars, files, global state).
  All keys and tokens are passed in constructors.
* The client encrypts and decrypts operations and files using the [`dataans-crypto`](../dataans-crypto/AGENTS.md) crate.
  Do not implement cryptography in this crate.
  Callers pass and receive only unencrypted data; operation bodies are serialized by the desktop application.
* The application shares one `Client` and each `GroupKeys` through `Arc`.
* Keep all keys and tokens in `secrecy` types and mark HTTP headers that carry them as sensitive.
* Request and response bodies use types from the [`web-api-types`](../web-api-types/AGENTS.md) crate.

## Group tokens

`GroupClient` reissues the group token using the group name hash and authentication key when the token is missing, belongs to another group, expires within a day (the server issues 7-day tokens), or is rejected by the server with `401 Unauthorized`.
Pass a method only the keys it needs (principle of least privilege).
A rejected request is retried once, so request bodies must be cheap to clone.
The reissued token must belong to the same group id: a deleted group name may be reused by another group.

## Testing

Integration tests in `tests/api/` spawn a real `web-server` instance on a random local port for every test and run the client against it.
Every endpoint needs a happy-path and a bad-path test.
The server uses a fresh PostgreSQL database per test (created with `sqlx::test`) and a temporary directory as file storage:

```bash
DATABASE_URL=postgres://postgres:<password>@localhost:5432/postgres cargo test -p web-client
```

Tests derive group keys from random master keys: `MasterKey::derive` runs 1 200 000 PBKDF2 iterations and is slow in debug builds.
The tests enable the `web-server` `fs` and `dev` features, so Cloudflare Access authentication is disabled.

[1]: ../../doc/sync_groups.md
