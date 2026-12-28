import { satteri } from '@astrojs/markdown-satteri';
import starlight from '@astrojs/starlight';
import mermaid from 'astro-mermaid';
import { defineConfig } from 'astro/config';
import alerts from 'starlight-github-alerts';
import links from 'starlight-links-validator';
import llms from 'starlight-llms-txt';
import topics from 'starlight-sidebar-topics';

import { aiPolicy, sections } from './src/data/nav.ts';
import { relativeLinks } from './src/plugins/relative-links.mjs';

export default defineConfig({
  site: process.env.SITE_URL ?? 'https://dataans.com',
  markdown: { processor: satteri({ mdastPlugins: [relativeLinks] }) },
  integrations: [
    mermaid({ autoTheme: true, enableLog: false, mermaidConfig: { fontFamily: 'inherit', flowchart: { curve: 'basis' } } }),
    starlight({
      title: 'Dataans',
      logo: { src: './src/assets/logo.png', alt: '' },
      favicon: '/favicon.png',
      customCss: ['./src/styles/docs.css', './src/styles/theme.css'],
      components: { Header: './src/components/DocsHeader.astro' },
      expressiveCode: { styleOverrides: { borderRadius: 'var(--radius)', codeFontFamily: 'var(--font-mono)' } },
      plugins: [
        alerts(),
        llms(),
        links(),
        topics(
          [
            ...sections.map(({ label, base, groups }) => ({
              label,
              link: base,
              items: groups.map(({ label, pages }) => ({
                label,
                items: pages.map(({ label, slug }) => ({ label, slug })),
              })),
            })),
            { label: aiPolicy.label, link: aiPolicy.href },
          ],
          { exclude: [aiPolicy.href.replace(/\/$/, ''), aiPolicy.href] },
        ),
      ],
    }),
  ],
});
