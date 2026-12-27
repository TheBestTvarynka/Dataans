---
title: Sync device groups
description: Why spaces belong to groups, how groups work, and what happens when you join, leave, or delete one.
---

A **sync device group** is a set of devices that share the same spaces. Every space belongs to exactly one group. A group has a name, a password, and a color.

## The problem

Imagine two computers: a personal one and a work one. You want to have your work notes on both of them. But you do not want to have your personal notes on the work computer.

If the app synchronizes everything, this is not possible. You need to choose which spaces go to which devices.

```mermaid
flowchart TD
    subgraph H["Home computer"]
        H1["Personal"]
        H2["Work"]
    end
    subgraph O["Office computer"]
        O2["Work"]
    end
    subgraph S["Sync server"]
        S1["Personal"]
        S2["Work"]
    end
    H1 <--> S1
    H2 <--> S2
    S2 <--> O2
```

The home computer is in both groups. The office computer knows only the `Work` group. It does not download anything from `Personal`, and it does not have the keys for it.

## Why not something simpler

### Why not a "do not sync" flag on a space

It is the first idea that comes to mind: a checkbox on every space. It has two problems.

**The server cannot filter.** Operations are encrypted, and the server does not know to which space they belong. So it has to send all operations to every device. The office computer would download your personal notes and then hide them.

**All devices would have the same key.** The office computer could decrypt everything. A flag would be only a polite request to not look.

With groups, the separation is done by encryption. A device without the password cannot read the group, even if someone changes the app.

### Why not many servers

You could run one server for personal notes and another one for work. The separation is good, but the price is high. You need to run, update, and pay for several servers. And the app needs several sign-ins at the same time.

Groups give the same separation on one server.

## What is inside a group

| Property | Can it change? | Where it is stored |
|---|---|---|
| ID | No | On the device and on the server |
| Name | No | On the device. The server has only its hash |
| Password | No | Nowhere |
| Master key | No | Only on the device |
| Color | Yes | On the device. It is synchronized in encrypted form |

**The name and the password cannot change** because all keys are derived from them. A new name would mean new keys, and the app would have to encrypt all data again and upload it again. Read [Encryption](./encryption.md) for the details.

**The color can change.** It is just a decoration, so it is not used in the keys. The app sends it to other devices as a normal operation. The default color is `#70628a`.

The group is the border for everything:

- Every group has its own keys.
- Every group has its own history of operations.
- Every group synchronizes separately. If one group fails, the others still synchronize.
- Files of every group are in a separate folder.

A space cannot move to another group.

## Life of a group

### Create

1. The app checks that the name and the password are not empty and that this device has no group with this name.
2. The app derives the master key. It takes a moment because it is slow by design.
3. The app generates a random group ID.
4. The app saves the group in the local database.

This does not need the internet. The server learns about the group during the first synchronization. You can use the group without a server forever.

### Join

Joining connects a new device to an existing group. You need to be signed in.

1. The app derives the keys from the name and the password you typed.
2. The app sends the name hash and the authentication key to the server.
3. The server checks them and returns the group ID and a group token.
4. The app saves the group.

If the name or the password is wrong, the server does not tell which one. The spaces appear after the synchronization.

### Leave

Leaving removes the group from this device: all its spaces, notes, files, and keys. The data on the server and on other devices stays. You can join the group again later.

> [!WARNING]
> Changes that you have not synchronized are lost when you leave the group.

### Delete

Deleting removes the group from the server **and** from this device.

1. The server deletes all files of the group.
2. The server deletes all operations, the name hash, and the key hash.
3. The server keeps the group ID with the mark "deleted".
4. The app removes the group from this device.

The app contacts the server first. If the server does not respond, the app keeps the local data, and you can try again.

**Why does the server keep the ID?** Other devices still have the group. If the server forgot about it, the next device would register it again and upload everything back. With the mark, the server responds that the group was deleted, and nothing comes back.

Other devices keep their local copies. Nobody can erase them from the outside. On those devices, you can leave the group. After a group is deleted, its name can be used for a new group.

## When names collide

You can create the group `Notes` on two devices before the first synchronization. These are two different groups because they have different IDs.

The first device registers its group. The second device gets an error: the name is already taken on this server. The data on the second device is safe, but the group cannot synchronize. A group cannot be renamed. So create a group with another name, or leave the local group and join the existing one.

> [!TIP]
> Create the group on one device. On all other devices, use **join** and not **create**.

## Source code

- [`service/group.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/service/group.rs): create, join, leave, and delete in the app.
- [`services/group.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/crates/web-server/src/services/group.rs): the server part.
- [`keyring.rs`](https://github.com/TheBestTvarynka/Dataans/blob/main/dataans/src-tauri/src/dataans/keyring.rs): the keys of all groups in memory.
