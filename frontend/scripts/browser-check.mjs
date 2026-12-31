// Drives the production build in a real browser, behind a proxy that serves it at /stratego/ with
// the prefix removed, as games.danteb.com does. Beside it are a stand-in portal at / and another
// game at /skyjo/, to show that this game leaves them alone. Needs `pnpm build`, a server
// (`cargo build -p field-tactics-server`) and a browser (`pnpm exec playwright install chromium`).
//
//   pnpm check:browser [--browser webkit] [--server path/to/field-tactics-server]
//                      [--frontend http://127.0.0.1:8090]
//
// `--frontend` tests a running frontend container's nginx instead of serving build/ from here. Its
// /api/ is not used: that always goes to the server started here.
import { spawn } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import * as playwright from 'playwright';

const root = fileURLToPath(new URL('../../', import.meta.url));
const build = join(root, 'frontend/build');
const BASE = '/stratego';
const { values: options } = parseArgs({
	options: {
		browser: { type: 'string', default: 'chromium' },
		server: { type: 'string', default: join(root, 'target/debug/field-tactics-server') },
		frontend: { type: 'string' }
	}
});
for (const [path, fix] of [
	[join(build, 'index.html'), 'pnpm build'],
	[options.server, 'cargo build -p field-tactics-server']
]) {
	if (!existsSync(path)) {
		console.error(`${path} is missing; run: ${fix}`);
		process.exit(1);
	}
}

const TYPES = {
	'.css': 'text/css',
	'.html': 'text/html',
	'.js': 'text/javascript',
	'.json': 'application/json',
	'.png': 'image/png',
	'.svg': 'image/svg+xml',
	'.wasm': 'application/wasm',
	'.webmanifest': 'application/manifest+json'
};
const policy = /Content-Security-Policy "([^"]+)"/.exec(readFileSync(join(root, 'docker/nginx.conf'), 'utf8'))[1];

const freePort = () =>
	new Promise((resolve) => {
		const probe = net.createServer().listen(0, '127.0.0.1', () => {
			const { port } = probe.address();
			probe.close(() => resolve(port));
		});
	});

/** What docker/nginx.conf does for files: the file, 404 for a missing build asset, else the app shell. */
function serveFile(path, response) {
	const file = join(build, normalize(decodeURIComponent(path)));
	const found = file.startsWith(build) && existsSync(file) && statSync(file).isFile();
	if (!found && path.startsWith('/_app/')) return response.writeHead(404).end();
	const served = found ? file : join(build, 'index.html');
	response.writeHead(200, { 'content-type': TYPES[extname(served)] ?? 'application/octet-stream', 'content-security-policy': policy });
	response.end(readFileSync(served));
}

/** The accounts service beside the game: who is signed in, and what it was asked. */
function fakeAccounts() {
	const accounts = { account: null, down: false, gamesDown: false, refuseGame: false, room: null, sessions: [] };
	accounts.handle = async (path, request, response) => {
		const json = (body, status = 200) => response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body));
		if (accounts.down) return response.writeHead(502, { 'content-type': 'text/html' }).end('<h1>Bad gateway</h1>');
		if (path === '/login') return response.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Sign in</title>');
		const action = /^\/v1\/session\/(ensure|guest|logout)$/.exec(path)?.[1];
		if (action && request.method === 'POST') {
			let body = '';
			for await (const chunk of request) body += chunk;
			const { game, scope } = JSON.parse(body);
			accounts.sessions.push({ action, game, scope });
			if (action === 'guest') accounts.account ??= { id: randomUUID(), name: 'Guest-7Q2K', kind: 'guest', flag: null };
			if (action === 'logout') accounts.account = null;
			if (!accounts.account) return json({ account: null });
			if (accounts.refuseGame && scope === 'game') return json({ error: 'unavailable' }, 503);
			return json({ access_token: `${scope}-jwt`, expires_at: Math.floor(Date.now() / 1000) + 600, account: accounts.account });
		}
		if (request.headers.authorization !== 'Bearer accounts-jwt') return json({ error: 'unauthorized' }, 401);
		if (path === '/v1/me/games') return accounts.gamesDown ? json({ error: 'unavailable' }, 502) : json([]);
		if (path === '/v1/matchmaking/state') return json({ status: 'idle' });
		if (path === '/v1/events') return response.writeHead(200, { 'content-type': 'text/event-stream' }).write(': hello\n\n');
		json({ error: 'not_found' }, 404);
	};
	return accounts;
}

