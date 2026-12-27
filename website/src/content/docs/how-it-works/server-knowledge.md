---
title: What the server knows
description: What the sync server and an attacker can see, what they cannot see, and the honest limits.
---

The server does not see your notes. But "everything is encrypted" is never the whole truth. The server must know something to do its work. This page lists what it knows.

## What the server sees

| Data | Visible? | Why |
|---|---|---|
| Note text | No | Encrypted on the device |
| Space names and avatars | No | Encrypted on the device |
| File names and content | No | Encrypted on the device |
| Type of an operation | No | It is inside the encrypted data |
| Which space or note was changed | No | It is inside the encrypted data |
| Group color | No | It is a part of an encrypted operation |
| Group password and encryption key | No | They never leave the device |
| Group name | Only a hash | The server finds the group by the hash |
| Authentication key | During a request | The server saves only its Argon2 hash |
| Number of operations and files | Yes | The server stores them |
| Time of every operation | Yes | The server sorts operations by time |
| Size of every operation and file | Yes | Encryption adds 60 bytes and does not hide the size |
| Which operations are purged | Yes | Their data is empty |
| Who signs in | Yes | Cloudflare Access checks the person |
| IP addresses and request times | Yes | It is a normal web server |

So the server can say: "this group made 40 changes on Monday evening and uploaded a file of 3 MB". It cannot say what the changes were.

## What different attackers can do

### Someone stole the server database and storage

They get encrypted operations and files, checksums, Argon2 hashes, and hashes of group names. They cannot decrypt the data without the group password.

They can try to **guess** the password. For every guess, they must run PBKDF2 with 1 200 000 iterations and then check the result. A long random password makes this useless. A short password from a dictionary does not.

### Someone controls the server

They can do everything from the previous case. They can also:

- **Delete or hide data.** A server can always refuse to give the data back. Your devices still have full copies.
- **See the authentication key** when a device connects. With this key, they can pretend to be a member of the group for this server. They still cannot decrypt the data.
- **Report operations as purged.** The device believes the server when it says that an operation is purged. The device then deletes the body of this operation from its history. The note itself stays, but its [history](../manual/note-history.md) can lose versions.

They cannot create a fake note or change an existing one. Every operation has an HMAC, and a server without the key cannot compute it. A device also checks that the operation inside the encrypted data has the expected ID. So the server cannot replace one operation with another. Files do not have this ID check. The server can return another file of the same group, and the device does not notice it.

### Someone listens to the network

The connection uses HTTPS. A listener sees that you connect to your sync server and how much data you send.

### Cloudflare

Cloudflare Access works between the app and the server, so Cloudflare can see the requests. It sees the same things as the server. The notes and files inside the requests are encrypted.

### Someone has your device

This is the weak point. The local database, the files, and the master keys are not encrypted by the app. Use full-disk encryption and lock your screen.

### Someone knows the group password

If they can also sign in to your server, they can read and change everything in this group. They cannot open your other groups, because every group has its own keys.

## Honest limits

**A group name is easy to guess.** The server stores the SHA-256 hash of the name without a secret. Anyone with the database can hash `Work` or `Personal` and compare. Do not put secrets into a group name.

**The salt is not random.** It comes from the group name. If two people use the same group name and the same password, they get the same keys. Read [Encryption](./encryption.md) to learn why.

**A leaked password cannot be changed.** The person who learned it can decrypt all data they can download. You need a new group with a new password.

**The app does not hide activity.** The number, the size, and the time of changes are visible to the server.

**There is no list of devices.** The server does not know how many devices the group has. So it cannot show them, and it cannot disconnect one of them.

## Can I avoid the server?

Yes. The app works without a server, and nothing leaves your device until you sign in and synchronize. You can also run [your own sync server](../manual/sync-server.md). Then you are the person who can see the data from the first table.
