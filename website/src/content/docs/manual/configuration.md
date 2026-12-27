---
title: Configuration
description: The config file, all its options, and how to change them.
---

Dataans keeps its settings in one text file: `config.toml`. The file uses the [TOML](https://toml.io/) format. The app creates it on the first start.

## Change a setting

1. Click **Options** or press `Ctrl+,`, and select **Settings**.
2. Click **Edit config file**. The file opens in your default editor.
3. Change the value and save the file.
4. Quit the app from the tray menu and start it again.

![The Settings section of the app info window](../../../assets/app/settings.png)

> [!NOTE]
> The app reads the config only when it starts. Closing the main window does not quit the app: it only hides the window. Use **Quit** in the tray menu.

The **Settings** section shows the current value of every option. You cannot change the values there. The only exception is **Autostart**: this checkbox starts the app together with your system. It is not a part of the config file.

## Where the file is

| System | Path |
| --- | --- |
| Linux | `~/.local/share/com.tbt.dataans/configs/config.toml` |
| macOS | `~/Library/Application Support/com.tbt.dataans/configs/config.toml` |
| Windows | `%APPDATA%\com.tbt.dataans\configs\config.toml` |

The **Settings** section shows the full path too. Click **Open config file location** to open the folder.

To use another folder for all of this data, set the `DATAANS_APP_DATA_DIR` environment variable before you start the app. Only the [drafts](./notes.md#drafts) stay in the old place.

## The default file

```toml
[key-bindings]
toggle-spaces-bar = "Ctrl+s"
create-space = "Ctrl+n"
edit-current-space = "Ctrl+e"
delete-current-space = "Ctrl+Delete"
select-prev-list-item = "Alt+1"
select-next-list-item = "Alt+2"
find-note = "Ctrl+f"
find-note-in-selected-space = "Ctrl+m"
regenerate-space-avatar = "Ctrl+r"
open-app-info = "Ctrl+,"

[appearance]
theme = "theme_dark.toml"

[app]
app-toggle = "F2"
always-on-top = false
hide-window-decorations = false
hide-taskbar-icon = false
```

All three sections must be in the file. You can remove any single option. Then the app uses its default value.

> [!WARNING]
> If the file has a mistake, the app does not start. See [The app does not start](./troubleshooting.md#the-app-does-not-start).

## `[app]`

| Option | Type | Default | Meaning |
| --- | --- | --- | --- |
| `app-toggle` | Shortcut | `"F2"` | Shows or hides the app. It works in the whole system, even when the app is hidden. |
| `always-on-top` | `true` or `false` | `false` | Keeps the window above other windows. |
| `hide-window-decorations` | `true` or `false` | `false` | Hides the title bar and the borders of the window. |
| `hide-taskbar-icon` | `true` or `false` | `false` | Hides the app icon from the taskbar. |
| `base-path` | Folder path | `""` | The folder for your data. Empty means the default folder. |

### `base-path`

This option moves the database, the files, the profile and the migration backup to another folder. The `configs` and `logs` folders stay in the default place.

The app does not move existing data. Do it yourself:

1. Quit the app.
2. Copy the `db`, `files`, `profile` and `backups` folders to the new place.
3. Set `base-path` to the full path of the new folder.
4. Start the app and check your notes.
5. Delete the old folders.

> [!WARNING]
> There is a known problem. With a custom `base-path`, the app looks in the default folder when you click an image in the note text. The same happens when you open a file of a note that you have not sent yet. So, these actions fail. Files attached to saved notes open normally.

If you want to move everything, `DATAANS_APP_DATA_DIR` is the better choice. It does not have this problem.

## `[appearance]`

| Option | Type | Default | Meaning |
| --- | --- | --- | --- |
| `theme` | File path | `"theme_dark.toml"` | The theme file. The path starts from the `configs` folder. |

Read [Themes](./themes.md) to change the colors.

## `[key-bindings]`

These options change the shortcuts inside the app. The full list and the format are in [Keyboard shortcuts](./shortcuts.md#shortcuts-that-you-can-change).
