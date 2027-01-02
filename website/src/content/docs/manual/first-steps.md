---
title: First steps
description: Create your first group, space and note in a few minutes.
---

When you run the Dataans for the first time, you will see an empty window:

![](../../../assets/app/first-run.png)

You cannot even create a new space.
This is because you need to create a group first.

Group - is a set of spaces that share the same password and synchronizes as a whole.

## 1. Create a new group

Every space belongs to a group.
You need a password for it even if you do not plan to synchronize your notes.

1. Press `Ctrl+,` or click **Options** at the bottom of the left bar.
   The **Groups** tab should be selected by default on the opened window.
2. Click **Create group**.
3. Type a name.
4. Type a password twice.
5. Click **Create**. It takes a moment, because the app calculates the encryption key from your password.

> [!IMPORTANT]
> You cannot change the group name or password later, and nobody can recover the password.
> Keep it in a password manager.
> You will need it to join this group on another device.

Read more in [Groups](./groups.md).

![](../../../assets/app/first-group.png)

You can change the group color to any color you want.

## 2. Create a new space

Now you can create your first space.

1. Go back to the main window and press `Ctrl+N` or expand side bar and click the plus button.
2. Type the space name in the header.
3. Choose the group in the drop-dowb.
4. Press `Enter`.
   You will see a new space created.
5. Change the space avatar by clicking on the current one (pencil icon will appear).

![](../../../assets/app/first-space.png)

## 3. Write a note

1. Type some text at the bottom of the window.
   You can use Markdown.
   It supports basic text formatting, in-note images (paste them from clipboard), tables, quotes, and more.
   Use `Shift+Enter` to start a new line without saving.
2. Attach files using a paperclip icon.
3. Press `Enter` to save the note.

```md
# Graph visualization algorithms

## Fast and Simple Horizontal Coordinate Assignment

[paper](https://scispace.com/pdf/fast-and-simple-horizontal-coordinate-assignment-2aawem94ts.pdf)

`Brandes-Köpf`

## Erratum: Fast and Simple Horizontal Coordinate Assignment

[paper](https://arxiv.org/pdf/2008.01252)

## Hierarchical Drawing Algorithms

[paper](https://cs.brown.edu/people/rtamassi/gdhandbook/chapters/hierarchical.pdf)

## Some related visualization implementations

- https://github.com/gml4gtk/pysugiyama
- https://github.com/paddison/rust-sugiyama
- https://github.com/bdcht/grandalf
- https://github.com/tomnelson/jungrapht-visualization
```

Then attached files to the note.
You should get something like this:

![](../../../assets/app/first-note.png)

The note appears in the list, with the formatting applied. Read more in [Notes](./notes.md).

## 4. Quake mode

Press `F12`.
The window disappears (hides).
Press `F12` again in any other app, and it comes back.

This is one of the core features of Dataans: you can always open your notes by pressing a key.
You can configure shortcut in the [configuration](./configuration.md).

Closing the window also only hides it.
The app keeps running in the background and you can see its icon in system tray.
To stop the app, click the tray icon and select **Quit**.

## What to do next

- Learn the [Markdown](./markdown.md) that Dataans supports.
- Learn the [keyboard shortcuts](./shortcuts.md).
- Set up [synchronization](./synchronization.md) if you have more than one computer.
