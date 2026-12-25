// The built window in Chrome, its program replaced by `program.js`:
//   node drive.mjs <dist> <answers.json> <folder of the screenshots>
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import steps from './steps.mjs';

const [dist, answers, out] = process.argv.slice(2);
const here = import.meta.dirname;
const sleep = ms => new Promise(done => setTimeout(done, ms));

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
// The rules of the real window, with the script of Trunk let in as Tauri does
const scripts = [...fs.readFileSync(path.join(dist, 'index.html'), 'utf8').matchAll(/<script[^>]*>([^]*?)<\/script>/g)].map(m => `'sha256-${createHash('sha256').update(m[1]).digest('base64')}'`);
const rules = JSON.parse(fs.readFileSync(`${here}/../../app/tauri.conf.json`)).app.security.csp.replace('script-src', `script-src ${scripts.join(' ')}`);
const server = http.createServer((request, response) => {
    const file = request.url.startsWith('/themes/') ? `${here}/../../app${request.url}` : path.join(dist, request.url === '/' ? 'index.html' : request.url.split('?')[0]);
    if (!fs.existsSync(file)) { response.writeHead(404); return response.end(); }
    response.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream', 'content-security-policy': rules });
    response.end(fs.readFileSync(file));
});
await new Promise(done => server.listen(0, '127.0.0.1', done));

