---
title: Troubleshooting
description: Common problems and how to solve them.
---

## First steps for any problem

1. Read the error message in the corner of the window.
2. Look in the [log files](./data-and-backups.md#logs). They usually have more details.
3. Quit the app from the tray menu and start it again.

## The app

### The app does not start

The usual reason is a mistake in the [config file](./configuration.md). For example:

* the file is not correct TOML,
* one of the sections `[key-bindings]`, `[appearance]` or `[app]` is missing,
* a shortcut has a wrong format.

Start the app from a terminal to see the error. Then fix the file.

If you cannot find the mistake, rename `config.toml` to `config.old.toml` and start the app. It creates a new file with default values. Your notes are not affected.

### The window disappeared

The app is hidden, not closed. Press `F2`, or open the tray menu and click **Toggle**.

### The `F2` key does not show the app

Another application may use this key. Choose another key in the `app-toggle` option of the [config file](./configuration.md#app) and restart the app.

### My config changes do nothing

The app reads the config only when it starts. Click **Quit** in the tray menu and start the app again. Closing the window is not enough.

### I cannot create a space

A space needs a group. [Create a group](./groups.md#create-a-group) first.

### The Data migration window opens every time

You have data from an old version. The window opens until every old space is moved or deleted. See [Migrate old data](./migration.md).

### Opening a file or an image fails

If you set the `base-path` option, images in the note text do not open when you click them. This is a [known problem](./configuration.md#base-path). Open the image from the list of attached files under the note.

If the file icon is a broken file or a download arrow, the file is not on this device. See [Files are missing](#files-are-missing-after-the-synchronization).

## Synchronization

### There are no synchronize buttons

The buttons are visible only when you are signed in. See [Sign in](./synchronization.md#sign-in).

### Cloudflare does not let me in

The server owner must allow your email. The default server is not a public service. You can [run your own](./sync-server.md).

### Nothing happens after I click "Let me in!"

The app accepts a sign-in only from the domains that are built into it. If you use your own server, you must [allow its domain in the app](./sync-server.md#allow-your-domain-in-the-app).

### The versions are not compatible

The app and the server must have the same major and minor version. Update the older one.

### The session is expired

Synchronize again and sign in when the window opens.

**Join group** and **Delete** (a group) do not open this window. If they fail, sign out, sign in again and repeat the action.

### Invalid group name or password

* Check the name and the password. Large and small letters are different.
* Synchronize the group on the first device. A group that was never synchronized is not on the server.
* Check that both devices use the same server URL.

There is no way to reset a group password. If you lost it, but one device still has the group, your data is safe on that device. Create a new group there and copy the notes.

### The sync server has another group with the same name

You created two groups with the same name on two devices. The error asks you to rename the group, but the app cannot do it. See [The same name on two devices](./groups.md#the-same-name-on-two-devices).

### The group is deleted on the sync server

Somebody deleted this group from another device. The local copy still works, but it cannot be synchronized. Copy the notes that you need to another group and then leave this one.

### Changes from another device do not appear

Synchronization is manual, so both devices must do it:

1. Synchronize the device that has the change.
2. Synchronize the device that needs the change.

Check also that the space is in a group that both devices have joined.

### Files are missing after the synchronization

The device that has the file must upload it first. Synchronize that device, wait until it finishes, and synchronize this device again.

### My edit disappeared

Probably you edited the same note on two devices. The last change wins. Open the [note history](./note-history.md) and copy the text that you need.

## Report a problem

If nothing helps, [open an issue on GitHub](https://github.com/TheBestTvarynka/Dataans/issues). Please write:

* the app version from the **Settings** section,
* your operating system,
* what you did, what you expected and what happened,
* the error message and the related log lines. Remove private information from them: logs can contain the text of your notes.
