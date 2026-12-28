# Overview

The `website` directory contains the Dataans website: the landing page, the product pages, the user manual and the "How it works" pages.
It is built with [Astro](https://astro.build/) and [Starlight](https://starlight.astro.build/).

## Structure

* `src/content/docs/` contains all pages in Markdown: `product/`, `manual/` and `how-it-works/`.
* `src/data/nav.ts` is the list of all pages. The header menus and the sidebar are built from it. Add every new page there.
* `src/content/docs/ai-policy.md` is the AI policy page. It is written by the maintainer, so do not edit its text.
* `src/data/landing.ts` contains the landing page texts and links.
* `src/styles/theme.css` contains the design tokens for both themes. The colors come from the application theme.
* `src/components/Landing.astro` is the landing page.
* `src/assets/app/` contains screenshots of the application.

## Writing

* Use simple sentences and clear words. Explain in detail, one idea per sentence.
* Write for the user in `manual/` and for a developer in `how-it-works/`.
* Every statement must match the source code. Update the pages in the same change that alters the behavior.
* Use exact names from the interface in bold: **Create group**.
* Link to other pages with relative links to the `.md` file: `[Groups](./groups.md)`.
* Draw diagrams with Mermaid code blocks.

## Commands

```bash
npm ci
# Development server
npm run dev
# Build the website. The build fails on broken links and missing images
npm run build
# Serve the built website on http://localhost:4331/
npm run preview
```
