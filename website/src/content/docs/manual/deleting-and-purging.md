---
title: Deleting and purging
description: The difference between deleting and purging, and what happens on your other devices.
---

Dataans has two ways to remove data:

* **Delete** hides the data. It stays in the local database and on the sync server.
* **Purge** erases the data. The content is removed from this device, from the sync server, and from your other devices.

Delete is the right choice for everyday work. Purge is for data that must not exist anymore. For example, a password that you pasted by mistake.

> [!WARNING]
> Purged data cannot be restored. Dataans has no trash bin and no undo for a purge.

## Comparison

| What | Delete | Purge |
| --- | --- | --- |
| **Note** | The note disappears from the space. You can still find it in the **Deleted notes** tab. | The note, its history and all its files are erased. |
| **File** | The file is removed from the note. The file itself stays on the disk. | The file is removed from the note, the disk and the sync server. |
| **Space** | The space and its notes disappear from the app. The data stays in the database. | The space, all its notes and all its files are erased. |
| **Group** | The group is erased from the sync server and from this device. | There is no separate purge. Deleting a group already erases it. |

And this is how the two actions behave:

| Question | Delete | Purge |
| --- | --- | --- |
| Is the content still in the local database? | Yes | No |
| Is the content still on the sync server? | Yes, encrypted | No, after the next synchronization |
| Is the note history kept? | Yes | No |
| Do I need to type a confirm phrase? | No, except for groups | Yes |
| What do other devices do after they synchronize? | They hide the data | They erase the data |

## Notes

Open the note menu (**⋮**) and choose **Delete note** or **Purge note**.

![The menu of a note: History, Delete and Purge](../../../assets/app/note-menu.png)

**Delete note** asks for a simple confirmation. Press `Enter` to confirm or `Esc` to cancel.

A deleted note is not lost. Open the [space stats panel](./space-stats.md) and select the **Deleted notes** tab. There you can:

* copy the note text,
* look at the [note history](./note-history.md),
* purge the note.

There is no restore button. To bring a deleted note back, copy its text and send it as a new note.

**Purge note** erases the note, its history and all its files. This includes files that you removed from the note earlier.

## Files

Open the file menu (**⋮**) and choose **Delete** or **Purge**.

**Delete** removes the file from the note. The file stays on the disk, and the note history still shows it. You cannot attach the same file to the note again from the app. If you need it, add it as a new file.

**Purge** erases the file. If the file is a space avatar, the space gets the default avatar.

There is one special case. If you have not sent the note yet, **Delete** also removes the local copy of the attached file from the disk. The app does not ask for a confirmation. Your original file is not touched.

> [!NOTE]
> An image in a note has two parts: the file, and the Markdown text that shows it. If you remove only the Markdown text, the image file stays attached to the note.

## Spaces

Open the menu in the space header and choose **Delete space** or **Purge space**. You can also press `Ctrl+Delete` to delete the selected space.

> [!WARNING]
> The app does not show deleted spaces. After you delete a space, you cannot open it, restore it or purge it from the app. If you want to erase a space, purge it. Do not delete it first.

## Groups

A group has the **Leave** and **Delete** buttons. They do different things:

| | Leave | Delete |
| --- | --- | --- |
| Data on this device | Erased | Erased |
| Data on the sync server | Kept | Erased |
| Can I join the group again? | Yes | No |
| Other devices | Nothing changes | They keep their local copy, but they cannot synchronize the group anymore |

Both buttons ask for a confirm phrase. Read more in [Groups](./groups.md#leave-a-group).

## The confirm phrase

You cannot purge something with one wrong click. The app shows five random words, and you must type them.

![The purge dialog that asks to type a confirmation phrase](../../../assets/app/purge-confirm.png)

1. Read the message. It says what will be erased.
2. Type the phrase exactly as it is shown.
3. Click **Confirm** or press `Enter`. The button is disabled until the phrase matches.

Press `Esc` or click **Cancel** to keep the data.

## What other devices see

Deleting and purging are changes like any other. They reach your other devices through [synchronization](./synchronization.md):

1. You purge a note on the first device. The note is erased there at once.
2. You synchronize the first device. The sync server erases the content of the note and its files.
3. You synchronize the second device. The note and its files are erased there too.

Until step 3, the second device still has the note. So, after an important purge, synchronize all your devices.

The sync server keeps a small record that something was purged. The record does not contain the content. It is needed to tell the other devices about the purge. The details are in [How purging works](../how-it-works/purging.md).

> [!NOTE]
> Purging does not touch copies outside of the app data. For example, [manual backups](./data-and-backups.md) and files that you saved with **Save as...** stay where they are. The [log files](./data-and-backups.md#logs) can also contain the text of the note. Delete them from the `logs` folder if it is important.
