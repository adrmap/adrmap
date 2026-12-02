#!/usr/bin/env node
'use strict';

// Runs the adrmap binary of the matching platform package (@adrmap/cli-<platform>-<arch>), which
// npm installed as an optional dependency. Arguments, stdio and the exit code are passed through.

const { spawnSync } = require('child_process');

const INSTALL_DOCS = 'https://github.com/adrmap/adrmap#installation';

// `${process.platform}-${process.arch}` values that have a platform package.
const PLATFORMS = ['linux-x64', 'darwin-x64', 'darwin-arm64', 'win32-x64'];

/** The module path of the binary for a platform, e.g. `@adrmap/cli-win32-x64/bin/adrmap.exe`. */
function binarySpecifier(platform, arch) {
  const key = `${platform}-${arch}`;
  if (!PLATFORMS.includes(key)) {
    throw new Error(
      `adrmap: platform ${key} not supported; see install instructions at ${INSTALL_DOCS}`
    );
  }
  return `@adrmap/cli-${key}/bin/adrmap${platform === 'win32' ? '.exe' : ''}`;
}

/** The absolute path of the binary; `resolve` is `require.resolve` unless a test passes another. */
function binaryPath(platform, arch, resolve = require.resolve) {
  const specifier = binarySpecifier(platform, arch);
  try {
    return resolve(specifier);
  } catch (err) {
    const pkg = specifier.split('/').slice(0, 2).join('/');
    throw new Error(
      `adrmap: the package ${pkg} with the binary for this platform is not installed.\n` +
        'It is an optional dependency of adrmap: reinstall without --no-optional / --omit=optional,\n' +
        `or see the other install methods at ${INSTALL_DOCS}`
    );
  }
}

function main() {
  let bin;
  try {
    bin = binaryPath(process.platform, process.arch);
  } catch (err) {
    console.error(err.message);
    process.exit(1);
  }

  // Ctrl+C reaches the whole process group (or console on Windows): let the binary handle it and
  // stop, instead of exiting first and leaving it running behind the shell prompt.
  const ignore = () => {};
  process.on('SIGINT', ignore);

  const result = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit' });
  if (result.error) {
    console.error(`adrmap: could not run ${bin}: ${result.error.message}`);
    process.exit(1);
  }
  if (result.signal) {
    // Die from the same signal, so the caller sees what the binary saw (e.g. 130 after Ctrl+C).
    process.removeListener('SIGINT', ignore);
    process.kill(process.pid, result.signal);
    return;
  }
  process.exit(result.status ?? 1);
}

if (require.main === module) {
  main();
}

module.exports = { binarySpecifier, binaryPath, PLATFORMS };
