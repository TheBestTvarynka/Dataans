import { fileURLToPath } from 'node:url';

import { satteri } from '@astrojs/markdown-satteri';
import starlight from '@astrojs/starlight';
import mermaid from 'astro-mermaid';
import { defineConfig } from 'astro/config';
import alerts from 'starlight-github-alerts';
import links from 'starlight-links-validator';
import llms from 'starlight-llms-txt';
import topics from 'starlight-sidebar-topics';

import { sections } from './src/data/nav.ts';
import { relativeLinks } from './src/plugins/relative-links.mjs';

/** The visual version of the site: a directory name in `src/designs/`. */
const design = process.env.DESIGN ?? 'studio';
const designDir = fileURLToPath(new URL(`./src/designs/${design}/`, import.meta.url));

export default defineConfig({
  site: process.env.SITE_URL ?? 'https://dataans.com',
  outDir: `./dist/${design}`,
  cacheDir: `./node_modules/.astro-${design}`,
  vite: { cacheDir: `./node_modules/.vite-${design}`, resolve: { alias: { '@design': designDir } } },
  markdown: { processor: satteri({ mdastPlugins: [relativeLinks] }) },
  integrations: [
    mermaid({ autoTheme: true, enableLog: false, mermaidConfig: { fontFamily: 'inherit', flowchart: { curve: 'basis' } } }),
    starlight({
      title: 'Dataans',
      logo: { src: './src/assets/logo.png', alt: '' },
      favicon: '/favicon.png',
      customCss: ['./src/styles/docs.css', `./src/designs/${design}/theme.css`],
      components: { Header: './src/components/DocsHeader.astro' },
      expressiveCode: { styleOverrides: { borderRadius: 'var(--radius)', codeFontFamily: 'var(--font-mono)' } },
      plugins: [
        alerts(),
        llms(),
        links(),
        topics(
          sections.map(({ label, base, groups }) => ({
            label,
            link: base,
            items: groups.map(({ label, pages }) => ({
              label,
              items: pages.map(({ label, slug }) => ({ label, slug })),
            })),
          })),
        ),
      ],
    }),
  ],
});
