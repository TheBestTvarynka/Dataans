---
title: Desktop app
description: "How the desktop app is built: commands, layers, windows, events, and Markdown rendering."
---

The desktop app has two halves. The frontend draws the interface. The backend does everything else. They run in different places and exchange messages.

## Two halves

| | Frontend | Backend |
| --- | --- | --- |
| Folder | `dataans/` | `dataans/src-tauri/` |
| Language | Rust, compiled to WebAssembly | Rust, native code |
| Runs in | A webview window | A normal process |
| Can access | Only the commands that are allowed for its window | Database, files, network, system |

This split comes from Tauri. It is also useful for the design: the frontend holds no rules about data. It shows data and sends user actions.

## Commands

The frontend calls the backend through Tauri commands. A command is a Rust function that can be called by name from the webview.

```mermaid
sequenceDiagram
  participant F as Frontend
  participant C as Command
  participant S as Service
  participant D as Database
  F->>C: create_note
  C->>S: check and create
  S->>D: one transaction
  D-->>S: done
  S-->>C: note
  C-->>F: note or error
```

Most commands are grouped in one Tauri plugin named `dataans`. The frontend calls them as `plugin:dataans|create_note`. The plugin covers groups, spaces, notes, files, sign-in, synchronization, migration, and the UI state. The full list is in [`dataans/mod.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/mod.rs).

A few commands are outside of the plugin, because they do not work with user data. They read the config and the theme, open windows, and highlight code.

Arguments and results are converted to JSON-like values on the way. Both sides use the same types from the `common` crate, so they cannot disagree about the format. Errors have a shared type too, `CommandError`. The frontend shows them as toast messages.

## Backend layers

The backend code has three layers. Each layer calls only the next one.

```mermaid
flowchart TB
  A[command<br/>thin entry points] --> B[service<br/>rules and files]
  B --> C[db<br/>SQL and history]
  C --> D[(SQLite)]
  B --> E[Files folder]
  B --> F[web-client]
```

**`command`** contains the functions that the frontend calls. They are thin. Most of them have one line that calls a service.

**`service`** contains the rules. For example, `NoteService` checks that every attached file exists and can be attached before it creates the note. `FileService` copies a picked file into the app folder and then registers it. Services know nothing about SQL.

**`db`** contains SQL queries. The services see it as the `Db` trait. One method of this trait makes one change and records one [operation](./operations.md). If a user action needs several changes, the service calls several methods.

There is also the **keyring**. It holds the keys of all groups in memory. The app fills it at start from the stored group master keys. The database layer uses it for checksums, and the sync uses it for encryption. See [Encryption](./encryption.md).

## Startup

When the app starts, [`main.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/main.rs) and the plugin do these steps:

1. Find the app data folder. The `DATAANS_APP_DATA_DIR` variable can replace the default one.
2. Create the default config and theme if they are missing.
3. Open the database and run new schema migrations.
4. Load the group keys into the keyring.
5. Start logging to the console and to `logs/`.
6. Create the tray icon and register the global shortcut.
7. Open the migration window if data of an old app version is found.

If another program already uses the global shortcut, the app writes an error to the log and continues.

## Windows

| Window | Purpose |
| --- | --- |
| `main` | Spaces, notes, and the space stats panel |
| `App-Info` | Groups, synchronization, and settings |
| `Note-History-<id>` | The history of one note. Each note has its own window |
| `Migration` | [Legacy data migration](./migration.md) |
| `CF-Auth` | The sign-in page of the sync server |

All windows except `CF-Auth` load the same frontend. The page address decides what is shown: `/`, `/app-info`, `/note-history/<id>`, or `/migration`.

Dataans is made to be always at hand. So closing a window only hides it, and the app stays in the tray. The global shortcut shows and hides the main window. The app stops only when you choose **Quit** in the tray menu. Note history windows are the exception: they are really closed, because there can be many of them.

### Permissions

Every window has its own list of allowed plugin commands. The few commands outside of the plugin are open to all windows with the app's own pages. The lists are in the [`capabilities`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans/src-tauri/capabilities) folder.

The most important case is `CF-Auth`. This window shows a page from the internet. It is allowed to call only one Dataans command, `sign_in`. So even a broken sign-in page cannot read your notes.

## Events

Commands go from the frontend to the backend. Sometimes the backend has news that nobody asked for. For example, synchronization downloads a new note. Then the backend sends an event.

There are two event channels:

- **`user-context`** says that the user signed in, signed out, or changed the sync options.
- **`data-event`** says that the data changed: a group was updated, a space was added, updated, or deleted, a note was added, updated, or deleted, a file was added, or a file status changed.

The backend sends data events when it synchronizes or imports data. The frontend listens to them and updates the screen. You see new notes without a restart. The types are in [`event.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/common/src/event.rs).

## Frontend state

The frontend keeps the loaded data in signals. A signal is a value that remembers who reads it. When the value changes, Leptos updates only the places that read it.

The main signal is `GlobalState`. It holds the list of spaces, the selected space, its notes, the search mode, and the panel state. Only the notes of the selected space are loaded.

Spaces are sorted by their newest note. The list must stay sorted after every change. So the code changes spaces only through the methods of `GlobalState`, and these methods sort the list again.

### Remembered UI state

The app remembers whether the spaces bar and the space stats panel are open, and how wide they are. This is saved in `profile/ui_state.json`.

It is a separate file for a reason. The profile file exists only while you are signed in. The UI state must work without an account too. If the file is missing or broken, the app uses default values.

## Markdown rendering

Notes are stored as plain Markdown text. The frontend turns the text into page elements in two steps:

1. The `markdown` crate parses the text into a tree: paragraphs, lists, links, code blocks, and so on.
2. The [`render_md_node`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src/notes/md_node/mod.rs) function walks over the tree. It creates a Leptos view for every node.

```mermaid
flowchart LR
  A[Note text] --> B[Parser]
  B --> C[Tree]
  C --> D[Page elements]
  C -->|code block| E[Backend<br/>syntect]
  E --> D
```

Many apps convert Markdown to an HTML string and insert it into the page. Dataans creates elements one by one instead. This has two benefits:

- **Safety.** Raw HTML in a note is never executed. The app shows a message that the node is not supported.
- **Behavior.** Every element can have its own actions. A click on inline code copies it. A click on an image opens the file.

### Images

A webview cannot open any file on the disk. Tauri gives a special `asset` address for local files. The app builds this address from the image path.

Markdown has no syntax for the image size. Dataans reads it from the alternative text: `![=200x300](image.png)` or `![=20%](image.png)`. See [Markdown](../manual/markdown.md).

### Code blocks

Code is highlighted in the backend. The frontend sends the language and the code to the `parse_code` command. The backend uses the `syntect` library with the **Solarized (dark)** theme and returns ready HTML. If the language is unknown, the code is shown as plain text.

Highlighting needs a large set of language definitions. In the backend this set stays out of the WebAssembly file.

## Themes

A theme is a TOML file with named colors. The frontend turns every color into a CSS variable and sets the variables on the main element of the page. All styles use only these variables. So a new theme needs no code. See [Themes](../manual/themes.md).

## Search

The search runs in the backend. It checks whether the note text contains the query, letter by letter. The case matters. There is no search index: checking all notes one by one is simple and needs no extra data on the disk.
