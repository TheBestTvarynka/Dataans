---
title: Keyboard shortcuts
description: All shortcuts that you can change, and all fixed editor shortcuts.
---

## Shortcuts that you can change

Set these shortcuts in the [config file](./configuration.md). Restart the app after a change.

| Option | Default | What it does |
| --- | --- | --- |
| `toggle-spaces-bar` | `Ctrl+s` | Makes the spaces bar small or wide |
| `create-space` | `Ctrl+n` | Opens the form for a new space |
| `edit-current-space` | `Ctrl+e` | Edits the selected space |
| `delete-current-space` | `Ctrl+Delete` | Deletes the selected space, after a confirmation |
| `select-prev-list-item` | `Alt+1` | Selects the previous space or the previous found note |
| `select-next-list-item` | `Alt+2` | Selects the next space or the next found note |
| `find-note` | `Ctrl+f` | Searches notes in all spaces |
| `find-note-in-selected-space` | `Ctrl+m` | Searches notes in the selected space |
| `open-app-info` | `Ctrl+,` | Opens the app info window |
| `regenerate-space-avatar` | `Ctrl+r` | Does nothing in the current version |

They are in the `[key-bindings]` section. One more shortcut is in the `[app]` section:

| Option | Default | What it does |
| --- | --- | --- |
| `app-toggle` | `F2` | Shows or hides the app. It works in the whole system |

If the focus is in the [space stats panel](./space-stats.md), the `find-note` shortcut opens the search of this panel.

### How to write a shortcut

Write the modifiers first and then one key. Join them with `+`:

```toml
[key-bindings]
create-space = "Ctrl+Alt+n"
find-note = "Ctrl+Shift+F"
```

* The modifiers are `Ctrl`, `Shift`, `Alt` and `Meta`. `Meta` is the `Cmd` key on macOS and the `Win` key on Windows.
* The key is the name that the browser reports, such as `n`, `1`, `,`, `Delete` or `F5`.
* Large and small letters are different. With `Shift`, write a large letter: `Ctrl+Shift+F`.
* The modifiers must match exactly. `Ctrl+f` does not react to `Ctrl+Shift+F`.

## Editor shortcuts

These shortcuts are fixed. They work when you write a new note and when you edit an old one.

### Send and cancel

| Shortcut | What it does |
| --- | --- |
| `Enter` | Sends the note. When you edit a note, saves it |
| `Shift+Enter` | Starts a new line |
| `Esc` | Cancels the editing of a note |

`Shift+Enter` keeps the indentation and continues a list. In a numbered list, it adds the next number and updates the numbers below.

### Format text

| Shortcut | Result |
| --- | --- |
| `Ctrl+B` | `**bold**` |
| `Ctrl+I` | `_italic_` |
| `Ctrl+K` | `[link](url)` |
| `Ctrl+Shift+M` | `` `code` `` |
| `Ctrl+Shift+Q` | `> quote` |

Select some text first, and the shortcut formats this text. After `Ctrl+K`, the `url` part is selected, so you can paste the address at once.

### Other

| Shortcut | What it does |
| --- | --- |
| `Tab` | Moves the selected lines right by two spaces |
| `Shift+Tab` | Moves the selected lines left by two spaces |
| `` ` `` three times | Creates a code block and adds its closing line |
| `Ctrl+V` | Pastes text. If the clipboard has an image, adds the image to the note |

See [Markdown](./markdown.md) for all supported formatting.

## Dialogs and search

| Shortcut | Where | What it does |
| --- | --- | --- |
| `Enter` | A dialog | Confirms. With a [confirm phrase](./deleting-and-purging.md#the-confirm-phrase), only when the phrase matches |
| `Esc` | A dialog | Cancels |
| `Enter` | The space form | Creates or renames the space |
| `Esc` | The space form | Closes the form without changes |
| `Esc` | Search | Leaves the [search](./search.md) |
