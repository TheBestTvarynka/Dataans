---
title: Spaces
description: Create, open, rename and delete spaces, and change their avatars.
---

A space is a list of notes about one topic. It works like a chat: new notes appear at the bottom. You can have a space for work, for a project, for recipes, or for anything else.

Every space belongs to one [group](./groups.md). You choose the group when you create the space, and you cannot change it later.

## The spaces bar

The spaces bar is on the left side of the window. It lists your spaces.

- **Order.** The space with the newest note is always first. A space without notes is ordered by its creation date.
- **Size.** The bar can be expanded or minimized. An expanded bar shows avatars and names. A minimized bar shows only avatars. Press `Ctrl+S` or click the **Toggle panel** button to switch.
- **Width.** Drag the line on the right side of the expanded bar. The width can be from 160 to 1000 pixels.

The app remembers the state and the width of the bar after a restart.

![The main window: spaces on the left, notes of the selected space on the right](../../../assets/app/main.png)

## Create a space

1. Press `Ctrl+N` or click the **+** button (**Add a new space**) at the top of the expanded spaces bar.
2. Type the name in the header.
3. Choose the group. The group of the current space is selected for you.
4. Press `Enter` or click **Create**. Press `Esc` or click **Cancel** to stop.

If you have no groups, the app asks you to create one first. Read [First steps](./first-steps.md).

![The form for a new space at the top of the window](../../../assets/app/new-space.png)

## Open a space

Click the space in the spaces bar. You can also use the keyboard when a space is already open:

| Shortcut | Action |
| --- | --- |
| `Alt+2` | Open the next space |
| `Alt+1` | Open the previous space |

After the last space, the app goes to the first one.

## The space header

The header above the notes shows the group name, the space avatar and the space name. The group name has the color of the group.

It also has buttons:

- **Sync group** synchronizes only this group. It is shown when you are [signed in to a sync server](./synchronization.md).
- **Find note** [searches](./search.md) in this space.
- The three-dot menu has **Delete space** and **Purge space**.
- **Toggle space stats** shows the [panel](./space-stats.md) with files, images, links and deleted notes.

## Rename a space

1. Press `Ctrl+E` or click the pencil next to the name.
2. Change the name.
3. Press `Enter` to save or `Esc` to cancel.

## Use Markdown in names

Space names support simple Markdown:

| You type | You get |
| --- | --- |
| `**Work**` | Bold text |
| `_Ideas_` | Italic text |
| `~~Old~~` | Crossed out text |
| `` `api` `` | Code. Click it to copy. |
| `[docs](https://example.com)` | A link. Click it to open. |

Headings, lists, tables and other multi-line elements do not work here. A name like `# general` stays as it is.

## Change the avatar

A new space has the default avatar. To set your own image:

1. Move the mouse over the avatar in the header.
2. Click the pencil on it.
3. Select an image: PNG, JPEG, BMP, GIF, WebP, SVG, TIFF or ICO.

The app copies the image, so you can delete the original file.

## Delete a space

1. Press `Ctrl+Delete` or select **Delete space** in the three-dot menu.
2. Click **Confirm** or press `Enter`.

The space and all its notes disappear from the app. The data stays in the database and in the history, but the app has no button to restore a deleted space.

To erase a space with all its notes and files permanently, select **Purge space**. Read [Deleting and purging](./deleting-and-purging.md) first.
