# Overview

The `dataans` crate is a core of the application.
It implements [Tauri] backend and contains all application logic.

## Tauri commands

Desktop application frontend and backend communicate using Tauri commands.

* [Calling the Frontend from Rust](https://v2.tauri.app/develop/calling-frontend/).
* [Calling Rust from the Frontend](https://v2.tauri.app/develop/calling-rust/).

There two types of Tauri commands:

* Dataans application core behavior commands must be defined inside the `dataans` Tauri plugin.
  This plugin is located in `src/dataans`.
  It contains commands for notes, spaces, synchronization, and more.
* All other commands must be located outside the `dataans` Tauri plugin.
  For example, window management, code block formatting, config file reading, etc.

Do not forget to edit the project [capabilities](./capabilities/) after adding or removing Tauri commands.

## Sync Device Groups

Read the [`sync_groups.md`](../../doc/sync_groups.md) design document before changing groups, operations, or purging.

* Every space belongs to a group. Every file belongs to a space.
* The group is the root entity: its creation and removal are not operations.
  The group password is never stored; the group master key is stored instead.
  All group keys are loaded into the in-memory `Keyring` on start.
* The group color is the only group property that changes: the group is created with the default color, and the `SetGroupColor` operation changes it later (last write wins by the group `updated_at`).
  The operation involves no entities (the group is not purgeable).
* Every local database change goes through `OperationLogger::begin` and is recorded as an atomic operation.
  One transaction records exactly one operation: one `Db` method changes one thing (e.g., the note text, or one note file).
  Combine several changes in the service layer, never in the database layer.
  Every operation stores its group id, its checksum (HMAC with the group checksum key), and the entities it involves (`entities` table).
* Foreign keys cascade deletions (`ON DELETE CASCADE`): rely on them when removing groups or purging entities.
* Use typed ids (`GroupId`, `SpaceId`, `NoteId`, `FileId` from the `common` crate) in function signatures instead of plain `Uuid`s.
* Purging wipes out entity rows and bodies of all their operations, but keeps operation rows and checksums.
  `Purge*` operations are linked only to the purged entity, so they are never purged.
* The old (pre-groups) tables are kept with the `legacy_` prefix until the user migrates them (`src/dataans/migration`).
  The conversion must stay deterministic (same input, same operation ids), because an interrupted migration is resumed by skipping already applied operations.
  The legacy data model lives only in the migration module: do not adapt the current model to it.
* Leaving a group removes the group and all its data (including files) locally; the sync server keeps the group data.
  Deleting a group purges it on the sync server first (other devices can not synchronize it anymore), then leaves it.
* New files are written to `{FILES_DIR}/{group name}/{space id}/` (the space id, not the space name, because the space can be renamed). The path (relative to `FILES_DIR`, `/`-separated) is assigned once on file creation and synchronized as is, so files are never moved: older files stay where they were written (directly in `FILES_DIR` or in `{group name}/{space name}/`).

## Sync

Read the [`sync_server.md`](../../doc/sync_server.md) document to get synchronization and encryption algorithms description.
The sync algorithm with sync device groups is described in the [`sync_groups.md`](../../doc/sync_groups.md#updated-sync-algorithm) document and in the `sync` module docs.

* The app talks to the sync server only through the [`web-client`](../../crates/web-client/AGENTS.md) crate.
* Every group is synchronized independently: failing to synchronize one group does not affect other groups.
* The operation payload is the serialized `OperationRecord` (id, creation time, and operation).
  The checksum is computed over the payload, and the payload is stored and uploaded as is, so the device and the sync server always have the same checksums.
* Operation creation times are truncated to microseconds (the sync server precision), so the device and the sync server sort operations in the same order.
* Purged operations are reported to the sync server only after the successful upload, and only those purged before the sync started.

## Testing

* Database-layer tests (`src/dataans/db/tests.rs`) use `#[sqlx::test]` with SQLite: every test gets a fresh database with all migrations applied.
* Tauri command tests (`src/dataans/tests.rs`) build a mock Tauri app with the `dataans` plugin and send commands as the frontend does.
* Synchronization tests (`src/dataans/tests/sync.rs`) spawn a real `web-server` with a fresh PostgreSQL database and several mock apps (devices).
  Every sync scenario must end with all devices and the sync server having the same operations history and data.
  The `DATABASE_URL` env var must point to a PostgreSQL server:
  ```bash
  DATABASE_URL=postgres://postgres:<password>@localhost:5432/postgres SQLX_OFFLINE=true cargo test -p dataans
  ```
* Legacy data migration tests (`src/dataans/tests/migration.rs`) fill `legacy_*` tables and migrate them.
* Tests create groups with random master keys: the master key derivation from the password is slow in debug builds.
* After changing `sqlx::query!` macros, regenerate the offline query data:
  ```bash
  DATABASE_URL=sqlite:///tmp/dataans.sqlite sqlx database create
  DATABASE_URL=sqlite:///tmp/dataans.sqlite sqlx migrate run
  DATABASE_URL=sqlite:///tmp/dataans.sqlite cargo sqlx prepare
  ```

[Tauri](https://v2.tauri.app/)
