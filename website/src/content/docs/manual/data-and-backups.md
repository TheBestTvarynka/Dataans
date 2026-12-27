---
title: Your data and backups
description: Where Dataans keeps your data, and how to back it up and restore it.
---

All your data is on your device, in one folder. You can copy this folder at any time.

## Where the data is

| System | Folder |
| --- | --- |
| Linux | `~/.local/share/com.tbt.dataans` |
| macOS | `~/Library/Application Support/com.tbt.dataans` |
| Windows | `%APPDATA%\com.tbt.dataans` |

The place is different if you set the `DATAANS_APP_DATA_DIR` environment variable or the [`base-path`](./configuration.md#base-path) option.

## What is inside

```text
com.tbt.dataans/
├── configs/
│   ├── config.toml
│   └── theme_dark.toml
├── db/
│   └── dataans.sqlite
├── files/
│   └── <group name>/<space id>/...
├── profile/
│   ├── profile.json
│   └── ui_state.json
├── backups/
│   └── dataans.before-groups.sqlite
└── logs/
```

| Folder | What it contains |
| --- | --- |
| `configs` | Your [settings](./configuration.md) and [themes](./themes.md) |
| `db` | The database with groups, spaces, notes and their history |
| `files` | Attached files, images and avatars. Files from older versions can be in other subfolders |
| `profile` | The sign-in data and the state of the panels. `profile.json` exists only while you are signed in |
| `backups` | The copy of the database that the [migration](./migration.md) made. Only if you had old data |
| `logs` | The [log files](#logs) |

> [!WARNING]
> Do not rename, move or edit anything in the `db` and `files` folders. The app will not find your files or will not start.

## The local data is not encrypted

Dataans encrypts the data that goes to the sync server. It does not encrypt the data on your disk. The database contains the note texts and the group keys as they are.

To protect the data, turn on the disk encryption of your system. Keep your backups in a safe place too.

## Back up by hand

1. Quit the app: open the tray menu and click **Quit**. Closing the window is not enough.
2. Copy the whole data folder to another disk.
3. Start the app again.

If you use `base-path`, copy that folder too.

To restore the backup:

1. Quit the app.
2. Replace the data folder with your copy.
3. Start the app.

Use the same or a newer version of the app to open the backup.

On Windows and macOS, the text of a note that you have not sent yet is not in this folder. Send your notes before you make a backup.

On Linux, the folder also has files of the web engine that draws the interface, such as `storage`. They contain your unsent notes.

## Back up with the sync server

[Synchronization](./synchronization.md) keeps an encrypted copy of your groups on the sync server. To restore the data on a new device, sign in and join the groups.

For that you need the **group name** and the **group password**. Nobody can restore the data from the server without them.

The two ways work best together:

| | Copy of the folder | Sync server |
| --- | --- | --- |
| Works without the internet | Yes | No |
| Encrypted | No | Yes |
| Contains the settings | Yes | No |
| Protects from an accidental purge | Yes | No, the purge is synchronized too |

> [!NOTE]
> The app has no export and import buttons in the current version.

## Logs

The app writes logs to the `logs` folder. It starts a new file every week and keeps at most two files.

The logs help to find the reason of a problem. To change the level of detail, set the `DATAANS_LOG` environment variable before you start the app. The default value is `dataans=trace`, which is the most detailed level.

> [!WARNING]
> Look through a log file before you share it. With the default level, it contains the text of your notes and the names of files and spaces.

## Remove all data

1. If you want to erase the data on the sync server too, [delete the groups](./groups.md#delete-a-group) first.
2. Quit the app.
3. Delete the data folder.
4. On Windows, also delete `%LOCALAPPDATA%\com.tbt.dataans`. It contains the data of the web engine, for example unsent notes.
