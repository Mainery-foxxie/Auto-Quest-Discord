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

async function debugConsoleKeepsStoppedLogsAndClearsStalePolls(browser) {
  const page = await browser.newPage({viewport: {width: 320, height: 844}, hasTouch: true});
  page.setDefaultTimeout(4000);
  try {
    await page.route(/^https?:/, route => route.abort());
    await page.addInitScript(() => {
      window.fixture = {running: true, quests: [], scans: [], error: null, logs: Array.from({length: 205}, (_, index) => ({timestamp: '12:00:00', account: 'Account 1', message: `Event ${index}`}))};
      window.fixture.logs[204].message = 'HTTP 401 POST /quests/:id/heartbeat (Discord code 40001): <img src=x onerror=alert(1)> Unauthorized ' + 'long-message'.repeat(60);
      window.__TAURI__ = {core: {invoke: async command => {
        if (command === 'runner_status') {
          const snapshot = structuredClone(window.fixture);
          if (window.holdNextStatus) {
            window.holdNextStatus = false;
            return new Promise(resolve => { window.finishOldPoll = () => resolve(snapshot); });
          }
          return snapshot;
        }
        if (command === 'stop_runner') window.fixture.running = false;
        else if (command === 'clear_debug_logs') {
          if (window.failClear) throw new Error('Could not clear diagnostics');
          window.fixture.logs = [];
        } else throw new Error(`Unexpected command: ${command}`);
      }}};
    });
    await page.goto(pathToFileURL(path.resolve(__dirname, '../ui/index.html')).href);
    await page.waitForFunction(() => document.querySelector('#debug-count').textContent === '200 entries');
    const summary = page.locator('#debug-console > summary');
    assert.notEqual(await summary.evaluate(node => getComputedStyle(node, '::marker').display), 'none', 'The disclosure has no visible state marker');
    await summary.focus();
    await page.keyboard.press('Enter');
    assert.equal(await page.locator('#debug-console').evaluate(node => node.open), true);
    assert.equal(await page.locator('#debug-entries > li').count(), 200);
    assert.match(await page.locator('#debug-entries > li').first().innerText(), /Event 5$/);
    assert.match(await page.locator('#debug-entries > li').last().innerText(), /Discord code 40001/);
    assert.equal(await page.locator('#debug-entries img').count(), 0, 'Server text was treated as markup');
    assert.equal(await page.locator('#debug-log').getAttribute('aria-live'), null);
    await page.locator('#debug-log').focus();
    await page.locator('#debug-log').evaluate(node => { node.scrollTop = 50; });
    await page.evaluate(async () => {
      window.fixture.logs.push({timestamp: '12:00:01', account: 'Account 1', message: 'New event'});
      await refresh();
    });
    assert.equal(await page.locator('#debug-log').evaluate(node => Math.round(node.scrollTop)), 50, 'A background update moved the reader');
    assert.equal(await page.locator('#debug-log').evaluate(node => node === document.activeElement), true);
    await page.getByRole('button', {name: 'Stop runner', exact: true}).click();
    assert.equal(await page.locator('#debug-entries > li').count(), 200, 'Stopping removed diagnostics');
    for (const theme of ['light', 'dark']) {
      await page.emulateMedia({colorScheme: theme});
      for (const width of [320, 390, 768]) {
        await page.setViewportSize({width, height: 844});
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, `Console overflow at ${width} in ${theme}`);
      }
    }
    await page.waitForFunction(() => !polling);
    await page.evaluate(() => {
      window.holdNextStatus = true;
      window.oldPoll = refresh();
    });
    await page.waitForFunction(() => typeof window.finishOldPoll === 'function');
    await page.getByRole('button', {name: 'Clear', exact: true}).click();
    await page.evaluate(async () => { window.finishOldPoll(); await window.oldPoll; });
    assert.equal(await page.locator('#debug-count').innerText(), '0 entries', 'An old poll restored cleared diagnostics');
    assert.equal(await page.locator('#debug-empty').isVisible(), true);
    assert.equal(await page.locator('#debug-entries > li').count(), 0);
    await page.evaluate(async () => {
      window.fixture.logs = [{timestamp: '12:00:02', account: 'Account 1', message: 'Keep on failed clear'}];
      window.failClear = true;
      await refresh();
    });
    await page.getByRole('button', {name: 'Clear', exact: true}).click();
    await page.getByText('Could not clear diagnostics', {exact: true}).waitFor();
    assert.equal(await page.locator('#debug-entries > li').count(), 1, 'A failed clear hid existing logs');
    assert.equal(await page.getByRole('button', {name: 'Clear', exact: true}).isEnabled(), true);
    assert.equal(await page.evaluate(() => localStorage.length + sessionStorage.length), 0);
  } finally {
    await page.close();
  }
}

