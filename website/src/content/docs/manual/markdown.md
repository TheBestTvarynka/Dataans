---
title: Markdown in notes
description: All Markdown elements that Dataans can show, with examples.
---

Notes are written in Markdown. Dataans supports the common syntax and the GitHub additions: tables, task lists, crossed out text and automatic links.

![A note with different Markdown elements](../../../assets/app/markdown.png)

## Text

| You type | You get |
| --- | --- |
| `**bold**` | **bold** |
| `_italic_` or `*italic*` | _italic_ |
| `~~crossed out~~` | ~~crossed out~~ |
| `` `code` `` | `code` |

A single line break in the text is kept, so you do not need an empty line between lines.

## Headings

```md
# The biggest heading
## Second level
### Third level
```

There are six levels.

## Lists

```md
- first item
- second item
  - nested item

1. first step
2. second step
```

Press `Tab` to nest an item and `Shift+Tab` to move it back.

## Task lists

```md
- [ ] not done
- [x] done
```

The checkboxes only show the state. You cannot click them. To change the state, edit the note.

## Links

```md
[Dataans](https://github.com/TheBestTvarynka/Dataans)
https://example.com
```

Plain addresses become links automatically. The [space stats panel](./space-stats.md) collects all links of a space in one place.

## Quotes

```md
> A quoted line.
> One more line.
```

Press `Ctrl+Shift+Q` to turn the selected lines into a quote.

## Code

Use single backticks for code inside a sentence. **Click inline code to copy it.**

Use three backticks for a code block. Write the language after them to get syntax highlighting:

````md
```rust
fn main() {
    println!("Hello!");
}
```
````

You can use the language name or its file extension, for example `rust` or `rs`. If the app does not know the language, it shows the code without colors. To copy the whole code, move the mouse to the top right corner of the block and click the button that appears.

## Tables

```md
| Name | Price |
| --- | --- |
| Tea | 2 |
| Coffee | 3 |
```

## Images

Paste an image from the clipboard, and the app adds it to the note:

```md
![](<Personal/1b0c.../a4f2....png>)
```

The path leads to a file in the Dataans files directory. Images from the internet are not shown.

### Change the image size

Write the size between the square brackets, after the `=` sign:

| You type | Result |
| --- | --- |
| `![=200x300](path)` | 200 pixels wide and 300 pixels high |
| `![=400x](path)` | 400 pixels wide, automatic height |
| `![=x150](path)` | 150 pixels high, automatic width |
| `![=20%](path)` | 20% of the original size |

Click an image to open it in the default app. Read more in [Files and images](./files.md).

## Divider

Three dashes on a separate line draw a horizontal line:

```md
---
```

## What is not supported

These elements do not work. The app shows a technical message with the words "is not supported" in their place:

- HTML tags
- footnotes
- links and images with a reference, like `[text][name]`
- a forced line break (two spaces or a backslash at the end of a line)
