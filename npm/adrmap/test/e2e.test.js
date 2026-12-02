'use strict';

// End to end: stages the npm packages with a real adrmap binary, packs them, installs them into a
// fresh project with `npm i -D` and drives them through `npx adrmap`, like a user would.
// Skipped unless ADRMAP_BIN points at a built binary:
//
//   cargo build --release && ADRMAP_BIN=$PWD/target/release/adrmap node --test npm/adrmap/test/*.test.js

const test = require('node:test');
const assert = require('node:assert');
const { spawn, spawnSync } = require('node:child_process');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');

const { stage } = require('../../stage.js');

const BIN = process.env.ADRMAP_BIN && path.resolve(process.env.ADRMAP_BIN);
const WINDOWS = process.platform === 'win32';
const VERSION = '0.0.0-e2e'; // never published, so npm cannot mix in a registry copy
const skip = BIN ? false : 'set ADRMAP_BIN to a built adrmap binary to run';

let project;

function npx(args, options = {}) {
  return spawnSync('npx', ['--no-install', 'adrmap', ...args], {
    cwd: project,
    encoding: 'utf8',
    shell: WINDOWS, // npx is npx.cmd there
    ...options,
  });
}

test('npm package end to end', { skip, timeout: 180_000 }, async (t) => {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'adrmap-npm-'));
  t.after(() => fs.rmSync(work, { recursive: true, force: true }));

  const staged = path.join(work, 'stage');
  const host = `${process.platform}-${process.arch}`;
  stage(VERSION, staged, { [host]: BIN });
  const tarballs = path.join(work, 'tgz');
  fs.mkdirSync(tarballs);
  for (const pkg of ['adrmap', `cli-${host}`]) {
    const pack = spawnSync('npm', ['pack', '--silent', '--pack-destination', tarballs], {
      cwd: path.join(staged, pkg),
      encoding: 'utf8',
      shell: WINDOWS,
    });
    assert.strictEqual(pack.status, 0, pack.stderr);
  }

  project = path.join(work, 'project');
  fs.mkdirSync(project);
  fs.writeFileSync(path.join(project, 'package.json'), '{ "name": "e2e", "private": true }\n');
  const files = fs.readdirSync(tarballs).map((f) => path.join(tarballs, f));
  // The other platforms' optional dependencies do not exist on the registry: npm skips them.
  const install = spawnSync('npm', ['install', '--no-audit', '--no-fund', '-D', ...files], {
    cwd: project,
    encoding: 'utf8',
    shell: WINDOWS,
  });
  assert.strictEqual(install.status, 0, install.stderr);

  await t.test('npx adrmap --version runs the locally installed binary', () => {
    const run = npx(['--version']);
    assert.strictEqual(run.status, 0, run.stderr);
    const direct = spawnSync(BIN, ['--version'], { encoding: 'utf8' });
    assert.strictEqual(run.stdout, direct.stdout);
    assert.match(run.stdout, /^adrmap \d+\.\d+\.\d+/);
  });

  await t.test('init, then build passes the exit code through', () => {
    const init = npx(['init']);
    assert.strictEqual(init.status, 0, init.stderr);
    assert.ok(fs.existsSync(path.join(project, 'adrmap.toml')));

    const build = npx(['build']);
    assert.strictEqual(build.status, 0, build.stderr);

    const adrDir = path.join(project, 'docs/adr');
    const adr = fs.readdirSync(adrDir).find((f) => /^\d{8}-.*\.md$/.test(f));
    const file = path.join(adrDir, adr);
    fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace(/^status: .*$/m, 'status: foo'));
    const broken = npx(['build']);
    assert.strictEqual(broken.status, 1, broken.stderr);
    assert.match(broken.stderr, /unknown variant `foo`/);
    fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace(/^status: foo$/m, 'status: accepted'));
  });

  // Ctrl+C in a terminal sends SIGINT to the whole foreground process group: npx, the wrapper and
  // the binary. Windows has no process groups to signal from here.
  await t.test('Ctrl+C stops preview', { skip: WINDOWS && 'no SIGINT to a process group' }, async () => {
    const child = spawn('npx', ['--no-install', 'adrmap', 'preview', '--port', '0'], {
      cwd: project,
      detached: true, // its own process group, like a terminal job
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    const url = await new Promise((resolve, reject) => {
      let out = '';
      child.stdout.on('data', (chunk) => {
        out += chunk;
        const m = out.match(/Preview: (http:\/\/\S+)/);
        if (m) resolve(m[1]);
      });
      child.on('exit', (code) => reject(new Error(`preview exited early (${code}): ${out}`)));
    });
    assert.strictEqual(await status(url), 200);

    const exited = new Promise((resolve) => child.on('exit', (code, signal) => resolve({ code, signal })));
    process.kill(-child.pid, 'SIGINT');
    const { code, signal } = await exited;
    assert.ok(signal === 'SIGINT' || code === 130, `exit code ${code}, signal ${signal}`);
    await assert.rejects(status(url), 'the binary must be stopped too');
  });
});

function status(url) {
  return new Promise((resolve, reject) => {
    http
      .get(url, (res) => {
        res.resume();
        resolve(res.statusCode);
      })
      .on('error', reject);
  });
}