async function multiAccountSettingsExposeFullConfig(browser) {
  const page = await browser.newPage({viewport: {width: 390, height: 844}});
  try {
    await page.addInitScript(() => {
      window.fixture = {running: false, quests: [], scans: [], error: null, calls: []};
      window.__TAURI__ = {core: {invoke: async (command, args) => {
        window.fixture.calls.push({command, args});
        if (command === 'runner_status') return structuredClone(window.fixture);
        if (command === 'start_runner') window.fixture.running = true;
        return null;
      }}};
    });
    await page.goto(pathToFileURL(path.resolve(__dirname, '../ui/index.html')).href);
    await page.locator('#token').fill('first-account-token');
    await page.getByRole('button', {name: 'Add account', exact: true}).click();
    const second = page.locator('[data-account-card="2"]');
    await second.locator('.account-token').fill('second-account-token');
    await second.locator('.account-country').fill('JP');
    await page.locator('#settings').locator('summary').click();
    await page.locator('#auto-accept').uncheck();
    await page.locator('#auto-launch').uncheck();
    await page.locator('#log-progress').uncheck();
    await page.locator('#debug-mode').check();
    await page.getByRole('button', {name: 'Start runner', exact: true}).click();
    const started = await page.evaluate(() => window.fixture.calls.find(c => c.command === 'start_runner'));
    assert.deepEqual(started.args.config.ACCOUNTS, [
      {token: 'first-account-token'},
      {token: 'second-account-token', country: 'JP'}
    ]);
    assert.equal(started.args.config.AUTO_ACCEPT, false);
    assert.equal(started.args.config.AUTO_LAUNCH, false);
    assert.equal(started.args.config.LOG_PROGRESS, false);
    assert.equal(started.args.config.DEBUG, true);
    assert.equal(await page.locator('[data-account-card]').count(), 2);
    await page.evaluate(async () => {
      window.fixture.running = false;
      await refresh();
    });
    await second.getByRole('button', {name: 'Remove account 2', exact: true}).click();
    assert.equal(await page.locator('[data-account-card]').count(), 1);
  } finally {
    await page.close();
  }
}

async function main() {
  const browser = await chromium.launch({channel: 'chrome', headless: true});
  try {
    await connectionCheckShowsAccountLabelOnce(browser);
    await checkResultSurvivesDelayedStatus(browser);
    await debugConsoleKeepsStoppedLogsAndClearsStalePolls(browser);
    await multiAccountSettingsExposeFullConfig(browser);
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
    const showScan = (scan) => page.evaluate(async snapshot => {
      Object.assign(window.fixture, snapshot);
      await refresh();
      return ['run-state', 'empty', 'scan-status'].map(id => document.getElementById(id).innerText);
    }, scan);
    const waiting = await showScan({running:true, scans:[{last_success:null, problem:null}]});
    assert.equal(waiting[0], 'Connecting');
    const empty = await showScan({scans:[{last_success:1797681600, problem:null}]});
    assert.equal(empty[0], 'Connected');
    assert.match(empty[1], /No quests/);
    assert.match(empty[2], /Last successful scan/);
    const denied = await showScan({scans:[{last_success:1797681600, problem:'Quest list unavailable (HTTP 503)'}]});
    assert.equal(denied[0], 'Scan failed');
    assert.match(denied[2], /HTTP 503/);
    const refusal = 'Account 1: Discord rejected a quest action (HTTP 401).';
    const stopped = await showScan({running:false, scans:[{last_success:1797681600, problem:refusal}], error:refusal});
    assert.equal(stopped[0], 'Stopped');
    assert.match(await page.locator('#message').innerText(), /quest action/);
    assert.match(await page.locator('body').innerText(), /Last successful scan/);
    assert.equal((await page.locator('body').innerText()).split(refusal).length, 2);
    await showScan({error:null, scans:[]});
    assert.doesNotMatch(await page.locator('body').innerText(), /Last successful scan/);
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
    console.log('Mobile UI passed: bounded passive console, stopped logs, safe text, stale-poll clear, connection diagnostics, timing/import validation, session recovery, privacy, quest controls and responsive light/dark layouts.');
  } finally {
    await browser.close();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
