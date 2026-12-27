---
title: Sync algorithm
description: How a device and the server find the difference and exchange only the missing operations.
---

Synchronization makes the history of [operations](./operations.md) the same on the device and on the server. If two devices have the same operations, they show the same notes.

The code is in [`sync/mod.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/sync/mod.rs).

## The problem

The device has thousands of operations. The server has thousands of operations too. Usually, almost all of them are the same. We need to find the few that are different.

- We could send everything every time. It is simple, but slow, and it gets slower every day.
- We could remember the time of the last synchronization and send only newer operations. But a device can be offline for a week. Then its operations are older than the last synchronization of the other devices, and they would be missed.

So we compare the histories themselves. To do it cheaply, we compare **blocks** and not single operations.

## Blocks

Both sides sort operations by creation time. If two times are equal, the device also sorts by ID. Then both sides split the list into blocks of 16 operations. The last block can be shorter.

Every operation has a [checksum](./encryption.md). The block checksum is the hash of all operation checksums in the block:

```text
block checksum = SHA-256(checksum 1 | checksum 2 | ... | checksum 16)
```

If two block checksums are equal, the blocks contain the same operations. One comparison replaces 16.

The device looks for the first block that is different. All blocks before it are equal, so the device skips them. It downloads only the operations after them.

**Why 16?** With small blocks, there are many checksums to send. With big blocks, one new operation makes the device download a big block again. New operations usually appear at the end, so only the last block is different.

The server can use any block size. The device sends the size in the request.

## The whole process

```mermaid
sequenceDiagram
    participant D as Device
    participant S as Server
    D->>S: Authenticate the group
    S->>D: Group token
    D->>S: Get block checksums
    S->>D: Checksums
    D->>D: Find first different block
    D->>S: Get operations after it
    S->>D: Encrypted operations
    D->>D: Decrypt, find difference
    D->>D: Save purged operations
    par Upload
        D->>S: Missing operations
    and Apply
        D->>D: Save new operations
    end
    D->>S: Report purges
    D->>S: Upload and download files
```

### 1. Authenticate

The device authenticates in the group. If the server does not know the group, the device registers it. Read [Authentication](./authentication.md).

### 2. Read local data

The device reads all operations of the group and sorts them by creation time. It also remembers which purges it has not reported yet. This list is made **before** the synchronization. If the device purges more operations during step 6, it reports them next time.

### 3. Compare blocks

The device asks for the block checksums and compares them one by one from the start. It stops at the first difference.

If all blocks are equal, there is nothing to exchange. The device goes to step 7.

### 4. Find the difference

The device downloads all operations after the equal blocks and decrypts them. Then it compares the IDs:

| Operation is on | What to do |
|---|---|
| The device only | Upload it |
| The server only | Apply it |
| Both | Nothing |
| The server as purged, and not purged on the device | Save it as purged |

Before the device accepts an operation, it checks that:

- the HMAC of the encrypted data is correct;
- the checksum of the decrypted data is correct;
- the ID inside the encrypted data is the same as the ID outside.

One bad operation stops the synchronization of this group. The device does not skip it silently.

### 5. Save purged operations

A purged operation has no data, only an ID, a time, and a checksum. The device saves this small record. It needs the record because the blocks must have the same operations on both sides.

### 6. Apply and upload

These two steps run at the same time.

**Apply.** The device applies operations from the oldest to the newest. There is one exception: `PurgeSpace`, `PurgeNote`, and `PurgeFile` go first. After that, the device knows everything that was purged, and it does not create notes only to delete them a moment later. Every operation is saved in its own database transaction, together with its result. If the operation is older than the local change, [the local change wins](./conflicts.md).

The user interface updates after every applied operation.

**Upload.** The device encrypts its operations and sends them in groups. One request contains at most 256 operations and about 128 KiB of data. A bigger single operation is sent alone.

### 7. Report purges

The device tells the server which operations it purged. The server erases their data. Then the device deletes purged files from the server.

This step runs only if the upload succeeded. Otherwise, the server may not have these operations yet. Read [Purging](./purging.md).

### 8. Synchronize files

The device uploads and downloads files. This step runs even if step 6 or 7 failed. Read [File sync](./file-sync.md).

## Example

A laptop and a desktop share a group. Both have the same 36 operations.

1. The laptop is offline. The user makes two changes: `L1` at 10:05 and `L2` at 10:20.
2. The desktop is online. The user makes one change: `D1` at 10:10. The desktop synchronizes.
3. The laptop goes online and synchronizes.

At step 3, the histories look like this:

| Block | Operations | Laptop | Server |
|---|---|---|---|
| 1 | 1 to 16 | same | same |
| 2 | 17 to 32 | same | same |
| 3 | the rest | 33, 34, 35, 36, `L1`, `L2` | 33, 34, 35, 36, `D1` |

What the laptop does:

1. It gets three block checksums. The first two are equal. The third is different.
2. It skips 2 × 16 = 32 operations and asks for the rest. The server returns 5 operations.
3. It compares the IDs. The server does not have `L1` and `L2`. The laptop does not have `D1`.
4. It uploads `L1` and `L2` and applies `D1`.

Now the server and the laptop have 39 operations. Both sort them by time, so block 3 is the same on both sides: 33, 34, 35, 36, `L1`, `D1`, `L2`.

The desktop still has 37 operations. At the next synchronization, it downloads the 7 operations of block 3 and applies `L1` and `L2`.

### When a device was offline for a long time

Old operations go into the middle of the list, not to the end. They move all the operations after them. So all blocks from this place are different, and the device downloads more operations than it needs.

The result is still correct because the device compares IDs. It is only slower, and only once: after the synchronization, all blocks are equal again.

## Many groups

Every [group](./groups.md) synchronizes separately, and all groups synchronize at the same time. If one group fails, the others continue. At the end, the app shows one message with the names of all failed groups and the reasons.

The same group cannot synchronize twice at the same time. The second attempt returns an error.

## When something goes wrong

The algorithm does not store its progress. It compares the histories from the beginning every time. So the answer to almost any failure is: synchronize again.

| Failure | What happens next time |
|---|---|
| The connection is lost during the upload | The device uploads only the operations that the server does not have |
| The server got the operations, but the response was lost | The server has them already, so the blocks match |
| The app is closed while it applies operations | Applied operations are saved. The device applies the rest |
| The purge report fails | The device keeps the list and reports it again |
| A file fails | Other files continue. The device tries this file again |
| The session is expired | The app opens the sign-in window and repeats the synchronization once |

The upload is safe to repeat. If the server gets an operation that it already has, with the same ID and the same checksum, it accepts it and changes nothing. Every upload request is one transaction: the server saves all its operations or none of them.

## When it runs

Synchronization is manual. The app does not synchronize in the background. Read [how to start it](../manual/synchronization.md).

## Tests

The tests in [`tests/sync.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/tests/sync.rs) run real app instances against a test server. They are a good place to see how each case must work.
