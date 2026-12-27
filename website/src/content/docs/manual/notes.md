---
title: Notes
description: Write, format, edit, copy and delete notes.
---

A note is a piece of Markdown text with optional files. Notes in a space are ordered by their creation time. The newest note is at the bottom.

## Write a note

1. Open a space.
2. Type the text in the field at the bottom of the window.
3. Press `Enter` or click the **Create note** button.

| Key | Action |
| --- | --- |
| `Enter` | Save the note |
| `Shift+Enter` | Start a new line |

A note must have some text. You cannot create a note that has only files. Spaces and empty lines around the text are removed.

## Drafts

If you do not finish a note, the app keeps it. Every space has its own draft. You can open another space or restart the app, and the text and the attached files are still there.

Drafts stay on this device. They are not synchronized.

## Format text with the keyboard

These shortcuts work when you write a new note and when you edit an old one. Select some text first, or press the shortcut and type after it.

| Shortcut | Result |
| --- | --- |
| `Ctrl+B` | `**bold**` |
| `Ctrl+I` | `_italic_` |
| `Ctrl+Shift+M` | `` `inline code` `` |
| `Ctrl+K` | `[link](url)`. The `url` part is selected, so you can paste the address at once. |
| `Ctrl+Shift+Q` | Adds `>` to all selected lines (a quote) |
| `Tab` | Moves the selected lines right by two spaces |
| `Shift+Tab` | Moves the selected lines left by two spaces |

The editor also helps you while you type:

- **Lists continue.** Press `Shift+Enter` at the end of a list item, and the next line starts with a new marker. In numbered lists, the next numbers are updated too.
- **Indentation is kept.** A new line starts at the same level as the previous one.
- **Code blocks are closed.** Type three backticks, and the app adds the closing three on the next line.

Read [Markdown in notes](./markdown.md) to see everything you can use in the text.

## Edit a note

The buttons of a note are hidden until you move the mouse over the top line of the note, where the time is.

1. Click **Edit note** (the pencil) above the note.
2. Change the text.
3. Press `Enter` or click **Save changes**.

Press `Esc` to stop editing. The saved note does not change. If you pasted an image while editing, the image stays attached to the note even after `Esc`.

The time above the note is its creation time. If the note was edited, move the mouse over the time to see when. All earlier versions are saved in the [note history](./note-history.md).

## Copy a note

Click **Copy note** above the note. The app copies the original Markdown text, not the formatted one.

You can also copy a part of a note:

- Click `inline code` to copy it.
- Move the mouse to the top right corner of a code block. Click the copy button that appears to copy the whole block.

## Attach files

Click the paperclip (**Attach files**) above an existing note, or next to the field for a new note. Read [Files and images](./files.md).

## Delete a note

1. Open the three-dot menu above the note.
2. Select **Delete note**.
3. Click **Confirm** or press `Enter`.

![The menu of a note: History, Delete and Purge](../../../assets/app/note-menu.png)

The note disappears from the list, but it is not erased. You can still read it in the **Deleted notes** tab of the [space stats panel](./space-stats.md). There is no button to restore a deleted note, but you can copy its text and create a new one.

To erase a note permanently, select **Purge note**. Read [Deleting and purging](./deleting-and-purging.md).
