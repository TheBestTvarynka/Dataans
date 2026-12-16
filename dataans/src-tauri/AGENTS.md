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
* Every local database change goes through `OperationLogger::begin` and is recorded as an atomic operation.
  One transaction records exactly one operation: one `Db` method changes one thing (e.g., the note text, or one note file).
  Combine several changes in the service layer, never in the database layer.
  Every operation stores its group id, its checksum (HMAC with the group checksum key), and the entities it involves (`entities` table).
* Foreign keys cascade deletions (`ON DELETE CASCADE`): rely on them when removing groups or purging entities.
* Use typed ids (`GroupId`, `SpaceId`, `NoteId`, `FileId` from the `common` crate) in function signatures instead of plain `Uuid`s.
* Purging wipes out entity rows and bodies of all their operations, but keeps operation rows and checksums.
  `Purge*` operations are linked only to the purged entity, so they are never purged.
* The old (pre-groups) tables are kept with the `legacy_` prefix for the data migration.

## Sync

Read the [`sync_server.md`](../../doc/sync_server.md) document to get synchronization and encryption algorithms description.

The sync process is disabled in the `full_sync` command until it supports sync device groups.

## Testing

* Database-layer tests (`src/dataans/db/tests.rs`) use `#[sqlx::test]` with SQLite: every test gets a fresh database with all migrations applied.
* Tauri command tests (`src/dataans/tests.rs`) build a mock Tauri app with the `dataans` plugin and send commands as the frontend does.
* Tests create groups with random master keys: the master key derivation from the password is slow in debug builds.
* After changing `sqlx::query!` macros, regenerate the offline query data:
  ```bash
  DATABASE_URL=sqlite:///tmp/dataans.sqlite sqlx database create
  DATABASE_URL=sqlite:///tmp/dataans.sqlite sqlx migrate run
  DATABASE_URL=sqlite:///tmp/dataans.sqlite cargo sqlx prepare
  ```

[Tauri](https://v2.tauri.app/)
