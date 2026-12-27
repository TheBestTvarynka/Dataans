/** Builds every design from `src/designs/` into `dist/<design>/`. */
import { spawnSync } from 'node:child_process';
import { readdirSync } from 'node:fs';

const designs = readdirSync(new URL('../src/designs/', import.meta.url));
for (const design of designs) {
  console.log(`\n=== ${design} ===`);
  const { status } = spawnSync('npx', ['astro', 'build'], { stdio: 'inherit', env: { ...process.env, DESIGN: design } });
  if (status !== 0) process.exit(status ?? 1);
}
