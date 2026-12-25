> [!IMPORTANT]
> This design document is entirely human-written.https://github.com/TheBestTvarynka/Dataans/blob/feat/sync-groups-rfc/doc/sync_groups.md

> [!NOTE]
> This document is simply a design document.
> It is not a formal specification or anything like that.
> The implementation may (and most likely will) be different from this document.
> This document describes how I see the Sync Device Groups feature and how I would like it to function.

# Sync Device Groups

[The initial data synchronization design](./sync_server.md) assumes the user wants to synchronize all data across all their devices.
Every device where the user logged in and started the sync process eventually gets all that user data and files.
This isn't a flaw, but a design choice I made in late 2204/early 2025 ([Web server and backup design #61](https://github.com/TheBestTvarynka/Dataans/pull/61)).
With this document, I'm changing that design decision and introducing **_Sync Device Groups_**, or just **_Device Groups_**.

# Motivation

Over the past year, I used the synchronization (sync) feature of the Dataans application.
During that period, I faced countless cases when I wanted to separate data between devices.
The biggest request is to separate work-related notes from my personal notes.
I didn't want anything work-related on my personal laptop, and vice versa.

Another benefit of separating application data across devices is reducing the amount of data downloaded to the device.
When I install Dataans on my VM, for example, where I plan to debug/develop a feature in a specific environment, I don't want to download the full history of changes.
Let me remind you that Dataans synchronizes application data operation history, not application state.
Read more here: [Sync server#General overview](./sync_server.md#general-overview).

Before I start explaining how Sync Device Groups work, let me tell you why I discarded other approaches.

## "Just" add a new flag

The easiest way to split the data between devices is to "just" add a toggle for every space that tells the application which spaces to sync on the device and which ones to skip.
This approach has disadvantages I cannot accept:

1. Dataans syncs operations history.
   All data is E2E encrypted.
   This means the web server cannot inspect the user's data and filter out unnecessary spaces.
   This approach works only if Dataans filters out unnecessary spaces when receiving operations.
   But it also means that the application will download unneeded space operations on every sync.
2. The second flaw follows from the first.
   Every device still receives all the user's data.
   My work notes will reach my personal laptop anyway.
3. All data will be encrypted with the same encryption key.

Ideally, I would encrypt data on unrelated devices with different encryption keys and not send unnecessary data to the device.

## Support multiple sync servers

This is a more serious approach.
I really considered this approach before discarding it.

1. Synchronization infrastructure becomes way more complex.
   You will need to set up a bunch of servers.
   Too much for such an in-app feature.
   I bet it would have caused a temptation to use Kubernetes or something like that.
2. Impossible to have a shared space (a space available for all devices).
3. So far, simple authentication would have become more complex.
   Do not want to experiment with that.

Ideally, I would like to keep everything on one sync server and not complicate the infrastructure and auth.

## Finally, Sync Device Groups

After some consideration, I came up with a new thing I call **Sync Device Group**.
I believe that the feature name is self-explanatory enough, but I still want to explain it in detail.
Read more below :arrow_down:.

# How it works

## Principles

Rules I followed when I worked on the design:

1. Do not send the device data it does not need.
2. Unrelated devices must use different encryption keys.
3. The sync server must remain one (relatively) simple sync server.
4. Keep E2E encryption.
5. Keep a local-first (offline-first) approach.

## Design

What is a Sync Device Group (or just **group**)?
It is a set of devices that share the same spaces.
All devices in the same group receive updates (operation history) for all spaces in that group. The image below demonstrates differences between old and new designs of synchronization:

![](./imgs/sync-device-groups-overview.png)

Next, let me clarify some aspects of group behavior.

### Sync Device Group

Every space belongs to a group.
Every device the user uses can add itself to any group.
Each group has its own operations history.
During the synchronization, the device receives the operations history of groups it added itself to.
Every group uses a different encryption key for E2E data encryption.
From the above, each group is a minimized old Dataans state.

Each group is protected by a password (passphrase).
This is how the app derives a unique encryption key for each group.
Encryption is the same (except for a small change in [encryption key derivation](#encryption-key-derivation)) as before, but for each group a different password is used.
Read more about encryption here: [Sync server#Encryption](./sync_server.md#encryption).

Pay attention: the sync server does not record which devices use which group.
Every logged-on device can access the group data by group name and password.

### Existing spaces

Syncing device groups is a major feature.
I've also been using Dataans for my notes for 1.5 years.
So, backward compatibility is preferred.
Let me clarify: backward compatibility cannot be achieved at 100% because of the complexity of this feature and some of my past decisions.
So, **breaking changes are allowed, but data loss is not allowed**.

There is no Default Group.
When you upgrade the application to a version that has Sync Device Groups implemented, you choose a group for every existing space.
Read more about it below: [Migration](#migration).

Nope, you cannot move spaces between groups.
It is very hard to keep operations consistent between devices in that case.
But you are able to copy space data from one group to another.

If the user has unwanted spaces or notes in the group, they will be able to `purge` (wipe out) their data completely.
Read more about it below: [Purging](#purging).

## Encryption key derivation

Previously, the user needed to store a password and salt and use them during sign-in.
Basically, it was like storing two passwords instead of one.

To simplify the password and salt situation for the user, I proposed the following changes:

0. The sync server must not see the group's password and name.
   So, the application derives two different keys from the master key.
   The master key is the base key derived from the user's password and group name:
   So, they are both hashed before uploading to the server (during logon and registration):
   ```rust
   // Pseudocode.
   let password = sha256(group_password);
   let salt = sha256(group_name);
   let master_key = pbkdf2::<Sha256>(password, salt, 1_200_000);
   ```
1. The `authentication_key` is Argon2-hashed with a random salt, and this salt is stored alongside the `argon2` hash on the sync server.
   ```rust
   // Pseudocode.
   // Sent to the server, stored as `argon2(authentication_key)`:
   let authentication_key = hkdf(master, "dataans-auth");
   ```
2. The `encryption_key` is derived from the master key.
   ```rust
   // Pseudocode.
   // Never leaves the device; used for user data encryption:
   let encryption_key  = hkdf(master, "dataans-encryption");
   ```

Thus, even if the sync server is hacked during device logon/registration and an attacker obtains the authentication key, the user's data will remain safe because it is encrypted with a different key.

But it also means that the encryption key for existing data will change.
The migration implementation will re-encrypt all operations and files on the sync server.
It may take a lot of time, but is needed to do.

The symmetric encryption scheme remains the same (AES-GCM + HMAC-SHA256).

### Group name duplicates

A user can create two groups with the same name.
For example, one group on the first device, and the group with the same name on another device.
There is no way to prevent this because Dataans follows a local-first approach and the sync server connectivity is not required for group creation.

The collision can happen only in one case: when the other device registered a group with the same name and synced it with the server.
In that case, a group with the same name on another device is not synced at all.
It means that the server knows nothing about it.
In that case, the application will simply ask the user to rename the group.
It costs nothing because no one needs to re-encrypt anything.
It is **the only case** when the user can change the group's name.

### Access model

Since I introduced device groups, the sync server needs to control synchronization so the device would not add invalid operations to the group it does not belong.
I don't plan to add anything fancy here.
At the moment, when the device adds itself to the group, the sync server replies with a token that the device must include in every request in the `dataans_group_token` header during synchronization.
This token signals to the sync server that the device knows the group's password, so it can push operations to this group.

The access token is a simple JWT token with `group_id` in the payload and an HMAC-SHA256 checksum.
This token allows everything: operations uploading, file uploading, purging, etc.
Everything within the group.
Access levels are out of scope and are not needed at this point.

The JWT token has an expiration date (validity period).
Since the application stores the master key in the local database, when the JWT expires, the application automatically requests a new JWT token from the server.
The user does not need to re-type the password.

The device will have a separate access token for each group it knows.

### Operation hash

Previously, the operation hash was plain SHA256 over the operation's content.
It is not secure because the attacker can guess the content by computing random data and checking its hash.
From this version, the application will use HMAC_SHA256 to calculate the operation hash.

```rust
// Pseudocode.
let checksum_key  = hkdf(master, "dataans-checksum");

// Checksum:
let hash = hmac::<Sha256>(operation, checksum_key);
```

Since the application rebuilds operations and re-encrypts everything on the server side, it is not hard to recalculate operation hashes too.

## Sync server

I will explain sync server changes first.
In order to support groups, the following improvements to the sync server is needed:

1. Rename the `user` table to the `groups` table.
   Previously, the user table contained the user's password hash and the user's id.
   Basically, it meant the only existing group password.
   We will change that.
   The `user` table is called `groups` and will have `id` (primary key), `name_hash` (hash of the group name), and `key_hash` columns.
   It is needed when the user tries to add a device to the existing group: the group name hash and password hash are compared with values stored inside the sync server database.
2. Implement operations _purging_ (wiping out) API: be able to keep the operations hash but clear its body.
   It is needed to properly support permanent deletion (we call it _purging_).
   This purging API also includes routes for removing user files permanently.
3. Simple access token authorization.
   The sync server must validate that the device has made a valid request.
   For example, the device that does not belong to the group must not be able to change the group's data.
   To resolve this, the client must also attach an access token.
4. Add a `group_id` column to the `operations` table.
   Since we support multiple groups, the server needs to know which operation belongs to which group.
5. Refactor the file management API.
   Files should no longer be in one common place.
   The device from one group should not be able to remove a file from another group if it does not possess the second group's token.
   Thus, all files must belong to a group.
   The server must track this and deny invalid requests.
6. Implement group creation and removal API.
   **Note:** It is impossible to edit a group's name.
   Only creation and deletion of groups are supported.
7. Implement a new HTTP header.
   Something like `dataans_version`.
   The server must ensure that the client runs a compatible Dataans desktop application version.

Only the group ids, operation ids, and `created_at` timestamps are stored unencrypted.

When the application requests group operations history, the sync server simply filters all operations by the provided group id and returns only relevant records.

## Local storage

As expected, the desktop application side implementation is a bit more complex than the sync server side.

1. A new entity must be added: `group`. And all related operations: group creation and querying.
   The group name and password are used by the device to access its data.
   It is like a username and password.
   The group name **cannot be changed** after the group is created.
   Now each space has it own group it belongs.
   This will be ensured by adding a `group_id` column to the `spaces` table.
2. A group is a special entity because its id is recorded in every operation row of the `operations` table.
3. The "specialty" mentioned above causes one small additional step in the sync process.
   The first step of the sync process is local group uploading (registering).
   The application uploads the group id, group name hash, and password to the server (without any operations. This is why it is called _registering_).
   When the user creates a new group, the sync server does not know about it.
   If we start the sync process without registering new groups, the sync server will fail to add operations for this new group.
4. Add a `checksum` column to each operation in the `operations` table.
   Previously, the application calculated each operation hash on each sync.
   From now on, the operation hash is stored alongside the operation body.
5. Add an `entities` table which will tell which entities are involved in the operation.
   Each operation is linked to one or two or more entities.
   Note editing is linked to a note id and a space id.
   Adding a file to the note is linked to a note id, a file id, and a space id.
   Currently, there is no way to query all operations related to some entity.
   For example, we cannot query all `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note operations without parsing the operation body.
   A new `entities` table will allow the application to query all entity operations.
6. New column for the `operations` table: `purge_reported`.
   It signals that this operation was purged AND it was updated on the sync server.
7. New column for the `operations` table: `is_purged`.
   It signals that this operation was purged.
8. Add a `purged` table which will track purged entities (purged note, space, or file ids. all in one table).
9. Improve file handling by adding a `space_id` column to the `files` table.
   It will make it impossible to have unknown files in the database.
   Corresponding file creation and querying actions will also be refactored.
10. Implement a new HTTP header.
   Something like `dataans_version`.
   The client sends it for every HTTP request to the sync server, so the server can check that this Dataans desktop application is compatible with the server.

### Groups lifecycle

**Group creation.**
The user on any device can create a new group.
The group is added locally and will be uploaded to the sync server on the next sync.
The group has a password, and the user is responsible for keeping it safe.
There is no possibility to change the group's name or password.
Both of them are permanent.

**Group color.**
The app renders the group name with the group color background.
The group is created with the default color, and the user can change it only after the group creation.
So, unlike the group creation, the color change is an ordinary synchronized operation: `SetGroupColor(group_id, color)`.
The group row stores the color and its update time (last write wins).
The operation involves no entities, because the group is never purged by entity purging.
A device that joins the group has never updated it, so any color change downloaded from the sync server wins.

The sync server does not track devices.
When the device leaves the group, the application only deletes the group's data locally.
The sync server keeps the group's data.
To purge the group, the user must explicitly click the purge group button.

So, the device has two options:

1. Leave the group (e.g., remove it locally).
2. Purge the group (e.g., remove all the group's data from the server).
   Other devices will not be able to restore the group by syncing their old group operations.
   The purged group remains purged forever.

The server does not have a list of concrete devices for each group.
No one has such a list.
The device is added to the group when the user types the group's name and password, and the application loads the group's operations into the local database.
Moreover, it is impossible to tell on which device the operation was performed.

I was thinking about adding device tracking labels, but decided that I do not need them and can skip them.

## Migration

> [!IMPORTANT]
> Sync all devices before upgrading to a new version.

This feature is a breaking change in many places (way too many places than I initially expected).
It is impossible to make it fully backward compatible with the previous Dataans version.
When you run a new version of the Dataans application, it will rewrite the internal database structure.
It will also assume that the sync server is updated.
When you update the sync server, clients on the previous Dataans version will no longer be able to sync.
They must be updated to the same desktop application version as the sync server.

Dataans application can't update the local database just by running a migration and some scripts.
The changes are too breaking.
The database migration only renames old tables to `legacy_*`.
If they have any data, the application opens the migration window on every start until the migration is finished.

In this window, the user chooses an action for every old space (including deleted ones):

* Move the space into an existing or a new group.
* Delete the space permanently: locally and from the sync server.

The application remembers the choice, but nothing happens until the user starts the migration.
Then the application does the following:

1. Backs up the database to `backups/dataans.before-groups.sqlite`.
2. Rebuilds the local operations history.
   Some operations are split into many other operations.
   The overall outcome and edits history are the same, but take more operations in the table.
   Only data recorded in the operations history is migrated.
3. Moves files.
4. Drops old tables.

All of this works offline.
An interrupted migration can be continued: the choice is kept, and everything that is already done is skipped.
After that, the usual synchronization uploads the fresh operations history and files to the sync server.

**Only one device must migrate the data.**
On all other devices, the user deletes all old spaces permanently, then joins groups and synchronizes them.
It is important not to upgrade other Dataans application instances until the first one is successfully migrated and synchronized.
That's a user's responsibility.
It is kinda inconvenient, but it's the best I can do to make the transition with less risk of data corruption.

### Operations

Operations keep their ids and creation times (truncated to microseconds, the sync server precision), with a few exceptions:

* `CreateSpace` and `UpdateSpace` are split into the space operation and `SetSpaceAvatar`.
* `SetNoteFiles` is replaced with `AddNoteFile` and `RemoveNoteFile`.
  If the user removed the file and attached it again later, the removal is skipped, because a removed file is never reattached.
* Several operations cannot have the same creation time, because their order would be undefined.
  So, additional operations are created a few microseconds later.
* The old space avatar was created before the space.
  Now every file belongs to a space, so such a file is created right after the space.

### Files

One of the biggest problems is hanging files.
At the moment, the application has a lot of files with an unknown relation to other database entities.
For example, images pasted from clipboard are just files and the application does not know to which note or space they belong.
Unfortunately, there is no 100% correct way of fixing it.
It is caused by a design flaw I made earlier.
The only possible way is to take each note, parse it, and extract note image files.
The application will eventually find hanging files that are not used in any notes or space images.
Such files will be removed completely.

One file can belong to only one note.
If the same file is used in several notes, the first note keeps it, and every other note gets its own copy (the image link in the note text is updated).

Attached files and space avatars are moved to the `{group name}/{space id}` directory.
Pasted images stay where they are, because note texts contain their paths.

During the migration, all files will be re-encrypted with a new encryption key: the synchronization uploads them to their groups.
The old file is deleted from the sync server only after the new one is uploaded.
Files that exist only on the sync server are downloaded and decrypted with the old encryption key first.
The application saves this key on the first start, because the next sign-in erases it from the profile.
If the key is already lost, such files are kept on the sync server.

It will take a while but it needs to be done.

## Sync

### Atomic operations

Atomic is not a fully correct term in this case, but it is a 100% cool term :sunglasses:.
So, let's keep it.

The current operations history implementation has a big flaw.
Some operations touch too many entities.
For example, the space creation operation (`CreateSpace` operation) touches the space entity + the file entity (avatar image id) and actually performs two actions: creating a space and linking the space avatar with an image.
It is a problem.
Imagine a situation when we want to remove the avatar file completely from the app.
It would be impossible, because when we remove the file completely, then the space avatar id value would be incorrect (SQLite would not even allow us to delete the file row because it is referenced by the space row).
We can edit the space to some other avatar id, but the old value will remain in operations history.
And history replication will fail on a new device, because we removed the file completely (see [Purging](#purging)).
Another example: the `SetNoteFiles` action.
If the user decided to erase the note file completely without any trace, it would be impossible to do.
We cannot edit the saved action, and we cannot remove this action completely (because all note files will be unlinked from the note).

The app must log user operations that are _atomic_.
This will allow spaces/notes/files [purging](#purging) without any problems.
The bad news is this is one of the biggest structure-breaking changes I could even imagine in this app.
But I do not see any other way out, so it is.

Space creation will be split into two operations:

1. Space creation with the default avatar.
   The default avatar is not a row in the files table.
   Now it must be a hardcoded image path or image base64 data.
2. Setting up a space avatar.

It will be impossible to create a space and set its avatar in one operation.
The user will be forced to do it using two operations.

Another problem: images (pasted images from the clipboard).
Previously, they were added as files to the files table and uploaded.
The frontend then loads them as links automatically from the file system.
The problem with this strategy is that these images are not linked to a note or space.
From the database perspective, they are just files without any connections.
Starting with this feature, every pasted image is listed as a note file.
Removing image MD text from a note will not remove the image from the note files list.
The user needs to do it manually.

Note file and image operations will work as follows:

1. Note creation without a file.
2. Adding a file to a note as a separate operation (only one file per operation).
3. Removing a file from a note as a separate operation (only one file per operation).
4. Pasting an image from the clipboard for embedding in it; the note attaches this image as a file note (separate action).

Note-adding and file-removal operations do not need `created_at` or `updated_at` timestamps.
It is impossible to add the same file twice.
Even if the user uploads the same file twice, they will be two different files in the app database with two different ids.
One file can be attached to at most one note.
A file removed from a note is never reattached.
There is only one catch: clocks on different devices may be super unsynced.
It is possible for a `RemoveNoteFile` operation to arrive before an `AddNoteFile` operation.
Time is complex in the computer world.
This case is resolved by simply ignoring `AddNoteFile` if `RemoveNoteFile` already exists for a specified file.
Applying `RemoveNoteFile` before `AddNoteFile` is no-error and silenced.

Creating (uploading) a file automatically assigns a space id for the file.
The file cannot belong to two spaces at the same time.
This helps the application avoid hanging files.
Files from a discarded draft note continue to live in the space and will be deleted/purged with the space.

### Purging

Purging permanently erases data without a chance to restore it.
Regular deletion in the Dataans app keeps entity data and simply sets `is_deleted = true`, so it doesn't show in the UI.
Purging is needed when unneeded information is being accidentally added to the wrong space/note.
For example, you pasted a work-related API key into the personal space.
Logically, you do not want it to appear in operations history on the personal laptop.

Purging works as follows:

0. The application now stores operation checksums locally alongside their unencrypted bodies.
1. When the user decides to purge some data, it is actually removed from the local operations history, but with one catch.
   Purging wipes out operations content and sets the `is_purged` property to `1`,  but keeps operation rows and their checksums.
   For example, when the user purge a `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note, then `b8e6e7a0-54a3-4883-83d1-587a1a213d34` note operations bodies (`operation` column of `operations` table for rows that are related to the note (creation, updating, etc)) will be cleared but ids and checksums will be kept.
2. The purged entity id is added to the special table (`purged`) that tracks such entities (they will be needed during sync).
3. Purging adds a new special operation to the operations table: `PurgeNote(id)`, or `PurgeSpace(id)`, or `PurgeFile(id)`.
4. During the sync, the client sends all operation ids that were purged, but the sync server was not informed about them before (`purge_reported` column).
   The sync server sees this request and purges its operations too.
5. When applying remote operations, skip the operation if at least one of its entity its is in the `purged` table (except for `Purge*` operations).
   If it is present there, purge the operation and do not apply the operation actions (it means _"skip it"_).
   Report this operation to the sync server (purge it on the server side).
6. An operation which was added and purged before sync processing is always uploaded as a sub (as an empty) operation.
7. **Important moment:** no operations must be purged on the server side till the corresponding purge operation is uploaded.

Space purging automatically purges all notes and files within this space.
Note purging automatically purges all files related to this note.
Space avatar purging automatically sets the space avatar to the default image (which must not be a row in the `files` table).

Purging a parent entity purges all child entities and all their operations.
The list of purged operations is uploaded to the sync server, and then all other devices receive purged operations and purge local ones too.
Purging removes rows from the local database too.
Unlike deletion, which simply sets `is_deleted` to `true`, purging actually deletes rows.

### Purging groups

When the user purges the group, all operations for that group are purged.
But the sync server needs to remember which groups were purged so clients don't simply recreate them from their local history.
When the group is purged, its row in the `groups` table is kept, but the name hash and key hash are both cleared.
This allows the sync server to recognize purged groups.

### Updated sync algorithm

Now let's see how another client sees data purged by the first client and how it decides to purge its own local database.
Syncing purged data:

1. The sync process starts as usual.
   The client receives operations to apply.
2. You may notice that the client may upload operations of a purged entity before applying purging on the local database (applying and uploading operations are concurrent tasks).
   That's not a problem.
   The client will report these operations for purging later.
   The same thing may happen with any client at any stage of synchronization.
   Eventually, even when any client receives new operations for a purged entity, it will automatically purge them, because the `purged` table tracks purged entities.
3. When applying remote operations, the first round is to scan all received remote operations and check for `Purge*` operations.
   If they are present, add their entity ids to the `purged` table and purge corresponding entities (including child entities).
   So, when the client tries to apply any operation, the `purged` table contains a fresh list of purged entities.
4. If there are purged rows that are not reported to the sync server (`is_purged = 1` and `purge_reported = 0`), then they are reported to the sync server and their `purge_reported` is set to `1`.
5. The client reports purged operations only after successful local operations upload.
   The client sets `purge_reported = 1` only when the sync server replies with a successful status code.
   **Note:** an operation purged *while a sync is running* must wait for the next sync.  

Overall synchronization steps look like this (some of them can be run concurrently):

- register groups
- compare blocks
- fetch operations
- store incoming stubs
- apply operations
- upload operations
- report purges
- sync files

Group synchronization runs in parallel.
Failing to synchronize one group should not affect other groups.
