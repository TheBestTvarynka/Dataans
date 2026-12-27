---
title: Architecture
description: The parts of Dataans, what each part does, and how data moves between them.
---

This section explains how Dataans works inside. It is written for developers and for curious users.

Dataans is a desktop note-taking app. It is written in Rust from top to bottom: the user interface, the app backend, and the sync server. All parts live in [one repository](https://github.com/TheBestTvarynka/Dataans).

## The big picture

There are three running programs:

- **The frontend** draws the user interface. It runs inside a webview window.
- **The backend** owns the data. It reads and writes the local database and files, and it talks to the network.
- **The sync server** stores encrypted copies of the data and passes changes between your devices. It is optional.

```mermaid
flowchart TB
  subgraph device [Your device]
    UI[Frontend<br/>Leptos and WASM]
    BE[Backend<br/>Tauri and Rust]
    DB[(SQLite)]
    FS[Files folder]
    UI -->|commands| BE
    BE -->|events| UI
    BE --> DB
    BE --> FS
  end
  subgraph server [Sync server, optional]
    API[Rocket API]
    PG[(PostgreSQL)]
    S3[Object storage]
    API --> PG
    API --> S3
  end
  BE -->|encrypted data| API
```

The frontend never touches the database or the network. It asks the backend to do the work. This gives one place where data rules are checked.

The arrow between the backend and the server carries only encrypted content. The keys never leave the device. See [Encryption](./encryption.md) and [What the server knows](./server-knowledge.md).

## Crates

The code is split into seven Rust crates.

| Crate | What it does |
| --- | --- |
| [`dataans`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans) | The frontend. It is written with Leptos and compiled to WebAssembly. |
| [`dataans/src-tauri`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans/src-tauri) | The backend: windows, commands, the database, files, sync. |
| [`dataans/common`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans/common) | Types that the frontend and the backend share: notes, spaces, groups, events, config. |
| [`crates/web-client`](https://github.com/TheBestTvarynka/Dataans/tree/main/crates/web-client) | The HTTP client of the sync server. It encrypts data before sending and decrypts it after receiving. |
| [`crates/web-server`](https://github.com/TheBestTvarynka/Dataans/tree/main/crates/web-server) | The sync server. |
| [`crates/web-api-types`](https://github.com/TheBestTvarynka/Dataans/tree/main/crates/web-api-types) | Request and response types that the client and the server share. |
| [`crates/dataans-crypto`](https://github.com/TheBestTvarynka/Dataans/tree/main/crates/dataans-crypto) | All client cryptography: key derivation, encryption, checksums. |

An arrow in this diagram means "uses":

```mermaid
flowchart TB
  UI[dataans<br/>frontend] --> C[common]
  BE[src-tauri<br/>backend] --> C
  BE --> WC[web-client]
  BE --> CR[dataans-crypto]
  BE --> T
  WC --> CR
  WC --> T[web-api-types]
  C --> T
  WS[web-server] --> T
```

Three things are important here:

- **The server does not use `dataans-crypto`.** It cannot decrypt your notes, because it has neither the keys nor the code for it.
- **Shared types are compiled into both sides.** If a command or an API request changes, the compiler shows every place that must change too.
- **Cryptography lives in one crate.** Other client crates call it and do not combine cryptographic primitives themselves. One small crate is easier to review.

## What happens when you save a note

This example shows how the parts work together.

1. You press the button to add a note. The frontend calls the `create_note` command.
2. The backend service checks the data. For example, it checks the attached files.
3. The database layer opens a transaction and inserts the note.
4. The same transaction adds a `CreateNote` record to the [operations history](./operations.md).
5. The transaction is committed. The backend returns the new note, and the frontend shows it.

The server is not involved. Later, when you start a synchronization, the backend uploads the new operation. Other devices download this operation and repeat it on their own databases.

## Main ideas

Most of the design follows from a few decisions:

1. **The local copy is the main copy.** The app works without a server. See [Local-first approach](./local-first.md).
2. **The history is synchronized, not the state.** Every change is saved as a small operation. See [Operations history](./operations.md).
3. **The server is not trusted with content.** Data is encrypted on the device. See [Encryption](./encryption.md).
4. **Devices are joined into groups.** Each group has its own spaces, password, and keys. See [Sync device groups](./groups.md).
5. **Sensitive data can be really erased.** Purging removes the content from the history too. See [Purging](./purging.md).

## Where to go next

| Topic | Page |
| --- | --- |
| Why the app is built around local data | [Local-first approach](./local-first.md) |
| Why Rust, Tauri, Leptos and others | [Tech stack](./tech-stack.md) |
| Commands, windows, events, Markdown | [Desktop app](./desktop-app.md) |
| Tables of the local database | [Data model](./data-model.md) |
| How every change is recorded | [Operations history](./operations.md) |
| How data is erased | [Purging](./purging.md) |
| Keys and ciphers | [Encryption](./encryption.md) |
| Signing in to the server | [Authentication](./authentication.md) |
| How devices exchange changes | [Sync algorithm](./sync-algorithm.md) |
| What happens when two devices edit one note | [Conflicts](./conflicts.md) |
| How attached files are synchronized | [File sync](./file-sync.md) |
| The server side | [Sync server](./sync-server.md) |
| Moving data from old app versions | [Legacy data migration](./migration.md) |
