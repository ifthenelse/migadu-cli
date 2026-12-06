// Silent on success: hook stdout becomes model context (tokens). Failures go to stderr only.
import { readFileSync, existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

// Claude Code sets CLAUDE_PROJECT_DIR (and CLAUDE_CODE_REMOTE=true in the cloud); Codex sets neither.
// shortcut: Claude Code runs this in the cloud only (drop the first line to restore locally too); Codex always
// runs it, the probe below makes it a no-op once the skills exist.
if (process.env.CLAUDE_PROJECT_DIR && process.env.CLAUDE_CODE_REMOTE !== 'true') process.exit(0);
const root = process.env.CLAUDE_PROJECT_DIR
  || spawnSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).stdout?.trim()
  || process.cwd();
try {
  const first = Object.keys(JSON.parse(readFileSync(join(root, 'skills-lock.json'), 'utf8')).skills)[0];
  // shortcut: probes only the first locked skill; do a full lock check if partial installs happen
  if (first && !existsSync(join(root, '.agents', 'skills', first))) {
    const r = spawnSync('npx', ['skills', 'install'], { cwd: root, stdio: 'ignore', shell: process.platform === 'win32' }); // shell: npx is npx.cmd on Windows
    if (r.status !== 0) throw new Error('npx skills install failed');
  }
} catch (e) {
  if (e.code === 'ENOENT') process.exit(0); // no lock file: nothing to restore
  console.error('restore-skills:', e.message);
  process.exit(1);
}