// The browser of $CHROME, or the first one installed
const installed = name => process.env.PATH.split(path.delimiter).some(folder => fs.existsSync(path.join(folder, name)));
const program = process.env.CHROME || ['google-chrome', 'chromium', 'helium-browser'].find(installed);
if (!program) { console.error('Missing: google-chrome, chromium or helium-browser, or the path of another in $CHROME'); process.exit(1); }
const chrome = spawn(program,
    ['--headless=new', '--remote-debugging-port=0', '--no-first-run', `--user-data-dir=${out}/profile`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const address = await new Promise(done => {
    let said = '';
    chrome.stderr.on('data', d => { said += d; const found = said.match(/ws:\/\/\S+/); if (found) done(new URL(found[0])); });
});
const pages = await (await fetch(`http://127.0.0.1:${address.port}/json`)).json();
// An ad blocker built in the browser (Helium) reloads the page once it is ready, in the middle of the checks
for (const p of pages.filter(p => p.type === 'background_page')) await fetch(`http://127.0.0.1:${address.port}/json/close/${p.id}`);
const socket = new WebSocket(pages.find(p => p.type === 'page').webSocketDebuggerUrl);
await new Promise(done => { socket.onopen = done; });

const waiting = new Map();
const errors = [];
let last = 0;
socket.onmessage = message => {
    const { id, result, error, method, params } = JSON.parse(message.data);
    if (id) { waiting.get(id)(result ?? error); waiting.delete(id); }
    else if (method === 'Runtime.exceptionThrown') errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    else if (method === 'Runtime.consoleAPICalled' && params.type === 'error') errors.push(params.args.map(a => a.value ?? a.description).join(' '));
};
const chromeDo = (method, params = {}) => new Promise(done => { waiting.set(++last, done); socket.send(JSON.stringify({ id: last, method, params })); });

const CODES = { '.': 190, Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Delete: 46, ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, Home: 36, ' ': 32, space: 32, End: 35, PageDown: 34, PageUp: 33, F6: 117, F7: 118, F8: 119 };

const browser = {
    sleep,
    async js(expression) {
        const { result, exceptionDetails } = await chromeDo('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
        return exceptionDetails ? exceptionDetails.exception?.description : result.value;
    },
    /** A key written as a shortcut: `ctrl+shift+a`. */
    async key(shortcut) {
        const parts = shortcut.split('+');
        const key = parts.pop().replace(/^space$/, ' ');
        const modifiers = parts.reduce((all, p) => all | { alt: 1, ctrl: 2, shift: 8 }[p], 0);
        const text = key === 'Enter' ? '\r' : key.length === 1 && !(modifiers & 3) ? key : undefined;
        const event = { key, modifiers, code: key === ' ' ? 'Space' : key.length === 1 ? `Key${key.toUpperCase()}` : key, windowsVirtualKeyCode: CODES[key] ?? key.toUpperCase().charCodeAt(0) };
        await chromeDo('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...event });
        await chromeDo('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
        await sleep(20);
    },
    /** An accent waiting for its letter, then the letter that has it, as a dead key does. */
    async accent(alone, letter) {
        await chromeDo('Input.imeSetComposition', { text: alone, selectionStart: alone.length, selectionEnd: alone.length });
        await sleep(60);
        await chromeDo('Input.insertText', { text: letter });
        await sleep(60);
    },
    /** The window made of another width. */
    width: width => chromeDo('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false }),
    /** The demonstration mailbox in the place of the small one. */
    demo: () => browser.js(fs.readFileSync(`${here}/demo.js`, 'utf8')),
    async type(text) { for (const c of text) await this.key(c); },
    async click(css) {
        const place = await this.js(`(() => { const e = document.querySelector(${JSON.stringify(css)}); e?.scrollIntoViewIfNeeded(); const b = e?.getBoundingClientRect(); return b && [b.x + b.width / 2, b.y + b.height / 2] })()`);
        if (!place) throw new Error(`nothing matches ${css}`);
        for (const type of ['mousePressed', 'mouseReleased']) await chromeDo('Input.dispatchMouseEvent', { type, x: place[0], y: place[1], button: 'left', clickCount: 1 });
        await sleep(150);
    },
    /** The mouse at a place of the window. */
    async mouse(type, x, y, clickCount = 1) { await chromeDo('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount }); await sleep(30); },
    /** The right button on `css`. */
    /** The line of the menu that starts with `text`. */
    async choose(text) {
        const n = await this.js(`[...document.querySelectorAll('.menu button')].findIndex(e => e.textContent.startsWith(${JSON.stringify(text)}))`);
        await this.click(`.menu button:nth-child(${n + 1})`);
    },
    async right(css) {
        const [x, y] = await this.js(`(() => { const e = document.querySelector(${JSON.stringify(css)}); if (e.dataset.folder) e.scrollIntoView({ block: 'center' }); const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2] })()`);
        for (const type of ['mousePressed', 'mouseReleased']) await chromeDo('Input.dispatchMouseEvent', { type, x, y, button: 'right', clickCount: 1 });
        await sleep(100);
    },
    /** The mouse pressed on `from`, moved to `to`; let go unless `hold`. */
    async drag(from, to, hold = false) {
        const at = css => this.js(`(() => { const e = document.querySelector(${JSON.stringify(css)}); const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2] })()`);
        for (const css of [from, to]) await this.js(`(e => { if ('folder' in e.dataset) e.scrollIntoView({ block: 'center' }) })(document.querySelector(${JSON.stringify(css)}))`);
        const [[x, y], [toX, toY]] = [await at(from), await at(to)];
        const mouse = (type, x, y) => chromeDo('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
        await mouse('mousePressed', x, y);
        for (const part of [.1, .5, 1]) await mouse('mouseMoved', x + (toX - x) * part, y + (toY - y) * part);
        if (!hold) await mouse('mouseReleased', toX, toY);
        await sleep(100);
    },
    async shot(name) {
        await sleep(150);
        const { data } = await chromeDo('Page.captureScreenshot', { format: 'png' });
        fs.writeFileSync(`${out}/${name}.png`, Buffer.from(data, 'base64'));
    },
    /** `expression` becomes true within two seconds. */
    async check(what, expression) {
        let value;
        for (let i = 0; i < 40; i++) { value = await this.js(expression); if (value === true) { console.log(`  ok  ${what}`); return; } await sleep(50); }
        failed++;
        console.log(`FAIL  ${what}: ${JSON.stringify(value)}`);
    },
};

let failed = 0;
await chromeDo('Page.enable');
await chromeDo('Runtime.enable');
await chromeDo('Emulation.setDeviceMetricsOverride', { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
await chromeDo('Page.addScriptToEvaluateOnNewDocument', { source: `const ANSWERS = ${fs.readFileSync(answers)};\n${fs.readFileSync(`${here}/program.js`)}` });
await chromeDo('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/` });
try { await steps(browser); } catch (e) { failed++; console.log(e); }
for (const e of errors) { failed++; console.log(`FAIL  ${e.slice(0, 800)}`); }
socket.close();
chrome.kill();
process.exit(failed ? 1 : 0);
