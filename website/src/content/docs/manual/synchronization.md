---
title: Synchronization
description: Sign in, synchronize your groups, and add a second device.
---

Synchronization copies your data between your devices. It also works as a backup: the sync server keeps an encrypted copy of your groups.

Synchronization is optional. All other features work without it and without the internet.

Three facts to remember:

* **Synchronization is manual.** The app synchronizes only when you click a button.
* **Synchronization works per [group](./groups.md).** A device gets only the groups that it has joined.
* **The data is encrypted before it leaves the device.** The server cannot read your notes. See [what the server knows](../how-it-works/server-knowledge.md).

## Which server to use

The default sync server is `https://backup.dataans.com/`. A Dataans sync server is made for one person. Access to it is limited by [Cloudflare Access](https://www.cloudflare.com/zero-trust/products/access/), so you can sign in only if the server owner allowed your email.

You can also [run your own sync server](./sync-server.md). Read its limits before you start.

## Sign in

1. Click **Options** or press `Ctrl+,`.
2. Select **Synchronization**.
3. Check the sync server URL.
4. Click the cloud button (**Set up back up & sync**). A sign-in window opens.
5. Sign in with Cloudflare Access.
6. On the **Authorization** page, click **Let me in!**. The window closes.

![The Synchronization section with the server address](../../../assets/app/sync-settings.png)

Now you see the server URL and the **Sign out** button. The synchronize buttons appear in the main window.

The sign-in only opens the door to the server. It does not decrypt your data. The group password does that.

## Set up the first device

1. [Sign in](#sign-in).
2. [Create a group](./groups.md#create-a-group) if you do not have one.
3. Click **Synchronize** at the bottom of the spaces bar.

The app registers the group on the server and uploads its data and files.

## Set up the second device

1. [Install Dataans](./install.md) on the second device. Use the same version as on the first device.
2. Sign in to the same server.
3. In the app info window, select **Groups** and click **Join group**.
4. Enter the same group name and password.
5. Wait until the app downloads the data.

Do not create a group with the same name on the second device. That would be a different group. Use **Join group**.

```mermaid
sequenceDiagram
  participant A as First device
  participant S as Sync server
  participant B as Second device
  A->>A: Create a group
  A->>S: Synchronize
  B->>S: Join the group
  S->>B: Encrypted data
  B->>B: Decrypt with the group key
```

## Synchronize

There are two buttons. You see them only when you are signed in.

| Button | Where it is | What it does |
| --- | --- | --- |
| **Synchronize** | The bottom of the spaces bar | Synchronizes all groups |
| **Sync group** | The space header, next to the group name | Synchronizes only the group of the selected space |

One synchronization works in both directions. It uploads your changes and downloads the changes of other devices.

To move a change from one device to another, synchronize twice:

1. On the device with the change.
2. On the device that needs the change.

Groups are independent. If one group fails, the others are still synchronized. The error message contains the name of the failed group.

## Files

The app synchronizes files after notes. The icon of a file shows its state:

| Icon | Meaning |
| --- | --- |
| File type icon | The file is on this device and on the server. |
| Upload | The file is only on this device. It is not uploaded yet. |
| Download | The file is on the server, but not on this device. |
| Broken file | The file is not on this device, and it is not uploaded. |

Usually, the next synchronization fixes the upload and download states. For a broken file, first synchronize the device where the file was added. Then synchronize this device again.

The server saves at most 2 GB of one file. Do not attach larger files to notes that you synchronize: the server cuts them, and other devices cannot open them. Cloudflare can have a lower limit.

## If two devices changed the same thing

The last change wins. For example, you edit the same note on two devices and then synchronize both. All devices end up with the newer text.

The older text is not lost. You can find it in the [note history](./note-history.md). Read more in [Conflicts](../how-it-works/conflicts.md).

> [!NOTE]
> "Last" means the time on the device clock. Keep the clocks of your devices correct.

## If the session expires

Cloudflare Access sessions are limited in time. When the session expires, the app opens the sign-in window again. Sign in, and the app continues the synchronization.

If you close this window, the synchronization stops with the error "the session is expired: sign in again". Your data is safe. Click the button again when you are ready.

## Sign out

Click **Sign out** in the **Synchronization** section. Your groups, spaces, notes and files stay on the device. You can sign in again at any time.

## Versions

The app and the server must have the same version, except for the last number. For example, app `0.4.2` works with server `0.4.0`, but not with server `0.5.0`. Update all your devices together.

If something does not work, see [Troubleshooting](./troubleshooting.md#synchronization).
