/** Facts and texts for the landing page. All designs share them, so the content is changed in one place. */

export const REPO = 'https://github.com/TheBestTvarynka/Dataans';
export const RELEASES = `${REPO}/releases/latest`;
export const VERSION = '0.4.0';

/** Shown next to the download links until the next release. */
export const releaseNote =
  'The latest release is 0.4.0. Groups, purging, note history and the side panel are already in the source code and will be in the next release.';

export const hero = {
  title: 'Small Markdown notes, grouped into spaces',
  text: 'Dataans is a desktop note-taking app that feels like a chat with yourself. Open a space, type a note, press send. Your notes stay on your computer.',
};

/** All links lead to the GitHub release page. */
export const downloads = [
  { os: 'Windows', formats: 'Installer (.exe, .msi) or a single .exe file' },
  { os: 'Linux', formats: '.deb, .rpm, AppImage or a single binary' },
  { os: 'macOS', formats: '.dmg for Apple silicon and Intel' },
];

export const sourceLinks = [
  { label: 'All source code', text: 'The whole project in one repository, MIT license.', href: REPO },
  { label: 'Desktop app', text: 'Tauri backend and Leptos interface.', href: `${REPO}/tree/main/dataans` },
  { label: 'Sync server', text: 'A small Rocket web server you can host yourself.', href: `${REPO}/tree/main/crates/web-server` },
  { label: 'Encryption', text: 'Key derivation and encryption live in one crate.', href: `${REPO}/tree/main/crates/dataans-crypto` },
];

/** The main features, the most important ones first. */
export const features = [
  { id: 'quake', title: 'One key away', text: 'Press F2 anywhere to show or hide the window. You never look for it among other windows, and you can choose another key.', href: '/manual/shortcuts/' },
  { id: 'markdown', title: 'Markdown everywhere', text: 'Headings, lists, tables, quotes, links and images. Even space names support Markdown.', href: '/manual/markdown/' },
  { id: 'code', title: 'Made for code', text: 'Code blocks have syntax highlighting and a copy button. Click inline code to copy it.', href: '/manual/markdown/' },
  { id: 'files', title: 'Files and images', text: 'Attach any file to a note, or paste an image from the clipboard right into the text.', href: '/manual/files/' },
  { id: 'search', title: 'Search', text: 'Find a note in the current space or in all spaces at once.', href: '/manual/search/' },
  { id: 'history', title: 'Note history', text: 'See every version of a note, from the first text to the last edit.', href: '/manual/note-history/' },
  { id: 'groups', title: 'Sync device groups', text: 'Choose which spaces go to which devices. Keep work notes at work and personal notes at home.', href: '/manual/groups/' },
  { id: 'encryption', title: 'End-to-end encryption', text: 'Notes and files are encrypted before they leave your computer. The sync server cannot read them.', href: '/how-it-works/encryption/' },
  { id: 'purge', title: 'Real deletion', text: 'Purge a note, a file or a space, and its content is erased from the history on your devices and on the server.', href: '/manual/deleting-and-purging/' },
];

export const motivation = {
  title: 'Why one more note-taking app?',
  text: [
    'Writing notes to yourself in a messenger is very convenient. You open the chat, type a few lines and send them. No folders, no documents, no titles.',
    'But a messenger is not made for notes. Dataans keeps the good part, small messages grouped into chats, and adds what is missing: real Markdown, code, files, search and privacy.',
  ],
  points: [
    { title: 'A desktop app', text: 'A browser tab with notes is easy to lose among dozens of others. A separate app is not.' },
    { title: 'Always at hand', text: 'The window appears when you press a key and hides when you press it again.' },
    { title: 'Local first', text: 'Everything works without the internet and without an account. Sync is optional.' },
  ],
};

/** Facts about the code. */
export const code = {
  title: 'Rust from top to bottom',
  text: 'The app, its interface, the sync server and the cryptography are all written in Rust. The code is open under the MIT license.',
  stack: [
    { name: 'Tauri', role: 'Desktop app' },
    { name: 'Leptos', role: 'User interface' },
    { name: 'SQLite', role: 'Local storage' },
    { name: 'Rocket', role: 'Sync server' },
    { name: 'PostgreSQL', role: 'Server storage' },
    { name: 'AES-256-GCM', role: 'Encryption' },
  ],
};
