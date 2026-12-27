---
title: Encryption
description: How Dataans derives keys from the group password and encrypts notes and files before upload.
---

Dataans encrypts notes and files on your device before it uploads them. The sync server stores only encrypted data. It never receives the group password or the encryption key.

This page explains how the keys are made, what the encrypted data looks like, and why each step exists. The code is in the [`dataans-crypto`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/dataans-crypto/src/lib.rs) crate.

## The problem

We need to solve three problems at once:

1. **The server must not read the data.** So the data must be encrypted with a key that the server does not know.
2. **The server must know who may access the group.** So the device must prove that it knows the password, but it must not send the password.
3. **The server must help to compare data.** The device and the server need to find out which operations are different. So the server needs a checksum of every operation, and the checksum must not reveal the content.

These are three different jobs. Each job gets its own key. All keys come from one group password.

## Key hierarchy

```mermaid
flowchart TD
    P["Group password"] --> M["Master key"]
    N["Group name"] --> M
    M --> A["Authentication key"]
    M --> E["Encryption key"]
    M --> C["Checksum key"]
    E --> G["AES-256-GCM key"]
    E --> H["HMAC-SHA256 key"]
```

### Step 1: from the password to the master key

A password is usually short and easy to guess. So we use a slow function to turn it into a key. An attacker has to run the same slow function for every guess.

```text
password   = SHA-256(group password)
salt       = SHA-256(group name)
master key = PBKDF2-HMAC-SHA256(password, salt, 1 200 000 iterations)
```

The master key is 32 bytes long.

The salt comes from the group name. Usually, a salt is random. Here it cannot be random, because a new device knows only the group name and the password. It must compute the same key without asking anyone. The salt still does its job: groups with the same password and different names have different keys.

The app removes spaces around the group name before it uses the name. The name is case-sensitive: `Work` and `work` give different keys.

### Step 2: from the master key to three group keys

The master key is already strong, so the next step can be fast. We use HKDF-SHA256 with a different label for every key.

| Key | HKDF label | Size | Purpose |
|---|---|---|---|
| Authentication key | `dataans-auth` | 32 bytes | Proves to the server that the device knows the password |
| Encryption key | `dataans-encryption` | 32 bytes | Encrypts operations and files |
| Checksum key | `dataans-checksum` | 64 bytes | Computes operation checksums |

The keys are independent. If you know one of them, you cannot compute the others or the master key. This is important because the server receives the authentication key. It does not help the server to decrypt anything.

### Step 3: from the encryption key to two working keys

Encryption needs two keys: one encrypts the data and one signs the result. They come from the encryption key. We use HKDF-SHA256 again.

| Key | HKDF label | Size |
|---|---|---|
| AES-256-GCM key | `dataans-encryption-aes-256-gcm` | 32 bytes |
| HMAC-SHA256 key | `dataans-encryption-hmac-sha256` | 64 bytes |

The HMAC keys are 64 bytes because it is the block size of SHA-256. HMAC uses such keys as they are.

See [`keys.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/dataans-crypto/src/keys.rs) for the code.

## Encrypted data format

Operations and files use the same format:

| Part | Size | Description |
|---|---|---|
| Nonce | 12 bytes | A random value, new for every encryption |
| Ciphertext | same as the data | The data encrypted with AES-256-GCM |
| Tag | 16 bytes | The AES-GCM authentication tag |
| HMAC | 32 bytes | HMAC-SHA256 of all the previous parts |

So encrypted data is always 60 bytes longer than the original data.

### Encryption

1. Generate a random 12-byte nonce.
2. Encrypt the data with AES-256-GCM. The result is the ciphertext and the tag.
3. Compute the HMAC over the nonce, the ciphertext, and the tag.
4. Join all the parts.

The nonce is random, so the same text encrypted twice gives different bytes. The server cannot see that two notes have the same text by comparing the encrypted data.

### Decryption

1. Check that the data is long enough to contain all the parts.
2. Compute the HMAC again and compare it with the received one. The comparison takes the same time for any input.
3. If the HMAC is wrong, stop. The app does not even try to decrypt the data.
4. Decrypt the ciphertext with AES-256-GCM. It checks the tag too.

If someone changes a single bit of the encrypted data on the server, the device notices it.

> [!NOTE]
> AES-GCM already protects the data from changes. The HMAC is a second, independent check. It covers the encrypted bytes and not the original text, so the app rejects bad data before decryption.

## Operation checksums

The device and the server compare operations by checksums. Encrypted data does not work for this purpose, because every encryption gives different bytes. So the device computes the checksum of the original data:

```text
checksum = HMAC-SHA256(checksum key, operation payload)
```

The same operation has the same checksum on every device in the group.

Why not a plain SHA-256? The server could then guess the content. It could take a short text, hash it, and compare the result. An HMAC needs the checksum key, and the server does not have it.

The checksum is also an extra check. After decryption, the device computes the checksum again. If it does not match, the synchronization of this group stops with an error.

Files have no checksum of this type. The HMAC inside the encrypted file protects them. Read [Sync algorithm](./sync-algorithm.md) to see how the checksums are used.

## What is encrypted

| Data | Protection on the server |
|---|---|
| Note text, space names, file names, group color | Encrypted as a part of the operation |
| File content | Encrypted |
| Operation ID and time | Not encrypted |
| File ID and group ID | Not encrypted |
| Group name | Only its SHA-256 hash is sent |

The full list is in [What the server knows](./server-knowledge.md).

## Keys in memory and on disk

**In memory.** The app loads the keys of all groups when it starts. All keys are wrapped in a special type. It overwrites the memory with zeros when the key is no longer needed. It also hides the key value in logs. Every key has its own Rust type, so it is not possible to use the checksum key for encryption by mistake.

**On disk.** The app never stores the group password. It stores the master key in the local database. So you type the password only once on every device, and the app does not repeat the slow step 1 on every start.

> [!WARNING]
> The local database and local files are not encrypted by the app. A person who can read your disk can read your notes and the master key. Use full-disk encryption, for example BitLocker, FileVault, or LUKS.

## Limits you should know about

- **The password decides everything.** 1 200 000 iterations make every guess slow, but they do not save a password like `qwerty`. Use a long, random password.
- **You cannot recover a lost password from the server.** The server does not have it.
- **There is no password change.** The keys depend on the name and the password. To use a new password, create a new group.
- **There is one key for the whole group.** A person who knows the password can read all spaces of the group, including the old data.
