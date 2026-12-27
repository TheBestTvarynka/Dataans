---
title: Data model
description: The tables of the local SQLite database and the rules behind them.
---

All notes, spaces, groups, and the history are stored in one SQLite file, `db/dataans.sqlite`. This page explains its tables.

The schema is described by SQL files in the [`migrations`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans/src-tauri/migrations) folder. The app runs new migrations every time it starts.

## Main entities

```mermaid
erDiagram
  groups ||--o{ spaces : has
  spaces ||--o{ notes : has
  spaces ||--o{ files : has
  notes ||--o{ notes_files : has
  files ||--o| notes_files : "used in"
  groups {
    blob id
    text name
    blob master_key
    text color
  }
  spaces {
    blob id
    blob group_id
    text name
    blob avatar_id
  }
  notes {
    blob id
    blob space_id
    text text
  }
  files {
    blob id
    blob space_id
    text name
    text path
  }
  notes_files {
    blob file_id
    blob note_id
    bool is_removed
  }
```

Dates and flags are left out of the diagram. Spaces, notes, and files also have `created_at`, `updated_at`, and `is_deleted`.

The structure is a tree. A group has spaces. A space has notes and files. Every entity has exactly one parent. This rule makes two hard tasks simple:

- **Synchronization.** The parent chain always tells which group an entity belongs to. So the app always knows which keys to use.
- **Purging.** If a parent is erased, everything below it is erased too. See [Purging](./purging.md).

All ids are random UUIDs. A device can create an entity offline, and its id will not repeat an id from another device.

### Groups

A group is a set of devices that share the same spaces. See [Sync device groups](./groups.md).

- `name` is unique on the device. It never changes.
- `master_key` is the key derived from the group password. All other group keys are made from it. The password itself is never stored.
- `color` is the background color of the group name in the app.
- `updated_at` is the time of the last color change. Synchronization uses it to choose the newer color.

### Spaces

- `avatar_id` points to a file. An empty value means the default avatar. The default avatar is a part of the app, so it has no row in the `files` table.
- `avatar_updated_at` is the time of the last avatar change. It is separate from `updated_at`. So if one device renames the space and another changes the avatar, both changes are kept.

### Notes

The text is stored as Markdown, exactly as you typed it.

### Files

The table keeps information about a file. The content is a normal file on the disk.

- `path` is relative to the `files/` folder.
- `is_uploaded` tells whether the content is on the sync server.

A new file is saved as `files/<group name>/<space id>/<file id>_<file name>`. The space id is used instead of the space name, because a space can be renamed. The path is chosen once and never changes. It is synchronized as is, so all devices use the same path. Characters that are not allowed in Windows file names are replaced with `_` in the group name on every system.

### Note files

The `notes_files` table connects files to notes. Its primary key is `file_id`. So a file can be attached to only one note.

This limit exists because of purging. If two notes shared one file, erasing the first note would break the second one.

When a file is removed from a note, the row stays, and `is_removed` becomes true. The app remembers that the file was attached. A removed file is never attached again. This keeps all devices equal, even if their clocks are different.

## History tables

```mermaid
erDiagram
  groups ||--o{ operations : has
  operations ||--o{ entities : "is about"
  groups ||--o{ purged : has
  operations {
    blob id
    blob group_id
    text created_at
    text operation
    blob checksum
    bool is_purged
    bool purge_reported
  }
  entities {
    blob operation_id
    blob entity_id
  }
  purged {
    blob id
    blob group_id
    text purged_at
  }
```

| Table | What it stores |
| --- | --- |
| `operations` | Every change that was ever made. See [Operations history](./operations.md). |
| `entities` | Which spaces, notes, and files each operation is about. |
| `purged` | Ids of all erased entities. |
| `purged_files` | Erased files that must still be deleted from the sync server. |

The `operation` column holds the change as JSON. It is empty if the operation was purged.

The `entities` table is an index. Without it, the app would have to parse every JSON to find all operations of one note. Two features use it: the note history and purging.

## Temporary tables

Tables whose names start with `legacy_` are needed only to move the data of old app versions. The migration drops the tables with the old data when it finishes. A few small service tables stay. In a new installation, all these tables exist but hold no user data. See [Legacy data migration](./migration.md).

## Rules of the schema

### Deleted rows stay

Deleting a note only sets `is_deleted`. The row is still in the table. Another device may still send an operation about this note, and the app needs the row to compare times. The real erasing is a separate action. See [Purging](./purging.md).

### Foreign keys do the cleanup

| When this row is removed | This happens |
| --- | --- |
| Group | Its spaces, operations, and purge records are removed |
| Space | Its notes and files are removed |
| Note | Its rows in `notes_files` are removed |
| File | It is detached from its note. A space with this avatar gets the default avatar |
| Operation | Its rows in `entities` are removed |

The database does this itself. The code cannot forget a table.

### Dates are sorted in Rust

SQLite has no date type. Dates are saved as text, and the number of digits after the point can differ. Text with a different number of digits is not always sorted correctly. So the app reads the rows and sorts them in Rust.

The order of operations is very important for synchronization. Devices sort by time and then by id. The server sorts only by time. So the order can differ only if two operations have exactly the same time.

### Some values are computed

The list of spaces is sorted by the newest note. This date is not stored. The app computes it from the notes that are not deleted. A stored copy could become wrong after a purge or a synchronization.

## Data outside of the database

| Place | Content |
| --- | --- |
| `files/` | Attached files, pasted images, avatars |
| `profile/profile.json` | Sign-in token and sync options. It exists only while you are signed in |
| `profile/ui_state.json` | Panel sizes and states |
| `configs/` | Config and theme |

When the app purges data or leaves a group, it first commits the database change. Then it removes the files from the disk. If a file cannot be removed, the app writes an error to the log. An extra file on the disk is better than a record without a file.
