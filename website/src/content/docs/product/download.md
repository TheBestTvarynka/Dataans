---
title: Download
description: Download Dataans for Windows, Linux or macOS, or build it yourself.
---

Dataans is free and open source. All files are on the [GitHub release page](https://github.com/TheBestTvarynka/Dataans/releases/latest).

## Release 0.4.0

| System | Installers | Without installation |
| --- | --- | --- |
| **Windows** (x64) | `dataans_0.4.0_x64-setup.exe`, `dataans_0.4.0_x64_en-US.msi` | `dataans-x86_64-pc-windows-msvc.exe` |
| **Linux** (x64) | `dataans_0.4.0_amd64.deb`, `dataans-0.4.0-1.x86_64.rpm` | `dataans_0.4.0_amd64.AppImage`, `dataans-x86_64-unknown-linux-gnu` |
| **macOS** (Apple silicon) | `dataans_0.4.0_aarch64.dmg` | `dataans-aarch64-apple-darwin` |
| **macOS** (Intel) | `dataans_0.4.0_x64.dmg` | `dataans-x86_64-apple-darwin` |

The same page has the sync server: files with names that start with `web-server`.

> [!WARNING]
> Release 0.4.0 does not start on a computer where Dataans was never installed, because the configuration file is missing. The fix is in the source code but not in a release yet. Follow [these steps](../manual/install.md#create-the-configuration-files) before the first start.

## What is not in 0.4.0

This website describes the current source code. These features were added after release 0.4.0:

> [!NOTE]
> To use them now, [build the app from the source code](../manual/install.md#build-from-the-source-code). Otherwise, wait for the next release.

| Feature | What it does |
| --- | --- |
| [Groups](../manual/groups.md) | Choose which spaces go to which devices |
| [Purging](../manual/deleting-and-purging.md) | Erase notes, files and spaces permanently |
| [Note history](../manual/note-history.md) | See all versions of a note |
| [Space stats panel](../manual/space-stats.md) | See files, images, links and deleted notes of a space |
| [Markdown in space names](../manual/spaces.md#use-markdown-in-names) | Bold text, code and links in names |
| [Resizable spaces bar](../manual/spaces.md#the-spaces-bar) | Change the width. The app remembers it. |
| [Data migration](../manual/migration.md) | Move data of older versions into groups |

The synchronization also works in a new way. An app built from the current source code cannot synchronize with a server of version 0.4.0.

## Source code

```bash
git clone https://github.com/TheBestTvarynka/Dataans.git
```

- [The repository](https://github.com/TheBestTvarynka/Dataans)
- [How to build the app](../manual/install.md#build-from-the-source-code)
- [How to run a sync server](../manual/sync-server.md)

The code has the [MIT license](https://github.com/TheBestTvarynka/Dataans/blob/main/LICENSE).

## Next step

Read [Install Dataans](../manual/install.md) and then [First steps](../manual/first-steps.md).
