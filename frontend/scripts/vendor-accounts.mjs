#!/usr/bin/env node
// Rebuilds frontend/vendor/*.tgz: the shared accounts browser packages
// (@danteb/accounts-client and @danteb/accounts-svelte), which are not
// published to npm. Clones dantebarbieri/game-accounts at the pinned commit,
// builds it, and `pnpm pack`s the two packages; package.json depends on the
// tarballs with `file:` specifiers so CI and Docker installs stay offline and
// reproducible. To upgrade, change REV, run `node scripts/vendor-accounts.mjs`,
// then `pnpm install` and commit the tarballs with the lockfile.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = 'https://github.com/dantebarbieri/game-accounts';
const REV = 'deec45230b7fbfb795e65ac9763e92f86c17e8ed';
const PACKAGES = ['client', 'svelte'];

const vendor = join(dirname(fileURLToPath(import.meta.url)), '..', 'vendor');
const work = mkdtempSync(join(tmpdir(), 'game-accounts-'));
const shell = process.platform === 'win32';
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, stdio: 'inherit', shell });
// The pnpm the upstream workspace pins (its packageManager field).
const pnpm = (args, cwd) => run('npx', ['--yes', 'pnpm@10.32.1', ...args], cwd);

try {
	run('git', ['init', '--quiet'], work);
	run('git', ['fetch', '--quiet', '--depth', '1', REPO, REV], work);
	run('git', ['checkout', '--quiet', 'FETCH_HEAD'], work);
		pnpm(['install', '--frozen-lockfile'], work);
	pnpm(['--filter', '@danteb/accounts-client', 'build'], work);
	rmSync(vendor, { recursive: true, force: true });
	mkdirSync(vendor, { recursive: true });
	for (const name of PACKAGES) {
		const dir = join(work, 'packages', name);
		pnpm(['pack', '--pack-destination', vendor], dir);
	}
	for (const file of readdirSync(vendor)) {
		console.log(`vendored ${file}`);
	}
} finally {
	rmSync(work, { recursive: true, force: true });
}
