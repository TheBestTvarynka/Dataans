---
title: Operations history
description: How Dataans records every change as an operation, and why operations are small and exact.
---

Dataans saves not only the current state of your notes. It also saves every change that led to this state. One saved change is called an **operation**.

## The problem

Imagine two devices with the same notes. Both were offline, and both made changes. Now they must become equal again.

If each device knows only its final state, it is hard to do it right. For example, a note exists on the first device and does not exist on the second one. Was it created on the first or deleted on the second? The state alone cannot answer.

## The decision

Every change is recorded as an operation with an id and a time. Devices exchange operations, not states. A device that receives a missing operation repeats it on its own database.

The same history is used three times:

- for [synchronization](./sync-algorithm.md);
- for the [note history](../manual/note-history.md) window;
- for [purging](./purging.md), because the app must know everything that was ever said about a note.

## Operation types

| Operation | What it does |
| --- | --- |
| `CreateSpace` | Creates a space with the default avatar |
| `UpdateSpace` | Changes the space name or its deletion status |
| `SetSpaceAvatar` | Sets a custom avatar or the default one |
| `DeleteSpace` | Marks the space, its notes, and its files as deleted |
| `CreateNote` | Creates a note without files |
| `UpdateNote` | Changes the note text |
| `DeleteNote` | Marks the note and its files as deleted |
| `CreateFile` | Registers a file in a space |
| `DeleteFile` | Marks the file as deleted |
| `AddNoteFile` | Attaches a file to a note |
| `RemoveNoteFile` | Removes a file from a note |
| `SetGroupColor` | Changes the group color |
| `PurgeFile` | Erases a file and its history |
| `PurgeNote` | Erases a note, its files, and their history |
| `PurgeSpace` | Erases a space, everything in it, and the history |

The types are in [`operation.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/db/model/operation.rs).

Creating or leaving a group is not an operation. A group is the root of everything, and operations live inside a group. An operation cannot describe the group that it belongs to.

## What an operation contains

| Field | Meaning |
| --- | --- |
| `id` | A random UUID |
| `group_id` | The group of the operation |
| `created_at` | The time of the change |
| `operation` | The change as JSON |
| `checksum` | A checksum of the JSON |
| entities | Ids of all spaces, notes, and files it is about |

The JSON looks like this:

```json
{
  "id": "0d8c5f0e-…",
  "created_at": "2026-12-20T10:15:30.123456Z",
  "operation": { "DeleteNote": "7b1e4c52-…" }
}
```

This text is called the payload. The app checksums, stores, and encrypts exactly this text. A device that receives it stores it without any change. If a device wrote the JSON again, a small difference in the format would break the checksum.

## Operations are atomic

Every operation changes as little as possible. Adding a note with two files makes three operations:

```mermaid
flowchart LR
  A[Add a note<br/>with two files] --> B[CreateNote]
  B --> C[AddNoteFile<br/>file 1]
  C --> D[AddNoteFile<br/>file 2]
```

One big operation "create a note with these files" looks simpler. But it causes two problems.

**Purging.** If you erase one file, its operations must be erased too. One big operation would mix the file with the note text. The app would have to erase the text or rewrite the operation. Small operations can be erased one by one.

**Conflicts.** Imagine that one device adds a file and another device removes a different file. With an operation "set the file list to…", the later list wins, and one change is lost. With `AddNoteFile` and `RemoveNoteFile`, both changes are kept. The space name and the avatar are separate operations for the same reason.

## Recording an operation

A forgotten operation is a dangerous bug. The device would have a change that no other device ever receives. So the code makes it hard to forget.

The [`OperationLogger`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/db/model/operation.rs) type hides the database. To change data, the code must call `begin` and pass the operation:

```mermaid
sequenceDiagram
  participant C as Db method
  participant L as OperationLogger
  participant D as SQLite
  C->>L: begin operation
  L->>D: open transaction
  L->>D: find group and entities
  L-->>C: guard with the time
  C->>D: change the tables
  C->>L: commit
  L->>D: insert operation
  L->>D: commit transaction
```

Step by step:

1. `begin` opens a transaction. It finds the group and all entities of the operation. This happens before the change, because a purged note cannot be found later.
2. The caller changes the tables inside of this transaction. It uses the time from the guard, so the row and the operation have the same time.
3. `commit` serializes the operation, computes the checksum, and inserts the operation with its entities.
4. The transaction is committed.

The change and its record are in the same transaction. Either both are saved, or neither. If the app crashes in the middle, the database has no half-finished change.

One transaction records exactly one operation. Some writes are not recorded, because other devices do not need them. Examples are creating or leaving a group and marking a file as uploaded.

> [!NOTE]
> If nothing changes, nothing is recorded. For example, saving a note with the same text does not create an operation.

## Time

Two rules keep the order of operations the same.

**The time is cut to microseconds.** The clock of the device can be more exact. But PostgreSQL on the server stores only microseconds. If the device kept more digits, the device and the server could sort two operations differently. Then their blocks of history would never match, and the synchronization would compare them again and again.

**Equal times are sorted by id.** Two devices can create operations in the same microsecond. The id gives them one fixed order on every device. The server sorts only by time, so it can return such operations in another order. This is very rare. The blocks can then differ, but the devices still compare ids.

## Checksum

The checksum is an HMAC-SHA256 of the payload. It is computed with a key that only the devices of the group have. It has two jobs:

- **It finds differences.** Devices and the server compare hashes of checksums to find missing operations. See [Sync algorithm](./sync-algorithm.md).
- **It protects the content.** After decryption, the device checks that the payload was not changed.

The payload includes the id and the time. So two devices that delete the same note create two different checksums.

A normal SHA-256 hash would not be safe here. The server sees the checksums. With a normal hash, it could guess a short text and check the guess. With HMAC, it needs the key. See [Encryption](./encryption.md).

## Links to entities

Each operation is linked to every entity in its body. It is also linked to the space where these entities live. So `DeleteNote` is linked to the note and to its space. When the space is purged, this operation is found and erased too.

`Purge*` operations are different. They are linked only to the purged entity. So they are never erased by a later purge, and they can tell every device what to erase.

`SetGroupColor` is linked to nothing, because a group cannot be purged this way.

## Applying a remote operation

The device does these steps for every downloaded operation. Steps 1 to 5 run in one transaction. `Purge*` operations skip steps 2 and 3.

1. **Skip a known operation.** If the id is already in the database, nothing happens.
2. **Check for purged entities.** If the operation is about an erased entity, it is not applied. The device saves it without the content. See [Purging](./purging.md).
3. **Check the group.** The entity must belong to the group from which the operation came.
4. **Apply the change.** For updates and deletions, the device compares times. If the local entity is newer or has the same time, the change is skipped. This rule is called "last write wins". See [Conflicts](./conflicts.md).
5. **Save the operation** with its original payload and checksum. It is saved even if the change was skipped in step 4. The history must be complete on every device.
6. **Send events** to the frontend, so that the screen is updated.

## Note history

The note history window needs no separate storage. The app does this:

1. Find all operations that are linked to the note.
2. Sort them by time.
3. Go from the oldest to the newest and remember which files are attached at each moment.
4. Show every step: the note was created, the text was changed, a file was added or removed, the note was deleted.

If one of the operations was erased by a purge, the window shows a step with the text **Erased by purging**. For example, this happens when you purge a file that was attached to the note.

`CreateNote` contains no files. So a note that was added with a file has two steps in its history.

## The price

The history only grows. An old text of a note stays there after an edit. For text notes this is small. If the old text must disappear, purge the note.
