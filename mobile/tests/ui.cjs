const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');

async function connectionCheckShowsAccountLabelOnce(browser) {
  const page = await browser.newPage();
  try {
    await page.addInitScript(() => {
      window.__TAURI__ = {core: {invoke: async (command) => {
        if (command === 'runner_status') return {running: false, quests: [], error: null};
        if (command === 'check_connection') return [{
          account: 'Account 1',
          ok: false,
          message: 'Account 1: login rejected (HTTP 401); update the token'
        }];
        throw new Error(`Unexpected command: ${command}`);
      }}};
    });
    await page.goto(pathToFileURL(path.resolve(__dirname, '../ui/index.html')).href);
    await page.locator('#token').fill('synthetic-fixture-token');
    await page.getByRole('button', {name: 'Check connection'}).click();
    assert.equal(
      await page.locator('#message').innerText(),
      'Account 1: login rejected (HTTP 401); update the token'
    );
  } finally {
    await page.close();
  }
}

async function checkResultSurvivesDelayedStatus(browser) {
  for (const fail of [false, true]) {
    const page = await browser.newPage();
    try {
      await page.addInitScript((fail) => {
        let firstStatus = true;
        window.cleanStatusCalls = 0;
        window.__TAURI__ = {core: {invoke: async (command) => {
          if (command === 'runner_status') {
            if (firstStatus) {
              firstStatus = false;
              return new Promise((resolve, reject) => {
                window.finishStatus = () => fail
                  ? reject(new Error('Old bridge request failed'))
                  : resolve({running: false, quests: [], error: 'Old login rejected (HTTP 401)'});
              });
            }
            window.cleanStatusCalls++;
            return {running: false, quests: [], error: null};
          }
          if (command === 'check_connection') {
            return [{account: 'Account 1', ok: true, message: 'Connected; quest access works.'}];
          }
          throw new Error(`Unexpected command: ${command}`);
        }}};
      }, fail);
      await page.goto(pathToFileURL(path.resolve(__dirname, '../ui/index.html')).href);
      await page.waitForFunction(() => typeof window.finishStatus === 'function');
      await page.locator('#token').fill('replacement-fixture');
      await page.getByRole('button', {name: 'Check connection'}).click();
      await page.getByText('Account 1: Connected; quest access works.', {exact: true}).waitFor();
      await page.evaluate(async () => {
        window.finishStatus();
        await new Promise(requestAnimationFrame);
      });
      assert.equal(await page.locator('#message').innerText(), 'Account 1: Connected; quest access works.', 'An old status response replaced the connection result');
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
      await page.waitForFunction(() => window.cleanStatusCalls > 0);
      assert.equal(await page.locator('#message').innerText(), 'Account 1: Connected; quest access works.', 'A clean poll erased the connection result');
    } finally {
      await page.close();
    }
  }
}

