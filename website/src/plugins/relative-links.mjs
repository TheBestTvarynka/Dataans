import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../content/docs/', import.meta.url));

/**
 * Turns relative links between Markdown files (`./groups.md#keys`) into page URLs (`/manual/groups/#keys`).
 *
 * With it, the same links work on GitHub, in an editor and on the website.
 */
export const relativeLinks = {
  name: 'relative-md-links',
  link(node, ctx) {
    const match = /^([^:#?]*)\.md(#.*)?$/.exec(node.url);
    if (!match || match[1].startsWith('/')) return;

    const file = path.resolve(path.dirname(fileURLToPath(ctx.fileURL)), match[1]);
    const slug = path.relative(root, file).replaceAll(path.sep, '/').replace(/(^|\/)index$/, '');
    ctx.setProperty(node, 'url', `/${slug}/${match[2] ?? ''}`);
  },
};
