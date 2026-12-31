#!/usr/bin/env node
// Rebuilds frontend/vendor/*.tgz: the shared accounts browser packages
// (@danteb/accounts-client and @danteb/accounts-svelte), which are not
// published to npm. Clones dantebarbieri/game-accounts at the commit the
// workspace Cargo.toml pins for the server's crates,
// builds it, and `pnpm pack`s the two packages; package.json depends on the
// tarballs with `file:` specifiers so CI and Docker installs stay offline and
// reproducible. To upgrade, change both revs there, run `pnpm vendor:accounts`,
// then `pnpm install` and commit the tarballs with the lockfile.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = 'https://github.com/dantebarbieri/game-accounts';
const cargo = readFileSync(fileURLToPath(new URL('../../Cargo.toml', import.meta.url)), 'utf8');
const [REV, ...others] = new Set(Array.from(cargo.matchAll(/game-accounts", rev = "([0-9a-f]{40})"/g), (match) => match[1]));
if (!REV || others.length) throw new Error('Cargo.toml must pin game-accounts and game-ratings to one commit');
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