async function main() {
  const browser = await chromium.launch({channel: 'chrome', headless: true});
  try {
    await connectionCheckShowsAccountLabelOnce(browser);
    await checkResultSurvivesDelayedStatus(browser);
    const page = await browser.newPage({viewport: {width: 390, height: 844}});
    page.setDefaultTimeout(4000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.route(/^https?:/, route => route.abort());
    await page.addInitScript(() => {
      window.fixture = {running: false, error: null, quests: [], calls: [], checkPending: false};
      window.__TAURI__ = {core: {invoke: async (command, args) => {
        window.fixture.calls.push({command, args});
        if (command === 'runner_status') return structuredClone(window.fixture);
        if (command === 'check_connection') {
          if (window.fixture.checkPending) await new Promise(resolve => { window.finishCheck = resolve; });
          return [{account: 'Account 1', ok: false, message: 'Access denied (HTTP 403); check your network or proxy.'}];
        }
        if (command === 'start_runner') {
          window.fixture.running = true;
          window.fixture.error = null;
          window.fixture.quests = [
            {number: 1, account: 'Synthetic fixture', name: 'Activity fixture', reward: 'Fixture reward', task: 'ACHIEVEMENT_IN_ACTIVITY', progress: 2, target: 4, status: 'complete in app; monitoring', paused: false, completed: false, active: true, stopped: false, can_launch: true},
            {number: 3, account: 'Synthetic fixture', name: 'Completed fixture', reward: 'Fixture reward', task: 'WATCH_VIDEO', progress: 55, target: 55, status: 'done', paused: false, completed: true, active: false, stopped: false, can_launch: true}
          ];
        }
        if (command === 'stop_runner') window.fixture.running = false;
        if (command === 'control_quest' && !args.launch) window.fixture.quests[0].paused = !window.fixture.quests[0].paused;
        return null;
      }}};
    });
    await page.goto(pathToFileURL(path.resolve(__dirname, '../ui/index.html')).href);
    await page.getByRole('button', {name: 'Start runner', exact: true}).click();
    assert.equal(await page.locator('#token').evaluate(input => input.validity.customError), true);
    await page.locator('#token').fill('offline-fixture');
    await page.getByRole('button', {name: 'Show token', exact: true}).click();
    assert.equal(await page.locator('#token').getAttribute('type'), 'text');
    assert.equal(await page.getByRole('button', {name: 'Hide token'}).getAttribute('aria-pressed'), 'true');
    await page.getByRole('button', {name: 'Hide token'}).click();
    await page.getByText('Settings', {exact: true}).click();
    assert.equal(await page.locator('#poll-interval').inputValue(), '60');
    assert.equal(await page.locator('#heartbeat-interval').inputValue(), '20');
    await page.locator('#poll-interval').fill('0');
    await page.getByRole('button', {name: 'Check connection'}).click();
    assert.equal(await page.evaluate(() => window.fixture.calls.filter(c => c.command === 'check_connection').length), 0);
    await page.locator('#poll-interval').fill('90');
    await page.locator('#heartbeat-interval').fill('25');
    await page.evaluate(() => { window.fixture.checkPending = true; });
    await page.getByRole('button', {name: 'Check connection'}).click();
    assert.equal(await page.locator('#start').isDisabled(), true);
    await page.evaluate(() => { window.fixture.checkPending = false; window.finishCheck(); });
    await page.getByText(/Access denied \(HTTP 403\)/).waitFor();
    assert.equal(await page.locator('#token').inputValue(), 'offline-fixture');
    const checked = await page.evaluate(() => window.fixture.calls.find(c => c.command === 'check_connection'));
    assert.equal(checked.args.config.POLL_INTERVAL, 90);
    assert.equal(checked.args.config.HEARTBEAT_INTERVAL, 25);
    assert.equal(await page.evaluate(() => window.fixture.calls.filter(c => c.command === 'start_runner').length), 0);
    await page.locator('#config-file').setInputFiles({name: 'config.json', mimeType: 'application/json', buffer: Buffer.from('\ufeff{"TOKENS":["offline-import"],"PROXY":"http://proxy.example:8080","POLL_INTERVAL":120,"HEARTBEAT_INTERVAL":1.5,"AUTO_LAUNCH":false}')});
    await page.getByText('Configuration imported for this run.', {exact: false}).waitFor();
    assert.equal(await page.locator('#poll-interval').inputValue(), '120');
    assert.equal(await page.locator('#heartbeat-interval').inputValue(), '1.5');
    assert.equal(await page.locator('#auto-launch').isChecked(), false);
    await page.locator('#poll-interval').fill('75');
    await page.getByRole('button', {name: 'Start runner', exact: true}).click();
    await page.getByRole('button', {name: 'Stop runner', exact: true}).waitFor();
    assert.equal(await page.locator('#token').inputValue(), '');
    assert.equal(await page.locator('#token').getAttribute('type'), 'password');
    const started = await page.evaluate(() => window.fixture.calls.find(c => c.command === 'start_runner'));
    assert.equal(started.args.config.POLL_INTERVAL, 75);
    assert.equal(started.args.config.HEARTBEAT_INTERVAL, 1.5);
    assert.equal(started.args.config.AUTO_LAUNCH, false);
    assert.match(await page.locator('#session-controls').innerText(), /75/);
    assert.equal(await page.getByRole('heading', {name: 'Completed fixture'}).count(), 0);
    await page.getByRole('button', {name: 'Pause', exact: true}).click();
    await page.getByRole('button', {name: 'Resume', exact: true}).waitFor();
    await page.getByRole('button', {name: 'Open quest', exact: true}).click();
    await page.evaluate(() => {
      window.fixture.quests[0].stopped = true;
      window.fixture.quests[0].active = false;
      window.fixture.quests[0].status = 'stopped';
      window.fixture.error = 'Account 1: login rejected (HTTP 401); update the token';
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await page.getByText(/login rejected \(HTTP 401\)/).waitFor();
    assert.equal(await page.locator('#quest-count').innerText(), '0 active');
    await page.getByRole('button', {name: 'All quests', exact: true}).click();
    await page.getByText('Saved result · Account stopped', {exact: true}).waitFor();
    assert.equal(await page.getByRole('button', {name: 'Resume', exact: true}).count(), 0);
    await page.getByRole('button', {name: 'Stop runner', exact: true}).click();
    assert.equal(await page.locator('#quest-count').innerText(), 'Saved results');
    assert.equal(await page.locator('body').innerText().then(text => text.includes('offline-import')), false);
    assert.equal(await page.evaluate(() => localStorage.length + sessionStorage.length), 0);
    await page.locator('#token').fill('replacement-fixture');
    await page.evaluate(() => { window.fixture.checkPending = false; });
    await page.getByRole('button', {name: 'Check connection'}).click();
    await page.getByText(/Access denied \(HTTP 403\)/).waitFor();
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    assert.doesNotMatch(await page.locator('#message').innerText(), /login rejected/);
    await page.locator('#config-file').setInputFiles({name: 'config.json', mimeType: 'application/json', buffer: Buffer.from('{"TOKENS":["offline-import"],"POLL_INTERVAL":"bad"}')});
    await page.getByText(/Import failed/).waitFor();
    const captures = path.resolve(__dirname, '../../.state/mobile-settings-captures');
    fs.mkdirSync(captures, {recursive: true});
    for (const theme of ['light', 'dark']) {
      await page.emulateMedia({colorScheme: theme});
      for (const width of [320, 390, 768]) {
        await page.setViewportSize({width, height: 844});
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, `Overflow at ${width}`);
        await page.screenshot({path: path.join(captures, `${width}-${theme}.png`), fullPage: true});
      }
    }
    assert.deepEqual(errors, []);
    console.log('Mobile UI passed: connection diagnostics, timing/import validation, session recovery, privacy, quest controls and responsive light/dark layouts.');
  } finally {
    await browser.close();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
