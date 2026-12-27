---
title: File sync
description: How attached files are uploaded, downloaded, and stored on the device and on the server.
---

Files synchronize separately from notes. The operations go first, and the files go after them.

The code is in [`sync/files.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/sync/files.rs).

## The problem

A note is small. A file can be large: a photo, a video, an archive. If files were inside the operations, one video would make the whole history heavy, and your notes would wait for it.

So a file has two parts:

| Part | Contains | Where it is |
|---|---|---|
| File record | ID, name, path, space | In the database and in the `CreateFile` operation |
| File content | The bytes | In the `files` folder and in the server storage |

The record synchronizes as a normal operation. The content synchronizes in a separate step. As a result, another device can know about a file before it has the content. The note is already there, and the file comes later.

## Which files to upload or download

For every file, the app knows two things:

- Does the content exist on this disk?
- Is the file marked as uploaded in the local database?

```mermaid
flowchart TD
    A["Is the file on this disk?"]
    A -- Yes --> B["Is it uploaded?"]
    A -- No --> C["Is it uploaded?"]
    B -- Yes --> N["Nothing to do"]
    B -- No --> U["Upload"]
    C -- Yes --> D["Download"]
    C -- No --> Q["Ask the server"]
    Q -- It has the file --> D
    Q -- No file --> W["Wait for the next sync"]
```

| On disk | Marked as uploaded | What the app does |
|---|---|---|
| Yes | Yes | Nothing |
| Yes | No | Uploads the file and marks it |
| No | Yes | Downloads the file |
| No | No | Asks the server. Downloads and marks the file if the server has it |

The last case is the most interesting one. The file was created on another device. That device sent the operation, but maybe it has not sent the content yet. For example, the connection was lost between these two steps. So we ask the server first. If the file is not there, it is not an error. The app checks again at the next synchronization.

The app processes up to 4 files of a group at the same time. If one file fails, the others continue. The app shows the first error at the end.

## Upload

1. Read the file from the disk.
2. Encrypt it with the [encryption key](./encryption.md) of the group. The result is 60 bytes longer.
3. Send it to the server.
4. Mark the file as uploaded in the local database.

If the app is closed between steps 3 and 4, it uploads the file again next time. The server replaces the old copy.

## Download

1. Get the encrypted file from the server.
2. Check the HMAC and decrypt the file in memory.
3. Create the folder if it does not exist.
4. Write the file to the disk.

If the file was changed on the server, the check in step 2 fails, and the app does not write anything.

## Where files are stored

### On the device

```text
files/{group name}/{space id}/{file id}_{file name}
```

For example: `files/Work/0c7e…/5b1a…_report.pdf`. Avatars and pasted images do not have an original name, so they are called `{file id}.png`.

The group name is in the path, so you can find the files of a group by hand. Some characters are not allowed in folder names, such as `:` or `?`. The app replaces them with `_`.

The path is chosen once, when the file is created. Then it synchronizes as a part of the record. So every device in the group uses the same path inside its own `files` folder. It always uses `/`, on Windows too.

Two files with the same name do not conflict because the file ID is a part of the name.

### On the server

The server uses the path `{group id}/{file id}`. It does not know the original name. The name is inside the encrypted operation.

The content goes to a folder on the server or to an S3-compatible storage. The server owner decides. Read [Sync server](./sync-server.md).

## Limits

- **File size.** The server saves at most 2 GB of one file. Do not attach larger files: the server cuts them, and other devices cannot open them. If your server is behind Cloudflare, Cloudflare has its own limit, and it is usually lower. [It depends on the plan](https://developers.cloudflare.com/workers/platform/limits/#request-limits): 100 MB for the Free plan.
- **Memory.** The app reads and encrypts the whole file in memory. A large file needs a lot of memory for a short time.
- **No parts.** A file is sent in one request. If the connection is lost, the upload starts from the beginning.
- **Files do not change.** Dataans does not watch the files on the disk. If you edit a file in the `files` folder, other devices do not get the new version. Attach the changed file as a new one.

## Deleted and purged files

A **deleted** file does not synchronize anymore. If it was uploaded before, its content stays on the server.

A **purged** file is removed from this disk immediately. During the next synchronization, the app also deletes it from the server. If the server does not have this file, it is not an error. Other devices remove their copies when they get the purge operation. Read [Purging](./purging.md).