/** The shared host. With `accounts`, the game is told that players may sign in. */
async function startHost(api, accounts = null) {
	const host = { down: false, requests: [] };
	const page = (title) => `<!doctype html><title>${title}</title><h1>${title}</h1>`;
	const forward = (target, path, request, response) => {
		const { hostname, port } = new URL(target);
		const upstream = http.request({ hostname, port, path, method: request.method, headers: request.headers }, (answer) => {
			response.writeHead(answer.statusCode, answer.headers);
			answer.pipe(response);
		});
		upstream.on('error', () => response.writeHead(502).end());
		request.pipe(upstream);
	};
	const server = http.createServer(async (request, response) => {
		const { pathname, search } = new URL(request.url, 'http://host.invalid');
		host.requests.push(pathname);
		const html = (body) => response.writeHead(200, { 'content-type': 'text/html' }).end(body);
		if (pathname === '/') return html(page('Portal'));
		if (pathname === '/skyjo/') return html(page('Skyjo'));
		if (pathname === BASE) return response.writeHead(302, { location: `${BASE}/` }).end();
		if (accounts && pathname.startsWith('/accounts/')) return accounts.handle(pathname.slice('/accounts'.length), request, response);
		if (!pathname.startsWith(`${BASE}/`)) return response.writeHead(404).end();
		if (host.down) return request.socket.destroy();
		const path = pathname.slice(BASE.length);
		if (accounts && path === '/api/meta') {
			const meta = await (await fetch(`${api}/api/meta`)).json();
			// The page must find accounts by its own address, not by this one.
			const named = { ...meta, accounts: { public_url: 'https://accounts.invalid' } };
			return response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(named));
		}
		if (accounts && path === '/api/me/rooms') {
			const signedIn = request.headers.authorization === 'Bearer game-jwt' && accounts.room;
			const rooms = signedIn ? [{ seat: 'south', room: await (await fetch(`${api}/api/rooms/${accounts.room}`)).json() }] : [];
			return response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ rooms }));
		}
		if (path.startsWith('/api/')) return forward(api, path + search, request, response);
		if (options.frontend) return forward(options.frontend, path + search, request, response);
		serveFile(path, response);
	});
	server.on('upgrade', (request, socket, head) => {
		host.requests.push(request.url.split('?')[0]);
		if (host.down || !request.url.startsWith(`${BASE}/api/`)) return socket.destroy();
		if (accounts && !request.url.includes('?token=')) {
			// An account's seat: a server with accounts opens the socket and waits for a sign-in.
			const key = createHash('sha1').update(`${request.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`);
			socket.on('error', () => {});
			socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key.digest('base64')}\r\n\r\n`);
			return;
		}
		const { hostname, port } = new URL(api);
		const upstream = net.connect(port, hostname, () => {
			const headers = request.rawHeaders.map((part, i) => (i % 2 ? `${part}\r\n` : `${part}: `)).join('');
			upstream.write(`GET ${request.url.slice(BASE.length)} HTTP/1.1\r\n${headers}\r\n`);
			upstream.write(head);
			socket.pipe(upstream).pipe(socket);
		});
		upstream.on('error', () => socket.destroy());
		socket.on('error', () => upstream.destroy());
	});
	await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
	host.origin = `http://localhost:${server.address().port}`;
	host.site = host.origin + BASE;
	host.close = () => {
		server.close();
		server.closeAllConnections();
	};
	return host;
}

let failed = 0;
function check(ok, what, detail = '') {
	if (!ok) failed += 1;
	console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${!ok && detail ? `: ${detail}` : ''}`);
}

const button = (page, name) => page.getByRole('button', { name, exact: true });
const inviteLink = (page) => page.getByLabel('Invitation link', { exact: true });
const nameBox = (page) => page.getByLabel('Your name', { exact: true });
const pathsOf = (page) => page.$$eval('a[href]', (links) => links.filter((link) => link.origin === location.origin).map((link) => link.pathname));
const inside = (path) => path === '/' || path.startsWith(`${BASE}/`);

async function resign(page) {
	await button(page, 'Resign').first().click();
	await page.getByRole('dialog').getByRole('button', { name: 'Resign' }).click();
}

/** Starts a game against the computer and moves until the bot has answered. False if no move was found. */
async function playAMove(page) {
	await button(page, 'Start game').click();
	await button(page, 'Ready').click();
	await button(page, 'Resign').first().waitFor();
	await page.locator('[role=group][tabindex="0"]').first().focus();
	const press = async (key, times = 1) => {
		for (let i = 0; i < times; i++) await page.keyboard.press(key);
	};
	const myMove = () => page.getByText('Your move', { exact: true }).first().isVisible();
	// The army is dealt at random, so try each column of the front rows.
	for (let row = 2; row < 5; row++) {
		for (let col = 0; col < 6; col++) {
			await press('Escape');
			await press('ArrowDown', 8);
			await press('ArrowLeft', 6);
			await press('ArrowRight', col);
			await press('ArrowUp', row);
			await press('Enter');
			await press('ArrowUp');
			await press('Enter');
			await page.waitForTimeout(150);
			if (await myMove()) continue;
			await page.waitForFunction(() => /Your move|Game over/.test(document.body.innerText));
			return true;
		}
	}
	return false;
}

async function checkSite(browser, host) {
	const { origin, site } = host;
	const errors = [];
	const open = async (context) => {
		const page = await context.newPage();
		page.on('pageerror', (error) => errors.push(String(error)));
		page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
		return page;
	};
	const first = await browser.newContext();
	const ann = await open(first);

	// What other games, and an older build of this one, left in the browser.
	await ann.goto(`${origin}/`);
	await ann.evaluate(async () => {
		await (await caches.open('skyjo-1')).put('/skyjo/x', new Response('kept'));
		await caches.open('stratego-old');
		localStorage.setItem('local-history:other', 'kept');
	});

	await ann.goto(site);
	await ann.locator('a.all-games').waitFor();
	check(ann.url() === `${site}/`, 'home opens', ann.url());
	check((await ann.locator('a.all-games').getAttribute('href')) === '/', '"All games" leads to the portal');
	check((await pathsOf(ann)).every(inside), 'home links stay inside the game');

	await ann.evaluate(() => navigator.serviceWorker.ready);
	await ann.waitForFunction(async () => navigator.serviceWorker.controller && !(await caches.keys()).includes('stratego-old'));
	const worker = await ann.evaluate(async () => ({
		scopes: (await navigator.serviceWorker.getRegistrations()).map((registration) => registration.scope),
		caches: await caches.keys()
	}));
	check(worker.scopes.join() === `${site}/`, 'the worker is scoped to the game', worker.scopes.join());
	check(worker.caches.includes('skyjo-1'), "the worker keeps another game's cache", worker.caches.join());

	await ann.locator(`a[href="${BASE}/play"]`).click();
	await ann.waitForURL(`${site}/play`);
	check((await ann.locator('a.all-games').count()) === 0, '"All games" is hidden where it could end a local game');
	check(await playAMove(ann), 'local game: the computer answers a move');
	await resign(ann);
	await button(ann, 'Step through the game').click();
	await ann.waitForURL(`${site}/replay?from=device`);
	await ann.reload();
	await button(ann, 'Hints').waitFor();
	check(true, 'replay from this device, refreshed');

	await ann.goto(`${site}/online`);
	await nameBox(ann).fill('Ann');
	await button(ann, 'Create room').click();
	const invite = await inviteLink(ann).inputValue();
	const code = invite.slice(-5);
	check(invite === `${site}/online?code=${code}`, 'invite link', invite);
	const bo = await open(await browser.newContext());
	await bo.goto(invite);
	await nameBox(bo).fill('Bo');
	await button(bo, 'Join room').click();
	for (const page of [ann, bo]) await button(page, 'Ready').click();
	for (const page of [ann, bo]) await button(page, 'Resign').first().waitFor();
	await bo.reload();
	await button(bo, 'Resign').first().waitFor();
	check(true, 'online game over a WebSocket, rejoined after a refresh');
	await resign(ann);
	await button(bo, 'Step through the game').click();
	await bo.waitForURL(/\/stratego\/replay\/[0-9a-f]{32}$/);

	const cy = await open(await browser.newContext());
	await cy.goto(bo.url());
	await button(cy, 'Hints').waitFor();
	check(true, 'replay link in a fresh browser');
	const linked = bo.url().replace(/(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
	for (const address of [linked, linked.replace('/replay/', '/replay?ref=')]) {
		await cy.goto(address);
		const opened = await button(cy, 'Hints').waitFor({ timeout: 10_000 }).then(() => true, () => false);
		check(opened, 'replay link as accounts history writes it', address);
	}
	await cy.goto(`${site}/rooms/${code}`);
	await cy.waitForURL(`${site}/online?code=${code}`);
	check(true, '/rooms/{code} leads to the room');

	const party = `${site}/party/${randomUUID()}`;
	await cy.goto(`${party}?game=stratego#name=Cy`);
	await cy.waitForURL(/\/stratego\/online\?code=/);
	const shared = await inviteLink(cy).inputValue();
	check(shared === party, 'party link is passed on', shared);
	const di = await open(await browser.newContext());
	await di.goto(`${shared}#name=Di`);
	await button(di, 'Ready').waitFor();
	await cy.waitForFunction(() => document.body.innerText.includes('Di'));
	check(true, 'party link seats both players');

	for (const path of ['/rules', '/themes', '/themes/variants', '/themes/models', '/replay']) {
		await di.goto(site + path);
		await di.locator('h1').first().waitFor();
		check((await pathsOf(di)).every(inside), `${path} opens directly`);
	}

	const keys = await ann.evaluate(() => Object.keys(localStorage));
	check(keys.includes('local-history:other'), "another game's storage is kept");
	const foreign = keys.filter((key) => key !== 'local-history:other' && !key.startsWith('stratego.'));
	check(foreign.length === 0, 'storage names start with the game', foreign.join());

	for (const path of ['/', '/skyjo/']) {
		await ann.goto(origin + path);
		check(await ann.evaluate(() => navigator.serviceWorker.controller === null), `the worker does not control ${path}`);
	}

	check(errors.length === 0, 'no page errors', errors.join(' | '));
	await ann.goto(`${site}/`);
	await ann.waitForFunction(() => navigator.serviceWorker.controller);
	host.down = true;
	await ann.reload();
	await ann.locator(`a[href="${BASE}/play"]`).waitFor();
	check(true, 'offline: home reloads');
	await ann.goto(party);
	await ann.getByRole('heading', { name: 'Join the game' }).waitFor();
	check(true, 'offline: a deep link gets the app');
	await ann.goto(`${site}/play`);
	check(await playAMove(ann), 'offline: the computer answers a move');
	host.down = false;

	const stray = host.requests.filter((path) => !inside(path) && !['/skyjo/', BASE, '/favicon.ico'].includes(path));
	check(stray.length === 0, 'nothing was requested outside the game', [...new Set(stray)].join());
}

/**
 * An anonymous player whose opponent had an account: the server keeps the replay to itself and so
 * does not send its id, which is all that is imitated here.
 */
async function checkPrivateReplay(browser, host) {
	const { site } = host;
	for (const storage of [true, false]) {
		const pages = [];
		for (const name of ['Ann', 'Bo']) {
			const page = await (await browser.newContext()).newPage();
			await page.routeWebSocket(/\/ws\?token=/, (socket) => {
				const server = socket.connectToServer();
				server.onMessage((message) => socket.send(JSON.stringify({ ...JSON.parse(message), local_ref: undefined })));
			});
			if (!storage) {
				await page.addInitScript(() => {
					const { setItem } = Storage.prototype;
					Storage.prototype.setItem = function (key, value) {
						if (key === 'stratego.replay.last') throw new DOMException('full', 'QuotaExceededError');
						setItem.call(this, key, value);
					};
				});
			}
			await page.goto(pages.length ? await inviteLink(pages[0]).inputValue() : `${site}/online`);
			await nameBox(page).fill(name);
			await button(page, pages.length ? 'Join room' : 'Create room').click();
			await button(page, 'Ready').waitFor();
			pages.push(page);
		}
		const [ann, bo] = pages;
		for (const page of pages) await button(page, 'Ready').click();
		for (const page of pages) await button(page, 'Resign').first().waitFor();
		await resign(ann);
		await button(bo, 'Review the board').waitFor();
		const step = button(bo, 'Step through the game');
		if (storage) {
			await step.click();
			await bo.waitForURL(`${site}/replay?from=device`);
			await button(bo, 'Hints').waitFor();
			check(true, "private replay: the device's copy opens");
		} else {
			check((await step.count()) === 0, 'private replay: not offered without a copy');
		}
	}
}

/** A server with accounts: signed out, signed in, a guest, an ended session, and accounts out of reach. */
async function checkAccounts(browser, host, accounts) {
	const { origin, site } = host;
	const context = await browser.newContext();
	const page = await context.newPage();
	const errors = [];
	page.on('pageerror', (error) => errors.push(String(error)));
	page.on('console', (message) => /Content.Security.Policy/i.test(message.text()) && errors.push(message.text()));
	/** The `Authorization` of each request for a seat. */
	const seats = [];
	page.on('request', (request) => {
		if (request.method() === 'POST' && request.url().startsWith(`${site}/api/`)) seats.push(request.headers().authorization ?? null);
	});
	const guests = () => accounts.sessions.filter(({ action }) => action === 'guest').length;
	const bar = page.locator('accounts-header');
	const signIn = page.getByRole('main').getByRole('link', { name: 'Sign in' });
	const kept = () => page.evaluate(() => localStorage.getItem('stratego.online.room'));
	const lobby = async () => {
		await page.evaluate(() => localStorage.removeItem('stratego.online.room'));
		await page.goto(`${site}/online`);
	};
	/** Creates a room and gives its code and the sign-in that was sent. */
	const createRoom = async () => {
		seats.length = 0;
		await button(page, 'Create room').click();
		return { code: (await inviteLink(page).inputValue()).slice(-5), sent: seats.join() };
	};
	/** What the sign-in page does when it is done, in another tab. */
	const signInElsewhere = async (account) => {
		accounts.account = account;
		const tab = await context.newPage();
		await tab.goto(`${origin}/accounts/login`);
		await tab.evaluate(() => new BroadcastChannel('accounts-session-invalidated').postMessage({ type: 'clear' }));
		await tab.waitForTimeout(200);
		await tab.close();
	};

	for (const path of ['/', '/play', '/rules', '/replay', '/online']) {
		await page.goto(site + path);
		await bar.getByText('Not signed in').waitFor();
	}
	check(accounts.account === null && guests() === 0, 'signed out: opening the game makes no guest');
	const asked = accounts.sessions.every(({ action, game, scope }) => action === 'ensure' && game === 'stratego' && scope === 'accounts');
	check(asked, 'signed out: it only asks who is signed in', JSON.stringify(accounts.sessions));
	const target = new URL(await signIn.getAttribute('href'));
	check(
		target.href.startsWith(`${origin}/accounts/login?`) && target.searchParams.get('return_to') === '/stratego/online',
		'signed out: the lobby\'s "Sign in" comes back to the lobby',
		target.href
	);
	await page.goto(`${site}/`);
	await bar.getByText('Not signed in').waitFor();
	await page.locator(`a[href="${BASE}/online"]`).first().click();
	await page.waitForURL(`${site}/online`);
	await bar.getByRole('link', { name: 'Sign in' }).click();
	await page.waitForURL(`${origin}/accounts/login?**`);
	const returnTo = new URL(page.url()).searchParams.get('return_to');
	check(returnTo === '/stratego/online', 'signed out: the header\'s "Sign in" comes back to the page it was used on', returnTo);
	await page.goto(`${site}/online`);
	await nameBox(page).fill('Ann');
	const { code, sent } = await createRoom();
	check(seats.length === 1 && sent === '', 'signed out: a room is created by name, without a token', sent);
	const friend = await (await browser.newContext()).newPage();
	await friend.goto(`${site}/online?code=${code}`);
	await nameBox(friend).fill('Bo');
	await button(friend, 'Join room').click();
	await button(friend, 'Ready').waitFor();
	check(true, 'signed out: a friend joins by name');
	const invited = await (await browser.newContext()).newPage();
	await invited.goto(`${site}/party/${randomUUID()}#name=Cy`);
	await button(invited, 'Ready').waitFor();
	check(guests() === 0, 'signed out: a party link seats a player without making a guest');

	const seat = JSON.stringify({ code, token: '', role: 'south', name: 'Ann', account: true });
	await page.evaluate((value) => localStorage.setItem('stratego.online.room', value), seat);
	await page.goto(`${site}/online`);
	await page.getByRole('alert').getByText(/Sign in to get back to your seat/).waitFor();
	check((await signIn.count()) === 1 && (await kept()) === seat, "signed out: an account's seat asks for a sign-in and is kept");
	await button(page, 'Back to the lobby').click();
	await page.getByText('It is kept for your account.').waitFor();
	check((await kept()) === seat, 'signed out: the seat is still kept in the lobby');

	await button(page, 'Rejoin').click();
	await page.getByRole('alert').getByText(/Sign in to get back to your seat/).waitFor();
	const hello = page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framesent'));
	const annie = { id: randomUUID(), name: 'Annie', kind: 'full', flag: null };
	await signInElsewhere(annie);
	const { payload } = await hello;
	check(payload === JSON.stringify({ type: 'Hello', token: 'game-jwt' }), 'signing in: the page goes back to its seat by itself', String(payload));
	check((await kept()) === seat, 'signing in: the seat is still kept');

	await lobby();
	await bar.getByText('Saved account').waitFor();
	await nameBox(page).waitFor({ state: 'detached' });
	check((await createRoom()).sent === 'Bearer game-jwt', 'signed in: the room is created with the account', seats.join());

	// A turn alert, and the games list, open /rooms/{code}.
	accounts.room = code;
	await page.evaluate(() => localStorage.removeItem('stratego.online.room'));
	seats.length = 0;
	const back = page.waitForEvent('websocket').then(async (socket) => [socket.url(), (await socket.waitForEvent('framesent')).payload]);
	await page.goto(`${site}/rooms/${code}`);
	const [address, first] = await back;
	check(
		address.endsWith(`${BASE}/api/rooms/${code}/ws`) && first === JSON.stringify({ type: 'Hello', token: 'game-jwt' }) && seats.length === 0,
		"signed in: a room's address goes back to the account's own seat",
		`${address} ${first}`
	);
	await button(page, 'Cancel').click();
	await button(page, 'Create room').waitFor();
	await page.waitForTimeout(500);
	check((await button(page, 'Create room').count()) === 1, 'signed in: leaving that room stays in the lobby');

	accounts.account = null;
	await page.evaluate(() => localStorage.removeItem('stratego.online.room'));
	await page.goto(`${site}/rooms/${code}`);
	await nameBox(page).waitFor();
	await signInElsewhere(annie);
	await page.waitForFunction((value) => localStorage.getItem('stratego.online.room')?.includes(value), code);
	check(seats.length === 0, "signed out: a room's address goes back to the seat after signing in");

	const other = JSON.stringify({ code: 'ZZZZZ', token: 'x', role: 'south', name: 'Ann' });
	await page.evaluate((value) => localStorage.setItem('stratego.online.room', value), other);
	await page.goto(`${site}/rooms/${code}`);
	await page.getByText(code).first().waitFor();
	await page.waitForTimeout(500);
	check((await kept()) === other, 'signed in: a seat without an account in another room is not lost');
	accounts.room = null;

	accounts.refuseGame = true;
	const replay = `${BASE}/api/replays/${'ab'.repeat(16)}`;
	await page.goto(`${site}/replay/${'ab'.repeat(16)}`);
	await page.waitForTimeout(2000);
	const tries = host.requests.filter((path) => path === replay).length;
	check(tries <= 2, 'no game token: a private replay is not asked for over and over', `${tries} requests`);
	accounts.refuseGame = false;

	await lobby();
	await bar.getByText('Saved account').waitFor();
	await nameBox(page).waitFor({ state: 'detached' });
	accounts.down = true;
	await page.evaluate(() => dispatchEvent(new Event('focus')));
	await bar.getByText(/Accounts is unavailable/).waitFor();
	check((await bar.getByText('Annie').isVisible()) && (await nameBox(page).count()) === 0, 'accounts out of reach: a signed-in player stays that player');
	accounts.down = false;
	await bar.getByText(/Accounts is unavailable/).waitFor({ state: 'detached' });
	check(true, 'accounts back: the header recovers by itself');
	accounts.down = true;
	await page.reload();
	await bar.getByText(/Accounts is unavailable/).waitFor();
	await nameBox(page).fill('Ann');
	check((await createRoom()).sent === '', 'accounts out of reach: a new page plays by name', seats.join());
	accounts.down = false;
	await bar.getByText('Annie').waitFor();
	check(true, 'accounts back: the page finds the account by itself');

	await lobby();
	await bar.getByText('Saved account').waitFor();
	await nameBox(page).waitFor({ state: 'detached' });
	accounts.account = null;
	await page.evaluate(() => dispatchEvent(new Event('focus')));
	await bar.getByText('Not signed in').waitFor();
	await nameBox(page).waitFor();
	check(guests() === 0, 'session ended: the lobby asks for a name, and no guest is made');

	accounts.gamesDown = true;
	await bar.getByRole('button', { name: 'Continue as guest' }).click();
	await bar.getByText('Guest account').waitFor();
	await bar.getByText(/Accounts is unavailable/).waitFor();
	check((await bar.getByText(/Could not continue/).count()) === 0, 'guest: no failure is reported when only the games list fails');
	accounts.gamesDown = false;
	await nameBox(page).fill('Ann');
	check(guests() === 1 && (await createRoom()).sent === 'Bearer game-jwt', 'guest: made only by the button, and seated with the account', seats.join());
	await lobby();
	await bar.getByRole('button', { name: 'Sign out' }).click();
	await bar.getByText('Not signed in').waitFor();
	await page.reload();
	await bar.getByText('Not signed in').waitFor();
	check(guests() === 1, 'signing out: leaves the visitor signed out');

	const stored = await page.evaluate(async () => {
		const urls = [];
		for (const name of await caches.keys()) for (const request of await (await caches.open(name)).keys()) urls.push(request.url);
		return urls.filter((url) => new URL(url).pathname.startsWith('/accounts'));
	});
	check(stored.length === 0, 'the worker stores nothing from accounts', stored.join());
	const stray = host.requests.filter((path) => !inside(path) && !path.startsWith('/accounts/v1/') && !['/accounts/login', '/favicon.ico'].includes(path));
	check(stray.length === 0, 'accounts are only asked under /accounts/v1', [...new Set(stray)].join());
	check(errors.length === 0, 'accounts: no page or policy errors', errors.join(' | '));
}

const state = mkdtempSync(join(tmpdir(), 'stratego-check-'));
const port = await freePort();
const env = { PATH: process.env.PATH, FIELD_TACTICS_PORT: String(port), FIELD_TACTICS_ADMIN_PORT: '0', STATE_DIR: state, RUST_LOG: 'warn' };
const game = spawn(options.server, { env, stdio: 'inherit' });
const api = `http://127.0.0.1:${port}`;
const hosts = [];
let browser;
try {
	for (let i = 0; i < 100 && !(await fetch(`${api}/api/health`).catch(() => null))?.ok; i++) {
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	browser = await playwright[options.browser].launch();
	hosts.push(await startHost(api));
	await checkSite(browser, hosts[0]);
	await checkPrivateReplay(browser, hosts[0]);
	const accounts = fakeAccounts();
	hosts.push(await startHost(api, accounts));
	await checkAccounts(browser, hosts[1], accounts);
} catch (error) {
	check(false, 'the check ran to the end', String(error));
} finally {
	await browser?.close();
	for (const host of hosts) host.close();
	game.kill();
	rmSync(state, { recursive: true, force: true });
}
console.log(failed ? `${failed} failed` : 'browser check: ok');
process.exit(failed ? 1 : 0);
