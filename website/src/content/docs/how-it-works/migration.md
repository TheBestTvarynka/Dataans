---
title: Legacy data migration
description: How Dataans moves the data of old versions into groups, and how it survives a crash in the middle.
---

Old versions of Dataans had no groups. All data belonged to one user and was encrypted with one key. The new version needs a group for every space. This page explains how the app converts the old data.

If you want to know what to click, read the [migration manual](../manual/migration.md).

## The problem

A normal database migration only changes tables. Here it is not enough:

- **The app cannot choose the group.** Only the user knows which spaces are for work and which are for home.
- **The old history has a different format.** One old operation could change several things. New operations are [small](./operations.md#operations-are-atomic).
- **An old file could be used in several places.** A new file has only one owner.
- **Files on the server are encrypted with the old key.**
- **The work can be interrupted.** There can be thousands of notes and large files.

## The decision

The migration has two parts. First, a SQL migration renames the old tables: `notes` becomes `legacy_notes` and so on. It also creates empty new tables. Nothing is converted yet, and nothing is lost.

Then the app opens the **Data migration** window. It opens at every start until the migration is finished. You can close it and work with new groups in the meantime.

## The algorithm

```mermaid
flowchart TB
  A[Choose what to do<br/>with every space] --> B[Back up the database]
  B --> C[Convert the history<br/>in memory]
  C --> D[Copy files]
  D --> E[Apply new operations]
  E --> F[Remove old files<br/>and tables]
  F --> G[Next sync<br/>cleans the server]
```

### 1. Choose the actions

For every old space, the user chooses one of two actions: move it to a group or delete it permanently. Deleted spaces are in the list too, because their data still exists. The choices are saved, so you can continue later. The migration starts only when every space has an action.

### 2. Check and back up

The app checks that the chosen spaces do not exist in the new tables. If a space is already there, another device has migrated it, and this device received it by synchronization. In this case, the migration does not start.

Then the app copies the database to `backups/dataans.before-groups.sqlite`. From this moment, the choices cannot be changed, because some spaces may be already moved.

### 3. Convert the history

The converter reads the old history from the oldest operation to the newest one. It writes a new history for each group.

| Old operation | New operations |
| --- | --- |
| Create or update a space | `CreateSpace` or `UpdateSpace`, and `SetSpaceAvatar` if the avatar changed |
| Set the list of note files | `AddNoteFile` for each new file, `RemoveNoteFile` for each missing file |
| Create a file | `CreateFile` in the space where the file is used. Unused files are skipped |
| Others | The same operation in the new format |

Several details need care:

- **Ids and times are kept.** So the note history still shows the real dates.
- **Times never repeat.** One old operation can become several new ones. They would have the same time and no clear order. The converter moves the next one by a microsecond.
- **Shared files are copied.** If a file was used in two notes, the first note keeps the file. The second note gets a copy with a new id.
- **Avatars are created after the space.** In the old version, the avatar file was created first. A new file needs an existing space.
- **Images inside of note texts stay in place.** The text contains the path of the image. If the file moved, the image would disappear. If an image needs a copy, the converter also changes the path in the text.

### 4. Copy the files

Files are copied to the new folders. The app first writes to a temporary file and then renames it. So a half-copied file never looks like a ready one. If a file is not on this device, the app remembers it and continues.

### 5. Apply the operations

New operations are applied with the same code that applies operations from the server. The current state is built from the history. There is no second code path that could produce a different result.

### 6. Clean up

The app removes old files that are not used any more. It never removes anything outside of its own folder. Then it drops the old tables. The backup stays.

## Surviving a crash

The app can be closed, or the disk can become full. The migration must continue from the same place.

The converter is a pure function. The same old data and the same choices always give the same new operations with the same ids. Where a new id is needed, it is not random. It is computed from the old id (UUID version 5).

So after a restart the app simply repeats the work:

1. It converts the old data again and gets the same list.
2. It skips files that are already copied.
3. It skips operations whose ids are already in the database.
4. It continues with the rest.

The app needs no separate record of the progress. The result itself shows what is done. A lock also prevents two migrations at the same time.

## The server part

The migration itself works offline. The work with the server happens during the next synchronizations:

1. Files that were missing on this device are downloaded from the server and decrypted with the **old** key.
2. The new history and files are uploaded, encrypted with the group key.
3. Old files are deleted from the server. A moved file is deleted only after its new copy is uploaded.

The old key was stored in the sign-in profile. New profiles do not have it. So the app saves the old key to the database at start, before a new sign-in replaces the profile. When no missing files are left, the key is erased.

If a file fails, the app writes an error to the log and tries again at the next synchronization. The error does not stop the synchronization.

## Only one device migrates

If you have several devices with the same old data, migrate only one of them. On the others, choose to delete the old spaces and join the groups.

Two devices would create two independent histories of the same notes, and the user could choose different groups on each device. One source is simple and safe.

## Source code

The code is in the [`migration`](https://github.com/TheBestTvarynka/Dataans/tree/main/dataans/src-tauri/src/dataans/migration) folder. [`convert.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/migration/convert.rs) contains the converter, and [`mod.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/migration/mod.rs) contains the steps.
