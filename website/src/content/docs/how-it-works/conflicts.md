---
title: Conflict resolution
description: What happens when two devices change the same thing before they synchronize.
---

A conflict happens when two devices change the same thing before they synchronize. Dataans uses a simple rule: **the last write wins**. The newer change stays, and the older one is ignored.

## Why this rule

There are other ways to solve conflicts:

- **Ask the user.** It is annoying, and the user often does not remember which version is right.
- **Merge the texts automatically.** There are special algorithms for that, for example CRDT. They are good when many people type in the same document at the same time. But they are complex, and the app would have to store much more data.

Dataans is made for one person with several devices. Such a person rarely edits the same note on two devices at once. So we chose a simple rule that is easy to predict.

The older change is not lost. It is still in the list of operations, and you can find it in the [note history](../manual/note-history.md).

## How it works

Every operation has the time when it was made. Every note, space, and file has the time of its last change: `updated_at`.

When an operation comes from another device, the app compares these two times:

1. If the operation is **newer**, the app applies it and sets `updated_at` to the operation time.
2. If the operation is **older** or has the same time, the app does not change the note. It only saves the operation in the history.

All devices compare the same times, so they choose the same text. The order in which the operations arrive does not matter.

### Example

The note says `Buy milk`.

| Time | Laptop | Desktop |
|---|---|---|
| 10:00 | Changes to `Buy milk and bread` | |
| 10:05 | | Changes to `Buy oat milk` |
| 11:00 | Both devices synchronize | Both devices synchronize |

Both devices show `Buy oat milk`, because 10:05 is later than 10:00. The time of the synchronization is not important. Only the time of the change matters.

The text is replaced as a whole. The app does not combine the two versions, so `bread` is not in the new text. You can find it in the note history.

## Rules for every type of data

| What | Rule |
|---|---|
| Note text | The last write wins |
| Note deletion | The last write wins, together with the text |
| Space name | The last write wins |
| Space deletion | The last write wins, together with the name |
| Space avatar | The last write wins, separately from the name |
| Group color | The last write wins |
| File deletion | The last write wins |
| Files attached to a note | Removing always wins |
| New spaces, notes, and files | No conflicts |
| Purging | Purging always wins |

### New things never conflict

Every new space, note, or file gets a random ID. Two devices cannot create the same ID. So if you create a note on each device, you get two notes.

### Edit and delete

The deletion and the text use the same `updated_at`.

- You delete a note at 10:00 on one device and edit it at 10:05 on another. The edit is newer, so the note comes back with the new text. The device that deleted the note also deleted its files, and they stay deleted there. The other device ignores the older deletion, so it keeps the files.
- You edit a note at 10:00 and delete it at 10:05. The deletion is newer, so the note is deleted on both devices.

### Rename a space and change its avatar

You rename a space on the laptop. You change the avatar of the same space on the desktop. These are two different changes, and it would be sad to lose one of them.

So the avatar has its own time: `avatar_updated_at`. The name and the avatar do not compete. Both changes stay.

### Two deletions of one space

> [!WARNING]
> This case has a known problem. If two devices delete the same space, a device that already applied the older deletion cannot apply the newer one. The synchronization of this group then fails with an error every time.

### Files attached to a note

Files are separate from the text. The app does not send "the note has these three files". It sends one small operation for every change: `AddNoteFile` or `RemoveNoteFile`.

So if you add one file on the laptop and another file on the desktop, the note has both.

The order of these operations can be unusual. A device can receive `RemoveNoteFile` before `AddNoteFile`. To handle it, we have two rules:

1. A file belongs to at most one note.
2. A file that was removed from a note is never attached again.

When the app gets `RemoveNoteFile` for a file that is not attached yet, it saves a mark "removed". When `AddNoteFile` comes later, the app sees the mark and ignores the operation. The result does not depend on the order.

If you attach the same file from your disk again, the app creates a new file with a new ID. So this rule does not limit you.

### Group color

The color uses the same rule. When a device joins a group, it does not know the color yet. So it sets a very old time, the year 1970. Any color from the server is newer and replaces the default one.

### Purging

Purging has no time comparison. If something is purged, it never comes back, even if another device edited it later. The user wants this data to disappear, so an old device must not restore it. Read [Purging](./purging.md).

## Clocks

The rule depends on the clocks of your devices. The app uses the time of the device that made the change. It does not ask the server for the time.

- **Time zones are not a problem.** The app stores the time in UTC.
- **A small difference is not a problem** in most cases. It matters only if you edit the same note on two devices within this difference.
- **A wrong clock is a problem.** If the clock of one device is one day ahead, its changes win over the changes of other devices for a day.

> [!TIP]
> Turn on automatic time in the settings of your operating system.

The app stores the time with microseconds. The server database has the same precision, so no digits are lost.

## Source code

- [`operation.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/db/model/operation.rs): the `apply` function has all the rules from this page.
- [`sqlite.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/db/sqlite.rs): how the changes are saved.
