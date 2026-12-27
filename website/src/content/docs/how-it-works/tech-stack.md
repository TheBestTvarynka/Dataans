---
title: Tech stack
description: The technologies used in Dataans and the reasons they were chosen.
---

This page lists the main technologies of the project and explains the choices.

## Requirements

The project started with these requirements:

- It is a desktop app.
- It runs at least on Windows and Linux.
- It is written in Rust.
- It is easy to build, package, and distribute.
- It is fast and secure.

One more rule follows from the third point: no JavaScript or TypeScript for the app logic. The author wanted one language with a strong type system and memory safety in every part.

## Overview

| Part | Technology | Role |
| --- | --- | --- |
| Desktop shell | [Tauri 2](https://tauri.app/) | Windows, tray, shortcuts, packaging |
| Frontend | [Leptos](https://leptos.dev/) | User interface in Rust, compiled to WebAssembly |
| Local storage | [SQLite](https://www.sqlite.org/) with [sqlx](https://docs.rs/sqlx/) | Notes, spaces, history |
| Markdown | [markdown](https://docs.rs/markdown/) | Parses note texts |
| Code highlighting | [syntect](https://docs.rs/syntect/) | Colors code blocks |
| HTTP client | [reqwest](https://docs.rs/reqwest/) with rustls | Talks to the sync server |
| Cryptography | [RustCrypto](https://github.com/RustCrypto) crates | AES-GCM, HMAC, PBKDF2, HKDF |
| Server framework | [Rocket](https://rocket.rs/) | HTTP API |
| Server storage | [PostgreSQL](https://www.postgresql.org/) | Encrypted operations and groups |
| Server file storage | [Tigris](https://www.tigrisdata.com/) | Encrypted files |
| Server sign-in | [Cloudflare Access](https://www.cloudflare.com/zero-trust/products/access/) | Checks who the user is |
| Logs | [tracing](https://docs.rs/tracing/) | Logs in every part |

## Why Tauri

There are several ways to write a desktop app. These were considered:

| Option | Why not |
| --- | --- |
| Qt with C++ | It means writing C++. |
| Qt bindings for Rust | They are usually limited. For advanced features you have to return to the original Qt. Qt is also complex and takes much time. |
| Electron | It is heavy, because it ships a browser and Node.js. It also means JavaScript or TypeScript. |

Tauri also draws the interface with web technologies. But it differs from Electron in two ways:

- It uses the webview that is already in the operating system. So the app is smaller.
- Its native part is written in Rust. So the backend has full access to the system without Node.js.

Tauri also gives a security model. Every window gets a list of commands that it can call. Dataans uses it to limit each window. See [Desktop app](./desktop-app.md#permissions).

There is still a cost: a webview uses more memory than a fully native interface. For this project, easy development is worth it.

## Why Leptos

Only Rust frontend frameworks were considered. When the project started, the Tauri project generator had templates for three of them: Yew, Leptos, and Sycamore.

Leptos was chosen for these reasons:

- **Fine-grained reactivity.** When a value changes, Leptos updates only the DOM nodes that use it. It does not compare two copies of the page, so there is no virtual DOM work.
- **Safe Rust and good speed.**
- **It was pleasant to use.** The other two are good frameworks too.

A Rust frontend has one more practical benefit. The `common` crate is compiled into both the frontend and the backend. A note has the same type on both sides.

## Why SQLite

SQLite is a database in one file. It needs no separate program, so the user installs nothing. Three of its features are important for Dataans:

- **Transactions.** A change and its history record are saved together or not at all. See [Operations history](./operations.md).
- **Foreign keys with cascades.** When a space is purged, its notes and files are removed by the database itself.
- **One file.** A backup is a simple copy of the file and the `files/` folder.

The `sqlx` library runs SQL queries directly. There is no ORM. It also runs the schema migrations when the app starts.

## Why this server stack

The server is small. It checks who the user is, and it stores encrypted data.

**Rocket and PostgreSQL** are common, well-tested tools. The API and the database need nothing special.

**Tigris** is an object storage with an S3-compatible API. Files can be large, so they are not stored in the database. The server can also be built with the `fs` feature. Then it stores files in a local folder.

**Cloudflare Access** does the sign-in. The idea is short: the best way to implement authentication is not to implement it. The server stores no user passwords and sends no emails. It only checks a signed token. See [Authentication](./authentication.md).

**fly.io** is the place where the author runs the server. You can run your own. See [Sync server](../manual/sync-server.md).

## Why our own sync protocol

Dataans does not use an existing sync product. The server must not see the content, so it cannot merge notes. Devices do the merge themselves. For this, an append-only list of encrypted operations is enough. The protocol is described in [Sync algorithm](./sync-algorithm.md).

## Sources

The original notes about these decisions are in [`doc/tech_stack.md`](https://github.com/TheBestTvarynka/Dataans/blob/main/doc/tech_stack.md). The exact versions are in the `Cargo.toml` files.
