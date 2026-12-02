'use strict';

const test = require('node:test');
const assert = require('node:assert');
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const { binarySpecifier, binaryPath, PLATFORMS } = require('../bin/adrmap.js');

const WRAPPER = path.join(__dirname, '../bin/adrmap.js');

test('maps every supported platform to its package and binary', () => {
  assert.deepStrictEqual(
    [
      ['linux', 'x64'],
      ['darwin', 'x64'],
      ['darwin', 'arm64'],
      ['win32', 'x64'],
    ].map(([platform, arch]) => binarySpecifier(platform, arch)),
    [
      '@adrmap/cli-linux-x64/bin/adrmap',
      '@adrmap/cli-darwin-x64/bin/adrmap',
      '@adrmap/cli-darwin-arm64/bin/adrmap',
      '@adrmap/cli-win32-x64/bin/adrmap.exe',
    ]
  );
});

test('every platform has a platform package', () => {
  for (const platform of PLATFORMS) {
    const pkg = require(`../../platforms/${platform}/package.json`);
    const [os, cpu] = platform.split('-');
    assert.strictEqual(pkg.name, `@adrmap/cli-${platform}`);
    assert.deepStrictEqual([pkg.os, pkg.cpu], [[os], [cpu]]);
  }
  const main = require('../package.json');
  assert.deepStrictEqual(
    Object.keys(main.optionalDependencies).sort(),
    PLATFORMS.map((p) => `@adrmap/cli-${p}`).sort()
  );
});

test('resolves the binary through the given resolver', () => {
  const seen = [];
  const resolved = binaryPath('darwin', 'arm64', (spec) => {
    seen.push(spec);
    return `/node_modules/${spec}`;
  });
  assert.deepStrictEqual(seen, ['@adrmap/cli-darwin-arm64/bin/adrmap']);
  assert.strictEqual(resolved, '/node_modules/@adrmap/cli-darwin-arm64/bin/adrmap');
});

test('unsupported platforms get a readable error', () => {
  for (const [platform, arch] of [
    ['linux', 'arm64'],
    ['freebsd', 'x64'],
    ['win32', 'ia32'],
  ]) {
    assert.throws(
      () => binaryPath(platform, arch, () => assert.fail('must not resolve')),
      {
        message:
          `adrmap: platform ${platform}-${arch} not supported; see install instructions at ` +
          'https://github.com/adrmap/adrmap#installation',
      }
    );
  }
});

test('a missing platform package names the package to install', () => {
  assert.throws(
    () =>
      binaryPath('linux', 'x64', () => {
        throw Object.assign(new Error('Cannot find module'), { code: 'MODULE_NOT_FOUND' });
      }),
    /the package @adrmap\/cli-linux-x64 with the binary for this platform is not installed/
  );
});

// The real wrapper, run as npm's bin shim runs it, on a mocked platform.
function runWrapper(platform, arch) {
  return spawnSync(
    process.execPath,
    ['-r', path.join(__dirname, 'fixtures/mock-platform.js'), WRAPPER, '--version'],
    { encoding: 'utf8', env: { ...process.env, MOCK_PLATFORM: platform, MOCK_ARCH: arch } }
  );
}

test('the wrapper exits with 1 and a message on an unsupported platform', () => {
  const run = runWrapper('sunos', 'x64');
  assert.strictEqual(run.status, 1, run.stderr);
  assert.strictEqual(
    run.stderr,
    'adrmap: platform sunos-x64 not supported; see install instructions at ' +
      'https://github.com/adrmap/adrmap#installation\n'
  );
});

test('the wrapper exits with 1 when the platform package is missing', () => {
  const run = runWrapper('linux', 'x64');
  assert.strictEqual(run.status, 1, run.stderr);
  assert.match(run.stderr, /@adrmap\/cli-linux-x64 .* is not installed/);
});
