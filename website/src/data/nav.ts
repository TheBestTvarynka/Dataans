/**
 * The single list of all documentation pages.
 *
 * The header menus, the sidebar and the page order are all built from it.
 * A page `slug` is its path in `src/content/docs/` without the extension.
 */
export interface NavPage { label: string; slug: string }
export interface NavGroup { label: string; pages: NavPage[] }
export interface NavSection { label: string; base: string; summary: string; groups: NavGroup[] }

export const sections: NavSection[] = [
  {
    label: 'Product',
    base: '/product/',
    summary: 'What Dataans can do and why it exists.',
    groups: [
      {
        label: 'Product',
        pages: [
          { label: 'Overview', slug: 'product' },
          { label: 'All features', slug: 'product/features' },
          { label: 'Motivation', slug: 'product/motivation' },
          { label: 'Philosophy', slug: 'product/philosophy' },
          { label: 'Download', slug: 'product/download' },
        ],
      },
    ],
  },
  {
    label: 'User manual',
    base: '/manual/',
    summary: 'How to use every feature, step by step.',
    groups: [
      {
        label: 'Start here',
        pages: [
          { label: 'About this manual', slug: 'manual' },
          { label: 'Install Dataans', slug: 'manual/install' },
          { label: 'First steps', slug: 'manual/first-steps' },
        ],
      },
      {
        label: 'Spaces and notes',
        pages: [
          { label: 'Spaces', slug: 'manual/spaces' },
          { label: 'Notes', slug: 'manual/notes' },
          { label: 'Markdown in notes', slug: 'manual/markdown' },
          { label: 'Files and images', slug: 'manual/files' },
          { label: 'Search', slug: 'manual/search' },
          { label: 'Note history', slug: 'manual/note-history' },
          { label: 'Space stats panel', slug: 'manual/space-stats' },
          { label: 'Deleting and purging', slug: 'manual/deleting-and-purging' },
        ],
      },
      {
        label: 'Groups and synchronization',
        pages: [
          { label: 'Groups', slug: 'manual/groups' },
          { label: 'Synchronization', slug: 'manual/synchronization' },
          { label: 'Run your own sync server', slug: 'manual/sync-server' },
          { label: 'Migrate old data', slug: 'manual/migration' },
        ],
      },
      {
        label: 'Settings',
        pages: [
          { label: 'Configuration', slug: 'manual/configuration' },
          { label: 'Themes', slug: 'manual/themes' },
          { label: 'Keyboard shortcuts', slug: 'manual/shortcuts' },
          { label: 'Your data and backups', slug: 'manual/data-and-backups' },
          { label: 'Troubleshooting', slug: 'manual/troubleshooting' },
        ],
      },
    ],
  },
  {
    label: 'How it works',
    base: '/how-it-works/',
    summary: 'The architecture and the algorithms inside.',
    groups: [
      {
        label: 'The big picture',
        pages: [
          { label: 'Architecture', slug: 'how-it-works' },
          { label: 'Local-first approach', slug: 'how-it-works/local-first' },
          { label: 'Tech stack', slug: 'how-it-works/tech-stack' },
          { label: 'Desktop app', slug: 'how-it-works/desktop-app' },
        ],
      },
      {
        label: 'Data',
        pages: [
          { label: 'Data model', slug: 'how-it-works/data-model' },
          { label: 'Operations history', slug: 'how-it-works/operations' },
          { label: 'Purging', slug: 'how-it-works/purging' },
          { label: 'Legacy data migration', slug: 'how-it-works/migration' },
        ],
      },
      {
        label: 'Security',
        pages: [
          { label: 'Encryption', slug: 'how-it-works/encryption' },
          { label: 'Authentication', slug: 'how-it-works/authentication' },
          { label: 'What the server knows', slug: 'how-it-works/server-knowledge' },
        ],
      },
      {
        label: 'Synchronization',
        pages: [
          { label: 'Sync device groups', slug: 'how-it-works/groups' },
          { label: 'Sync algorithm', slug: 'how-it-works/sync-algorithm' },
          { label: 'Conflict resolution', slug: 'how-it-works/conflicts' },
          { label: 'File sync', slug: 'how-it-works/file-sync' },
          { label: 'Sync server', slug: 'how-it-works/sync-server' },
        ],
      },
    ],
  },
];

/** A header link to a single page outside the sections. */
export const aiPolicy = { label: 'AI policy', href: '/ai-policy/' };

/** The URL of a page. */
export const pageUrl = (slug: string) => `/${slug}/`;
