---
title: Local-first approach
description: Why Dataans keeps the main copy of your data on your device, and what follows from it.
---

Dataans is a local-first app. The main copy of your notes is on your device. The sync server holds only a copy that helps your devices exchange changes.

## The problem

Many note apps keep the main copy on a server. The app on your computer is only a window to that server. This has clear disadvantages:

- Without the internet, the app works badly or does not work at all.
- Every action waits for the network.
- The server owner can read your notes.
- If the service closes, your notes can disappear with it.

## The decision

Dataans does the opposite:

- **All data is stored locally.** Spaces, notes, groups, and the history are in one SQLite database. Attached files are in a folder next to it.
- **Every action is local.** Creating, editing, searching, deleting, and purging work with the local database only.
- **The server is optional.** You do not need an account to use the app. If you never sign in, nothing is sent.

```mermaid
flowchart LR
  A[You edit a note] --> B[Local database]
  B --> C[Screen is updated]
  B -.->|later, on demand| D[Sync server]
  D -.-> E[Other device]
```

The solid part always works. The dotted part happens only when you ask for it.

## What works offline

| Action | Needs the server |
| --- | --- |
| Create, edit, delete, and purge notes and spaces | No |
| Attach and open files that are on the device | No |
| Search and note history | No |
| Create a group, change its color, leave it | No |
| Migrate the data of an old app version | No |
| Synchronize | Yes |
| Join an existing group | Yes |
| Delete a group on the server | Yes |

Joining needs the server because the group data must be downloaded from somewhere. The server also checks that the group name and password are correct.

Creating a group does not need the server. The device creates the group id and keys itself. The group is registered on the server later, during its first synchronization.

## How synchronization fits in

A device can be offline for a week and collect many changes. Another device can change the same notes in that week. If the app sent only the final state, it would be hard to tell what changed and when.

So Dataans records every change as an operation, with its time. Synchronization exchanges the missing operations. Every device then applies them to its own database.

This gives two useful results:

- The size of the exchange depends mostly on what changed, not on how many notes you have.
- The same history gives you the [note history](../manual/note-history.md) window for free.

Read more in [Operations history](./operations.md) and [Sync algorithm](./sync-algorithm.md).

## Synchronization is manual

The app synchronizes only when you press a sync button. The code has one sync mode, `Manual`. A background mode is only a comment in the [source code](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/common/src/profile.rs).

The manual mode is simple and predictable. You always know when the app uses the network. The price is that you must remember to press the button.

## The price of this approach

Local-first is not free. These are the trade-offs:

- **Conflicts are possible.** Two devices can change the same note while they are offline. Dataans keeps the later change. See [Conflicts](./conflicts.md).
- **You are responsible for the local copy.** If you have one device and do not synchronize, make backups. See [Data and backups](../manual/data-and-backups.md).
- **The local database is not encrypted.** Encryption protects the data on its way to the server and on the server. On your device, the notes and group keys are protected only by your operating system account. Use full disk encryption if you need more.
- **A forgotten group password cannot be restored.** The server cannot reset it, because it never knew it. Devices that are already in the group continue to work, because they store the group key.

## Where the data is

The app keeps its data in one folder:

```text
configs/              config.toml and the theme
db/dataans.sqlite     notes, spaces, groups, history
files/                attached files, images, avatars
profile/              sign-in data and the UI state
backups/              created by the legacy data migration
logs/                 logs of the app
```

`configs/` and `logs/` always stay in the app data folder. The other folders can be moved with the `base-path` option. See [Configuration](../manual/configuration.md).
