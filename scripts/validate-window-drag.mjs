// After npm run build and cargo build --workspace, run with Node.js 22+ on Windows.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';

const scratch = resolve('.local');
const folder = await mkdtemp(join(scratch, 'drag-devtools-'));
const port = await new Promise((done, reject) => {
  const server = createServer();
  server.once('error', reject);
  server.listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});
const env = {
  ...process.env,
  GAME_LAUNCHER_DATA_DIR: folder,
  WEBVIEW2_USER_DATA_FOLDER: join(folder, 'webview'),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=' + port
};
const cli = resolve('target/debug/game-launcher.exe');
assert.equal(spawnSync(cli, ['drive', 'configure'], { env, windowsHide: true }).status, 0);
for (const title of ['First Fixture', 'Second Fixture']) {
  assert.equal(spawnSync(cli, ['add', title, join(folder, 'fixture.exe')], { env, windowsHide: true }).status, 0);
}
const app = spawn(resolve('target/debug/game-launcher-desktop.exe'), { env, windowsHide: true });
let ws;
const closed = new Promise(done => app.once('close', done));
try {
  let target;
  for (let i = 0; !target && i < 100; i++) {
    const options = await fetch('http://127.0.0.1:' + port + '/json/list').then(r => r.json()).catch(() => []);
    target = options.find(t => t.type === 'page');
    if (!target) await wait(50);
  }
  assert(target, 'Could not connect to the launcher WebView');
  ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, reject) => {
    ws.addEventListener('open', done, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  let seq = 0;
  const requests = new Map();
  ws.addEventListener('message', ({ data }) => {
    const msg = JSON.parse(data);
    const request = requests.get(msg.id);
    if (request) {
      requests.delete(msg.id);
      if (msg.error) request.reject(new Error(msg.error.message));
      else request.resolve(msg.result);
    }
  });
  const cdp = (method, params = {}) => new Promise((done, reject) => {
    const id = ++seq;
    requests.set(id, { resolve: done, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression => {
    const { result, exceptionDetails } = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (exceptionDetails) throw new Error(result.description ?? exceptionDetails.text);
    return result.value;
  };
  const ready = 'Boolean(window.__TAURI__ && document.querySelector("#library button") && !document.querySelector("dialog:modal"))';
  for (let i = 0; i < 100 && !(await evaluate(ready)); i++) await wait(50);
  assert(await evaluate(ready), 'Game library did not load');
  await evaluate('window.dragDown = []; window.dragErrors = []; document.addEventListener("mousedown", event => dragDown.push(event), true); window.addEventListener("unhandledrejection", event => dragErrors.push(String(event.reason)));');
  const points = await evaluate(`(() => {
    function relative(selector, x, y) {
      const rect = document.querySelector(selector).getBoundingClientRect();
      return [Math.round(rect.left + rect.width * x), Math.round(rect.top + rect.height * y)];
    }
    return {
      toolbar: relative('.toolbar', .5, .5),
      title: relative('.toolbar h1', .5, .5),
      strip: [Math.round(innerWidth / 2), 12],
      gutter: [12, 160],
      libraryGap: relative('#library', .85, .5),
      belowContent: [Math.round(innerWidth / 2), Math.round(document.querySelector('main').getBoundingClientRect().bottom - 12)],
      toolbarGap: (() => {
        const menu = document.querySelector('#toolbar-more').getBoundingClientRect();
        const addGame = document.querySelector('#add-game-host').getBoundingClientRect();
        return [Math.floor((menu.right + addGame.left) / 2), Math.round((menu.top + menu.bottom) / 2)];
      })(),
      details: relative('#game-added', .5, .5),
      more: relative('#toolbar-more', .5, .5),
      card: relative('#library .game-entry[aria-pressed="false"]', .5, .5)
    };
  })()`);
  async function press([x, y]) {
    await cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', buttons: 1, clickCount: 1 });
    await cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', buttons: 0, clickCount: 1 });
    return await evaluate('dragDown.pop()?.defaultPrevented');
  }
  for (const [region, point] of Object.entries(points)) {
    const shouldDrag = !['more', 'card', 'details'].includes(region);
    assert.equal(await press(point), shouldDrag, region);
    if (region === 'more') {
      assert(await evaluate('!document.querySelector("#toolbar-options").hidden'), 'Toolbar menu did not open');
      const search = await evaluate('(() => { const rect = document.querySelector("#search").getBoundingClientRect(); return [rect.x + rect.width / 2, rect.y + rect.height / 2]; })()');
      assert.equal(await press(search), false, 'Search field');
      assert(await evaluate('document.activeElement.id === "search"'), 'Search did not receive focus');
    }
  }
  assert(await evaluate('document.querySelector("#library .game-entry[aria-pressed=true]")?.contains(document.elementFromPoint(' + points.card.join(',') + '))'), 'Game card was not selected');
  await wait(150);
  assert.deepEqual(await evaluate('dragErrors'), []);
  console.log('Window drag regions, menu, search and game card passed.');
} finally {
  ws?.close();
  app.kill();
  await closed;
  assert.equal(dirname(resolve(folder)), scratch);
  await rm(folder, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
}
