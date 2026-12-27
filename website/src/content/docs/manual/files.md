---
title: Files and images
description: Attach files, paste images, open, save and remove them.
---

You can attach any file to a note. Dataans copies the file into its own directory. If you move or delete the original file, the copy in the note is not affected.

## Attach files

To a new note:

1. Click the paperclip (**Attach files**) next to the text field.
2. Select one or more files.
3. Type the note text and press `Enter`. A note cannot consist only of files.

To an existing note:

1. Click the paperclip above the note.
2. Select one or more files. They are attached at once.

The button is disabled while the files are being copied. You can continue to use the app.

## Paste an image

1. Copy an image, for example a screenshot.
2. Put the cursor in the note text.
3. Press the usual paste shortcut of your system.

The app saves the image as a PNG file, adds it to the text at the cursor, and attaches it to the note.

> [!NOTE]
> The image in the text and the attached file are separate. If you remove the image from the text, the file stays attached. Remove the file too if you do not need it.

You can change the size of an image in the text. See [Markdown in notes](./markdown.md#change-the-image-size).

## Work with attached files

Attached files are listed under the note.

| Action | How |
| --- | --- |
| Open the file in the default app | Click the file name |
| Show the file in the file manager | Move the mouse over the file and click the folder icon (**Open file location**) |
| Save a copy somewhere else | Three-dot menu, **Save as...** |
| Remove the file from the note | Three-dot menu, **Delete** |
| Erase the file permanently | Three-dot menu, **Purge** |

**Delete** has no confirmation. For a saved note, it only removes the file from the note. The file itself stays on the disk, and you can still find it in the [note history](./note-history.md). A removed file cannot be attached again, but you can attach a new copy.

**Purge** erases the file from the disk, from the history and, after synchronization, from other devices and the server. Read [Deleting and purging](./deleting-and-purging.md).

## What the file icon means

The icon next to the file name shows its state:

| Icon | State |
| --- | --- |
| File type (PDF, image, code, archive and others) | The file is on this device and on the sync server |
| Upload | The file is only on this device. It will be uploaded during the next synchronization. |
| Download | The file is only on the sync server. It will be downloaded during the next synchronization. |
| Broken file | The file is not on this device, and the app did not upload it to the server |

If you do not use synchronization, all files have the upload icon. This is normal.

## See all files of a space

Open the [space stats panel](./space-stats.md). It lists all files and shows all images of the space.

## Where files are stored

The files are in the `files` directory of the app data. A new file goes to `files/<group name>/<space id>/`. Read more in [Your data and backups](./data-and-backups.md).

Do not rename or move these files yourself. The app looks for them by their paths.
