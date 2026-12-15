// After npm run build and cargo build --workspace, run with Node.js 22+ on Windows.
// Drives the real Debug launcher: switching games, a window stranded off-screen, shortcut
// conflicts with screenshots and with another program, and the layout surviving a restart.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';

const scratch = resolve('.local');
await mkdir(scratch, { recursive: true });
const folder = await mkdtemp(join(scratch, 'reference-'));
const cli = resolve('target/debug/game-launcher.exe');
const freePort = () => new Promise((done, reject) => {
  const server = createServer();
  server.once('error', reject);
  server.listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

for (const title of ['First Fixture', 'Second Fixture']) {
  assert.equal(spawnSync(cli, ['add', title, join(folder, 'fixture.exe')], { env: { ...process.env, GAME_LAUNCHER_DATA_DIR: folder } }).status, 0);
}
// A layout saved on a monitor that is no longer connected.
await writeFile(join(folder, 'reference.json'), JSON.stringify({
  rect: { x: -30000, y: -30000, width: 400, height: 500 }, opacity: 0.7, on_top: true,
  shortcut: { key: 112, ctrl: true, alt: true, shift: false }, game: null,
}));

async function connect(port, match) {
  let target;
  for (let i = 0; !target && i < 200; i++) {
    const pages = await fetch('http://127.0.0.1:' + port + '/json/list').then(r => r.json()).catch(() => []);
    target = pages.find(t => t.type === 'page' && match(t.url));
    if (!target) await wait(50);
  }
  assert(target, 'No WebView page matched');
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, reject) => {
    ws.addEventListener('open', done, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  let seq = 0;
  const requests = new Map();
  ws.addEventListener('message', ({ data }) => {
    const msg = JSON.parse(data);
    const request = requests.get(msg.id);
    if (!request) return;
    requests.delete(msg.id);
    if (msg.error) request.reject(new Error(msg.error.message));
    else request.resolve(msg.result);
  });
  const cdp = (method, params = {}) => new Promise((done, reject) => {
    const id = ++seq;
    requests.set(id, { resolve: done, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression => {
    const { result, exceptionDetails } = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (exceptionDetails) throw new Error(result?.description ?? exceptionDetails.text);
    return result.value;
  };
  const until = async (expression, message) => {
    for (let i = 0; i < 100; i++) {
      if (await evaluate(expression).catch(() => false)) return;
      await wait(50);
    }
    assert.fail(message);
  };
  return { ws, evaluate, until };
}

const invoke = (command, args) => `window.__TAURI__.core.invoke(${JSON.stringify(command)}, ${JSON.stringify(args ?? {})})`;
const failure = (command, args) => `${invoke(command, args)}.then(() => "", e => String(e))`;

async function launch(run) {
  const port = await freePort();
  const app = spawn(resolve('target/debug/game-launcher-desktop.exe'), {
    env: {
      ...process.env,
      GAME_LAUNCHER_DATA_DIR: folder,
      WEBVIEW2_USER_DATA_FOLDER: join(folder, 'webview'),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=' + port,
    },
  });
  const closed = new Promise(done => app.once('close', done));
  const pages = [];
  try {
    const main = await connect(port, url => url.endsWith('index.html') || url.endsWith('localhost/'));
    pages.push(main);
    await main.until('Boolean(window.__TAURI__ && document.querySelector("#library button"))', 'Library did not load');
    await run(main, async () => {
      const page = await connect(port, url => url.includes('reference.html'));
      pages.push(page);
      return page;
    }, closed);
  } finally {
    for (const page of pages) page.ws.close();
    app.kill();
    await closed;
  }
}

let saved;
try {
  await launch(async (main, reference) => {
    const { entries } = await main.evaluate(invoke('games', { archived: false }));
    const id = title => entries.find(g => g.title === title).id;
    const [first, second] = [id('First Fixture'), id('Second Fixture')];
    for (const [game, content] of [[first, 'give gold 100'], [second, 'god mode on']]) {
      await main.evaluate(invoke('change_cheat', { change: {
        kind: 'new_text', game, name: '秘籍 ' + game,
        entries: [{ category: '常用', name: '命令', content, usage: '按 ~ 打开控制台' }],
      } }));
    }

    await main.evaluate(invoke('reference_open', { game: first }));
    const window = await reference();
    await window.until('document.body.innerText.includes("give gold 100")', 'First game cheats not shown');
    assert(!(await window.evaluate('document.body.innerText.includes("god mode on")')), 'Second game leaked into the first');
    assert(await window.evaluate('document.body.innerText.includes("Ctrl+Alt+F1")'));
    assert(await window.evaluate('document.body.innerText.includes("不注入游戏")'));
    const state = await window.evaluate(invoke('reference_state'));
    assert.equal(state.hotkey_error, null, 'The default toggle key was not registered');

    // Recovered onto a connected monitor instead of staying at -30000.
    const onScreen = `(() => {
      const r = devicePixelRatio;
      return screenX >= screen.availLeft - 8 && screenY >= screen.availTop - 8 &&
        screenX < screen.availLeft + screen.availWidth && screenY < screen.availTop + screen.availHeight;
    })()`;
    assert(await window.evaluate(onScreen), 'Window was left off-screen');

    // Switching games replaces the content entirely.
    await main.evaluate(invoke('reference_open', { game: second }));
    await window.until('document.body.innerText.includes("god mode on")', 'Second game cheats not shown');
    assert(!(await window.evaluate('document.body.innerText.includes("give gold 100")')), 'First game leaked into the second');

    // Conflicts are refused and the old key keeps working.
    const screenshot = await window.evaluate(failure('reference_configure', {
      opacity: 0.7, onTop: true, shortcut: { key: 123, ctrl: false, alt: false, shift: false },
    }));
    assert.match(screenshot, /截图/);
    const holder = spawn('powershell.exe', ['-NoProfile', '-Command',
      "Add-Type -Namespace W -Name H -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool RegisterHotKey(IntPtr h, int id, uint m, uint vk);';" +
      "if (-not [W.H]::RegisterHotKey([IntPtr]::Zero, 7, 0x4003, 0x71)) { exit 2 }; 'held'; Start-Sleep 30"]);
    try {
      await new Promise((done, reject) => {
        holder.stdout.on('data', data => { if (String(data).includes('held')) done(); });
        holder.once('exit', code => reject(new Error('Hotkey holder exited ' + code)));
      });
      const taken = await window.evaluate(failure('reference_configure', {
        opacity: 0.7, onTop: true, shortcut: { key: 113, ctrl: true, alt: true, shift: false },
      }));
      assert.match(taken, /Ctrl\+Alt\+F2 已被其他程序占用/);
    } finally {
      holder.kill();
    }
    const after = await window.evaluate(invoke('reference_state'));
    assert.deepEqual(after.layout.shortcut, { key: 112, ctrl: true, alt: true, shift: false });

    // A valid change is applied and saved.
    const layout = await window.evaluate(invoke('reference_configure', {
      opacity: 0.55, onTop: false, shortcut: { key: 82, ctrl: true, alt: true, shift: false },
    }));
    assert.equal(layout.opacity, 0.55);
    // A game picked in the window itself is the one a restart reopens.
    await window.evaluate(invoke('reference_choose', { game: first }));
    await main.evaluate(invoke('reference_hide'));
    saved = JSON.parse(await readFile(join(folder, 'reference.json'), 'utf8'));
    assert.notEqual(saved.rect.x, -30000, 'The recovered place was not saved');
    assert.equal(saved.game, first);
    assert.equal(saved.on_top, false);
  });

  // After a restart: same place, same game, same key.
  await launch(async (main, reference, closed) => {
    await main.evaluate(invoke('reference_open', {}));
    const window = await reference();
    await window.until('document.body.innerText.includes("give gold 100")', 'Last game not restored');
    const state = await window.evaluate(invoke('reference_state'));
    assert.equal(state.hotkey_error, null);
    assert.deepEqual(state.layout.shortcut, { key: 82, ctrl: true, alt: true, shift: false });
    assert.equal(state.layout.opacity, 0.55);
    await main.evaluate(invoke('reference_hide'));
    const again = JSON.parse(await readFile(join(folder, 'reference.json'), 'utf8'));
    assert.deepEqual(again.rect, saved.rect, 'The window moved after a restart');
    // Closing the launcher exits even though the hidden reference window still exists.
    // The page dies with the window, so the reply never arrives; do not wait for it.
    main.evaluate('window.__TAURI__.window.getCurrentWindow().close()').catch(() => {});
    const exited = await Promise.race([closed.then(() => true), wait(5000).then(() => false)]);
    assert(exited, 'The launcher kept running after its main window closed');
  });
  console.log('Reference window: games, recovery, conflicts and restart passed.');
} finally {
  assert.equal(dirname(resolve(folder)), scratch);
  await rm(folder, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
}
