# Overview

The `dataans-crypto` crate contains all Dataans cryptography: group key derivation, data encryption, and operation checksums.
It implements the "Encryption key derivation" section of [`sync_groups.md`][1].

## Rules

* All cryptographic code belongs to this crate.
  Other crates must not depend on cryptographic primitives directly.
  (The desktop application still has its own legacy implementation; it will be migrated separately.)
* Every key and secret is wrapped in a [`secrecy`](https://docs.rs/secrecy/) type.
  Secrets must be zeroized on drop and must never be printed (`Debug`, logs, error messages).
  Expose a secret only where it is passed to a cryptographic primitive.
* Store AES and HMAC keys as `Key<Aes256Gcm>` and `Key<Hmac<Sha256>>` (64 bytes, the SHA-256 block size) inside `SecretBox`.
  The `hybrid-array` `zeroize` feature makes them zeroizable.
  The master key and the authentication key stay plain 32-byte arrays.
* Every kind of key has its own new type (`MasterKey`, `EncryptionKey`, `ChecksumKey`, ...), so keys cannot be mixed up.
* The crate does not depend on the network, the environment, or web API types.
* Changing derivation parameters or the encrypted data format breaks compatibility with existing data.
  Do it only together with a data migration.

[1]: ../../doc/sync_groups.md#encryption-key-derivation
