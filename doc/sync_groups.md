> [!IMPORTANT]
> This design document is entirely human-written.

# Sync Device Groups

[The initial data synchronization design](./sync_server.md) assumes that the user want to syncronize all the data between all their devices.
Every device where the user logged in and started the sync process eventually gets all that user data and files.
It is not a flaw, but I design choise I made in late 2204/early 2025 ([Web server and backup design #61](https://github.com/TheBestTvarynka/Dataans/pull/61)).
With this document I change that design decision and introduce **_Sync Device Groups_** or just **_Device Groups_**.

# Motivation

Over the year I used the synchronization (sync) feature of the Dataans application.
During that period I faced countless cases when I wanted to separate data between devices.
The biggest request is to separate work-related notes from my personal notes.
I did not want to have anything work-related on my personal laptop and vice-versa.

Another benefit of separating application data on different devices is lower the amount of downloaded data on the device.
When I install Dataans on my VM, for example, where I plan to debug/develop some feature in some specific environment, I do not want to download all previous history of changes.
Let me remind you, that Dataans synchronizes application data operations history, not application state.
Read more here: [Sync server#General overview](./sync_server.md#general-overview).

Before I start explaining how Sync Device Groups work, let me tell you why I discarded other approaches.

## "Just" add a new flag

The easiest way to split the data between devices is to "just" add a toggle for every space which will tell the application what spaces to sync on the device and which ones to skip.
This approach has disatvantages I cannot accept:

1. Dataans syncs operations history.
   All data is E2E encrypted.
   It means, that the web-server cannot look at the user's data and filter out uneeded spaces.
   This approach will work only if the Dataans filter out uneeded spaces during operations receiving.
   But it also mean, that the application will download unneeded spaces operations on every sync.
2. The second flaw follows from the first.
   Every device still receives all user's data.
   My work notes will reach my personal laptop anyway.
3. All data will be encrypted with the same encryption key.

Ideally, I would like to encrypt data on unrelated devices with different encryption keys and do not send the uneeded data to device.

## Support multiple sync servers

This is a more serious approach.
I really considered this approach before discarding it.

1. Synchronization infrastructure becomes a way more complex.
   You will need to set up a bunch of servers.
   Too much for such in-app feature.
   I bet it would have caused a temptation to use Kubernetes or something like that.
2. Impossible to have a shared space (a space available for all devices).
3. So far simple authentication would have became more complex.
   Do not want to experiment with that.

Ideally, I would like to keep everything in one web-server and do not make infrastructure and auth complicated.

## Finally, Sync Device Groups

After some considerations, I came up with a new thing I call **Sync Device Group**.
I believe that the feature name is self-explanatory enough but I still want to explain it in detail.
Read more below :arrow_down:.

# How it works

## Principles

Rules I followed when I worked on the design:

1. Do not send the device data it does not need.
2. Unrelated devices must use different encryption keys.
3. The sync server must remain one (relatively) simple web-server.
4. Keep E2E encryption.

## Design

What is a Sync Device Group (or just **group**)?
It is a set of devices that share the same spaces.
All devices in the same group receives updates (operations history) for all spaces that belong to that group. Image below demonstrates differences between old and new designs of synchronization:

![](./imgs/sync-device-groups-overview.png)

Next, let me clarify some aspects of groups behavior.

### Sync Device Group

Every space has a group it belongs to.
Every device the user uses can add itself to any group.
Each group has its own operations history.
During the synchronozation, the device receives operations history of groups it added itself into.
Every group uses different encryption key for E2E data encryption.
From the above, each group is minimalized old Dataans state.

Each group is protected by a password (passphrase).
This how the app derived a unique encryption key for each group.
Encryption is the same (except a small change in [encryption key derivation](#encryption-key-derivation)) as before, but for each group a different password is used.
Read more about encryption here: [Sync server#Encryption](./sync_server.md#encryption).

Pay attention: the sync server does not record what devices wich group uses.
Every logged on device can access the group data by group name and password.

### Default Group

Sync device groups is a major feature.
Also, I have been using Dataans for my notes for 1.5 years.
So, backward compatability is needed.

The Default Group is created automatically from existing spaces when you upgrade the application to version that has Sync Device Groups implemented.

Nope, you cannot move spaces between groups.
It is very hard to keep operations consistency betweed devices in that case.
But, you will be able to copy space data from one group to another.

If the user has unwanted spaces or notes in the group, they will be able to `purge` (wipe out) their data ompletely.
Read more about it below: [Sync](#sync).

## Encryption key derivation

Previously, the user needed to store password and salt and use it during sign-in.
Basically, it was like storing two passwords instead of one.

To simplify passwords and salt situation for the user, I proposed the following changes:

1. For the sync server side, the password is hashed with random salt and this salt is stored alongsire argon2 hash.
2. For encryption key derivation, the salt is group name hash.

## Sync server

I will explain sync server changes first.
In order to support groups, four improvements to the sync server is needed:

1. Store group passwords hashes.
2. Add group id and group hash to the operations table.
   Group hash is group name hash.
   It is needed when the user tries to add a device to the existing group: group name hash and password hash are compared with values stored inside sync server database.
3. Implement operations purging (wiping out): be able to keep operations hash but clear its body.
   It is needed to properly support permanent deletion (we will call it purging).
4. Simple access token authorization.
   The sync server must validate that the device is made a valid request.
   For example, the device that does not belong to the group must not be able to change group's data.
   To resolve this, the client must also attach an access token.

Only group id is stored unencrypted.
But each group id is just a random UUID, so it's ok.
The rest of informatino is encrypted inside operations.

When the application requests group operations history, the sync server simply filter all operations by provided group id and returns only relevant records.

Nothing complicated.
The sync server implementation stays clean and simple.

## Local storage

As expected, the desktop application side implementation is a bit more complex then sync server side.

1. A new entity must be added: `group`. And all related operations: group creation, updating, and quering.
2. Group is a special entity because its id is recorded in every operation row of the `operations` table.
3. The "speciality" mentioned above causes one small additional step to the sync process.
   The first step of sync process is local group uploading (registering).
   The application uploads group id and password to the server (without any operations. This is why it is called _registering_).
   When the user creates a new group, the sync server does not know about it.
   If we start sync process without registering new groups, the sync server will fail to add this new group operations.
4. Add `checsksum` column to each operation in the `operations` table.
   Previously, the application calculated each operation hash on each sync.
   Fron now on, the operation hash is stored alongside operation body.
5. Add `entity_id` to each operation in the the `operations` table.
   Currently, there is no way to query all operations related with some entity.
   For example, we cannot query all `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note operations without parsing operation body.
   `entity_id` is an id of the space, note, or file related to the operation.
6. Add `purged` table which will trach purged entities (purged note, space, or file ids. all in one table).

## Sync

1. Register new groups (if any).
2. Spawn sync process for each group.
   Group's sync algorithm is the same as before but with group id added.
   Nothing changed in it.
3. Wait till all sync jobs are finished.

### Purging

Purging is eracing data permanently without a change to restore it.
Regular deletion in Dataans app keeps entity data and simply sets `is_deleted = true`, so it is not shown on the UI.
Purging is needed when uneeded information is being accidentally added to the wrong space/note.
For example, you pasted a work-related API key into the personal space.
Logically, you do not want it to appear in operations history on the personal laptop.

Purging works as follows:

0. The application now stores operation checksum locally alongside its unencrypted body.
1. When the user decides to purge some data, it is actually removed from the local operations history, but with one catch.
   Purging wipes out operations content only but keeps operation rows and their checksums.
   For example, when the user purge a `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note, then `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note operations bodies (`operation` column of `operations` table for rows that are related to the note (creation, updating, etc)) will be cleared but ids and checksums will be kept.
2. Purged entity id is added to the special table (`purged`) that tracks such entities (they will be needed during sync).
3. Purging adds a new special operation to the operations table: `PurgeNote(id)`, or `PurgeSpace(id)`, or `PurgeFile(id)`.
4. During the sync, the client sends all ids from the `purged` table to the sync server.
   The sync server sees this request and purges its operations too.
5. When applying remote operations, check `purged` table for operation entity id.
   If it present there, purge the operation.
   Report this operation to the sync server (purge it on server-side).

Now let's see how the another client sees purged data by the first client and how it decides to purge its own local database.
Syncing purged data:

1. The sync process starts as usual.
   The client receives operations to apply.
2. When it sees purge operation, it also performs purging on its local database too and adds purged entity id to the `purged` table.
3. You may notice, that the client may upload operations of purged entity before applying purging on local database (applying and uploading operatinos are concuttent tasks).
   That's not aproblem.
   The clien will report these operations for purgin later.
   The same thing may happen with any client on any stage of synchronization.
   Eventually, even when any of client receice new operations of purged entity, it would automatically purge them, because `purged` table tracks purged entities.
4. When applying remote operations, check `purged` table for operation entity id.
   If it present there, purge the operation.
