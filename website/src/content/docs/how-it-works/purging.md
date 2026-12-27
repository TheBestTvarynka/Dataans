---
title: Purging
description: How Dataans erases a file, a note, or a space from the history, from the server, and from other devices.
---

Deleting hides data. Purging erases it. This page explains why these are two different actions and how purging works.

## The problem

You pasted a password into a note by mistake. You delete the note. Is the password gone?

In an app with a history, it is not. The text is still in the `CreateNote` operation. The operation is also on the sync server and on your other devices.

The simple solution would be to remove these operations. But then the synchronization breaks. Devices compare their histories to find missing operations. If one device loses an operation, the other device sees the difference and sends the operation back. The erased password would return.

## The decision

Purging keeps the operation but removes its content. The id, time, and checksum stay. The payload is erased. Such an empty operation is called a stub.

```mermaid
flowchart LR
  subgraph before [Before]
    A[id<br/>time<br/>checksum<br/>content]
  end
  subgraph after [After]
    B[id<br/>time<br/>checksum]
  end
  before -->|purge| after
```

The synchronization compares only times, ids, and checksums. They did not change. So the histories are still equal, and nothing is sent back.

The checksum does not reveal the content. It is computed with a secret group key, so nobody without the key can guess the text from it.

## Delete and purge

| | Delete | Purge |
| --- | --- | --- |
| Visible in the app | No, except in the list of deleted notes | No |
| Row in the database | Stays, marked as deleted | Removed |
| Content in the history | Stays | Erased |
| Files on the disk | Stay. Only a file deleted from an unsaved note is removed | Removed |
| Files on the server | Stay | Removed at the next synchronization |
| Can it be undone | The data still exists, but the app has no restore button | No |

## What can be purged

Entities form a tree, so purging a parent erases its children too.

| You purge | What is erased |
| --- | --- |
| File | The file and its operations. A note with this file loses it. A space with this avatar gets the default one |
| Note | The note, all its files, and all their operations. Files that were removed from the note earlier are erased too |
| Space | The space, all its notes and files, and all their operations |

A purged file is not only taken off its note. The whole operation that attached it becomes a stub. This is possible because operations are small. The text of the note is in another operation, and it is not touched. See [Operations are atomic](./operations.md#operations-are-atomic).

## The algorithm

Here is what happens when you purge a note.

1. The app opens a transaction with a `PurgeNote` operation.
2. It finds all files that were ever attached to the note.
3. It removes the rows of the files and the note.
4. It adds the ids of the note and the files to the `purged` table.
5. It finds all operations linked to these ids. It erases their content and marks them as purged.
6. It adds the files to the `purged_files` table. This is a list of files that must be deleted from the server.
7. It records the `PurgeNote` operation and commits the transaction.
8. It removes the files from the disk.

Steps 1 to 7 are one transaction. A crash cannot leave a note that is only partly erased from the database.

The `PurgeNote` operation contains only the id of the note. It is never erased, because other devices need it.

## Purging on other devices

```mermaid
sequenceDiagram
  participant A as Device A
  participant S as Server
  participant B as Device B
  A->>A: purge a note
  A->>S: upload PurgeNote
  A->>S: report purged operations
  S->>S: erase their content
  A->>S: delete files
  B->>S: synchronize
  S-->>B: PurgeNote
  B->>B: erase the same data
```

**On the device that purged.** At the next synchronization, the device uploads the `PurgeNote` operation. After a successful upload, it reports the ids of the stubs, and the server erases their encrypted content. Then the device asks the server to delete the files. A file is removed from the `purged_files` table only after the server deleted it. If something fails, the device tries again next time.

The order is important. If the server erased the content first and the upload failed, other devices would find empty operations and would not know why.

**On other devices.** They download the `PurgeNote` operation and repeat the same algorithm. They also remove the files from their disks.

**A note that was never synchronized.** You can create a note and purge it before the first synchronization. The device then uploads the stubs and the `PurgeNote` operation. The server never receives the text.

## Late operations

Devices can be offline for a long time. So this can happen:

1. Device A purges a note.
2. Device B does not know it yet. It edits the same note.
3. Device A receives the `UpdateNote` operation from device B.

The new text must not bring the note back. This is why the app keeps the `purged` table.

Before a device applies an operation, it checks all ids in it. If one of them is in the `purged` table, the operation is not applied. The device saves it as a stub. At the next synchronization, the device reports it. Then the server erases the content too.

There is one more difficult case. Device A purged a **space**. Device B created a **new note** in this space before it learned about the purge. Device A has never seen this note, so its id is not in the `purged` table.

The `CreateNote` operation names both the note and its space. The device sees that the space is purged. So it adds the note to the `purged` table as well. Later operations of this note, and files attached to it, are erased in the same way.

A purge always wins. Its time does not matter. This is different from other [conflicts](./conflicts.md), where the later change wins.

## Purging a group

A group has two actions:

- **Leave** removes the group and all its data from this device only. The server and other devices keep everything. You can join the group again.
- **Delete** removes the group on the server first and then on this device. If the server does not answer, the local data is kept.

Deleting a group does not use operations. The server erases the group data and keeps an empty row with the group id. So another device cannot create the same group again from its own copy. Its synchronization fails, and the user decides what to do with the local copy. See [Sync device groups](./groups.md).

## Limits

Purging is honest work, but it cannot do everything:

- A device that never synchronizes again keeps its copy.
- Your own copies stay: system backups, saved files, text that you copied to another app.
- The database backup from the [legacy data migration](./migration.md) stays in `backups/`. Delete it yourself when you do not need it.
- The ids, times, and number of operations stay. Someone with access to the server can see that something was there, but not what it was.
- SQLite marks freed space in the file as free. The app does not ask SQLite to overwrite it. A special recovery tool might find old bytes on your disk until this space is used again.
