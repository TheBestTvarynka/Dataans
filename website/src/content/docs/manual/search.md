---
title: Search
description: Find a note in one space or in all spaces.
---

Dataans searches in the text of your notes. You can search in all spaces or only in the current one.

## Search in all spaces

1. Press `Ctrl+F`. The spaces bar turns into a search list.
2. Type a word or a part of it. The results appear while you type.
3. Click a result. The app opens its space and jumps to the note.
4. Press `Esc` to finish the search and see your spaces again.

You can also type in the **Search note...** field at the top of the spaces bar and press `Enter`.

![Search results in the spaces bar](../../../assets/app/search.png)

## Search in the current space

1. Open the space.
2. Press `Ctrl+M` or click **Find note** (the magnifier) in the space header.
3. Type the text.

The space is shown above the results, so you always know where you search.

## How the search works

- The app looks for the exact text you type. `note` finds `notebook`, but `my note` does not find `note my`.
- **Upper and lower case letters are different.** `rust` does not find `Rust`.
- The app searches in the original Markdown text. To find a link, you can type a part of its address.
- File names are not searched. Use the [space stats panel](./space-stats.md) to find a file.
- Deleted notes are not searched. The panel can search them too.

Each result shows the space and the first 30 characters of the note. The oldest notes are first.

## Move through the results

After you click a result, `Alt+2` and `Alt+1` move the selection to the next and the previous result. They only move the selection. Click a result to open it.

You can change all shortcuts in the [configuration](./configuration.md).
