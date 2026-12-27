---
title: Themes
description: Change the colors and sizes of the app with a theme file.
---

A theme is a text file with colors and sizes. The app has one built-in theme: `theme_dark.toml`. You can change it or create your own.

## Change the current theme

1. Click **Options** or press `Ctrl+,`, and select **Settings**.
2. Click **Edit theme file** next to the theme name.
3. Change the values and save the file.
4. Quit the app from the tray menu and start it again.

## Create your own theme

It is better to keep the original theme and work with a copy.

1. Click **Open config file location** in the **Settings** section.
2. Copy `theme_dark.toml` to a new file in the same folder. For example, `my_theme.toml`.
3. Change the colors in the new file.
4. Set the new theme in the [config file](./configuration.md):

   ```toml
   [appearance]
   theme = "my_theme.toml"
   ```

5. Restart the app.

If the file from the `theme` option does not exist, the app creates it with the default colors.

To go back, set `theme` to `"theme_dark.toml"`.

## The format

Every line has a name and a value:

```toml
note-background-color = "#303446"
note-font-size = "1em"
```

* A color can be any CSS color: `"#303446"`, `"rgb(48, 52, 70)"` or `"teal"`.
* A size can be any CSS size: `"1em"`, `"16px"`.
* Every value must be in quotes.
* The app does not check the values. If a color is wrong, the related part of the window has no color or looks strange.

If you remove a line, the app uses its built-in default.

> [!NOTE]
> The colors of code blocks are fixed, including the background. A theme cannot change them.

## All variables

### Notes list and borders

| Variable | Default | Meaning |
| --- | --- | --- |
| `notes-background-color` | `#232634` | Background of the notes list and the history window |
| `notes-border-color` | `#24192a` | Lines between panels and headers |

### Spaces bar

| Variable | Default | Meaning |
| --- | --- | --- |
| `spaces-background-color` | `#232634` | Background of the spaces bar, the space stats panel and the sections list in the app info window |
| `spaces-tools-background-color` | `#232634` | Background of the top part of the spaces bar |
| `spaces-tools-border-color` | `#c6c4af` | Not used now |
| `spaces-tools-text-color` | `#c6c4af` | Has no visible effect now |
| `spaces-font-size` | `1.3em` | Text size of the space names |
| `space-background-color` | `#232634` | Background of a space in the list |
| `space-text-color` | `#e0e0e7` | Text of a space in the list |
| `space-hover-background-color` | `#3c4449` | Background of a space, a found note or another list item under the mouse |
| `space-selected-background-color` | `#70628a` | Background of the selected space, section or tab |

### Space header and note input

| Variable | Default | Meaning |
| --- | --- | --- |
| `messages-info-background-color` | `#232634` | Background of the space header |
| `messages-info-text-color` | `#ababad` | Text in the space header |
| `messages-editor-background-color` | `#303446` | Background of the note input |
| `messages-editor-text-color` | `#c6d0f5` | Has no visible effect now. The note input uses `note-text-color` |
| `editor-file-background-color` | `#232634` | Not used now |
| `tools-panel-height` | `35px` | Height of the headers |

### Notes

| Variable | Default | Meaning |
| --- | --- | --- |
| `note-background-color` | `#303446` | Background of a note, menus and the app info window |
| `note-text-color` | `#c6d0f5` | Text of a note and of the note input |
| `note-font-size` | `1em` | Text size of a note |
| `note-headers-text-color` | `#e78284` | Headings |
| `note-link-color` | `#829edd` | Links and the background of attached files |
| `note-quote-text-color` | `#919ab9` | Text and line of a quote |
| `note-inline-background-color` | `#232634` | Background of inline code and the text of attached files |
| `note-inline-background-color-hover` | `#232634` | Not used now |
| `note-inline-code-text-color` | `#eeaf6e` | Text of inline code. While you click it, the text and background colors swap |
| `note-code-block-background-color` | `#031e24` | Color behind a code block. The fixed background of the code covers it |
| `note-table-border-color` | `#444c56` | Borders of tables, menus and forms |
| `note-time-label-text-color` | `#b0bbb5` | Time of a note |
| `note-focus-border-color` | `#678da6` | Border of the focused note and the line for resizing panels |

### Search

| Variable | Default | Meaning |
| --- | --- | --- |
| `search-note-label-background-color` | `#ababad` | Background of the search label |
| `search-note-label-text-color` | `#282e33` | Text of the search label |
| `note-preview-space-name-color` | `#e0e0e7` | Space name of a found note |
| `note-preview-note-text-color` | `#ababad` | Text of a found note |
| `note-preview-selected-note-background-color` | `#678da6` | Background of the selected found note |

### Inputs and buttons

| Variable | Default | Meaning |
| --- | --- | --- |
| `input-border-color` | `#777783` | Border of input fields |
| `input-background-color` | `#ababad` | Background of input fields |
| `input-text-color` | `#282e33` | Text in input fields |
| `tools-button-hover` | `#282e33` | Background of icon buttons under the mouse |
| `button-cancel-color` | `#ababad` | **Cancel** and other secondary buttons |
| `button-ok-background-color` | `#ababad` | Background of main buttons |
| `button-ok-text-color` | `#282e33` | Text of main buttons |
| `button-ok-outline-color` | `#777783` | Outline of main buttons |
| `danger-color` | `#e78284` | Dangerous actions, such as **Purge** and **Delete**, and errors |

### Confirmation dialogs

| Variable | Default | Meaning |
| --- | --- | --- |
| `confirm-background-color` | `#3c4449` | Background of the dialog |
| `confirm-text-color` | `#e0e0e7` | Text of the dialog |
| `confirm-ok-button-background-color` | `#35c9a2` | Background of the confirm button |
| `confirm-ok-button-text-color` | `#e0e0e7` | Text of the confirm button |
| `confirm-cancel-button-background-color` | `#ababad` | Background of the cancel button |
| `confirm-cancel-button-text-color` | `#282e33` | Text of the cancel button |

### Icons and other

| Variable | Default | Meaning |
| --- | --- | --- |
| `icon-light-color` | `#ababad` | Icons on dark backgrounds |
| `icon-dark-color` | `#232634` | Icons on light backgrounds |
| `app-info-window-background-color` | `#50437f` | Not used now |
| `app-info-window-text-color` | `#dbcfbf` | Not used now |

## Tips

* Change a few colors at a time and restart the app to see the result.
* Check the text color together with its background. For example, change `note-text-color` and `note-background-color` together.
* Group colors are not a part of the theme. Set them in the [groups list](./groups.md#change-the-group-color).
