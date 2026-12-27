---
title: Install Dataans
description: Install Dataans from a release or build it from the source code.
---

You can install Dataans in two ways:

- **From a release.** It is fast, but the latest release (0.4.0) does not have the newest features.
- **From the source code.** It takes longer, but you get everything this manual describes.

The [Download](../product/download.md) page compares the two versions.

## Install a release

1. Open the [latest release](https://github.com/TheBestTvarynka/Dataans/releases/latest) on GitHub.
2. Download the file for your system.
3. If Dataans was never installed on this computer, [create the configuration files](#create-the-configuration-files).
4. Install and start the app.

| System | Files |
| --- | --- |
| Windows | `x64-setup.exe` or `x64_en-US.msi` installers, or a single `.exe` file |
| Linux | `.deb`, `.rpm`, `.AppImage`, or a single binary |
| macOS | `aarch64.dmg` for Apple silicon, `x64.dmg` for Intel |

### Create the configuration files

Release 0.4.0 does not start if the configuration file is missing. This happens on a new computer. The problem is already fixed in the source code, but the fix is not released yet.

Until then, create the files before the first start:

1. Create the `configs` directory:

   | System | Directory |
   | --- | --- |
   | Windows | `%APPDATA%\com.tbt.dataans\configs` |
   | Linux | `~/.local/share/com.tbt.dataans/configs` |
   | macOS | `~/Library/Application Support/com.tbt.dataans/configs` |

2. Download [`config.toml`](https://raw.githubusercontent.com/TheBestTvarynka/Dataans/0.4.0/dataans/src-tauri/resources/configs/config.toml) and [`theme_dark.toml`](https://raw.githubusercontent.com/TheBestTvarynka/Dataans/0.4.0/dataans/src-tauri/resources/configs/theme_dark.toml).
3. Put both files into the `configs` directory.

On Linux, these commands do the same:

```bash
dir=~/.local/share/com.tbt.dataans/configs
url=https://raw.githubusercontent.com/TheBestTvarynka/Dataans/0.4.0/dataans/src-tauri/resources/configs
mkdir -p "$dir"
curl -fL "$url/config.toml" -o "$dir/config.toml"
curl -fL "$url/theme_dark.toml" -o "$dir/theme_dark.toml"
```

The next version creates these files itself when you install it with an installer. The single binary files do not contain the default configuration, so they still need these steps.

## Build from the source code

> [!WARNING]
> The `main` branch is in active development. It can be unstable, and it can be incompatible with a sync server that runs an older version. If you use synchronization, build the app and the server from the same version.

1. Install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. They include Rust and system libraries.
2. Install the build tools:

   ```bash
   rustup target add wasm32-unknown-unknown
   cargo install tauri-cli --version "^2.0.0" --locked
   cargo install --locked trunk
   ```

3. Download the source code:

   ```bash
   git clone https://github.com/TheBestTvarynka/Dataans.git
   cd Dataans/dataans
   ```

4. Build the app:

   ```bash
   cargo tauri build
   ```

The result is in the `target/release` directory of the repository:

- `target/release/bundle` contains the installation packages.
- `target/release/dataans` is the app itself. You can run it without installation. Do not move it to another directory: on the first start, it copies the default configuration from the `resources` directory next to it.

## Upgrade from 0.4.0 or older

The newer version stores data in a different way. When you start it for the first time, it opens a window that helps you move your old notes into [groups](./groups.md).

Before the upgrade, synchronize all your devices and read [Migrate old data](./migration.md). Upgrade one device first.

## Start the app with the system

1. Press `Ctrl+,` or click **Options** at the bottom of the spaces bar.
2. Open **Settings**.
3. Turn on **Autostart**.

## Next step

Continue with [First steps](./first-steps.md).
