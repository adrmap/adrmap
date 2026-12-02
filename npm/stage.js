#!/usr/bin/env node
'use strict';

// Lays out the npm packages, ready for `npm publish` / `npm pack`, in <out-dir>:
//
//   node npm/stage.js <version> <out-dir> <platform>=<path to adrmap binary>...
//   node npm/stage.js 0.1.0 npm-dist linux-x64=bin/linux/adrmap win32-x64=bin/win/adrmap.exe
//
// <out-dir>/adrmap is the main package and <out-dir>/cli-<platform> the platform packages, one per
// binary given. Every package gets <version>, also in the main package's optionalDependencies.

const fs = require('fs');
const path = require('path');
const { PLATFORMS } = require('./adrmap/bin/adrmap.js');

const root = path.resolve(__dirname, '..');

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function writeJson(file, value) {
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + '\n');
}

function stage(version, outDir, binaries) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`not a version: ${version} (expected e.g. 0.1.0 or 0.1.0-rc.1)`);
  }
  fs.rmSync(outDir, { recursive: true, force: true });

  const main = path.join(outDir, 'adrmap');
  fs.mkdirSync(path.join(main, 'bin'), { recursive: true });
  fs.copyFileSync(path.join(root, 'npm/adrmap/bin/adrmap.js'), path.join(main, 'bin/adrmap.js'));
  fs.chmodSync(path.join(main, 'bin/adrmap.js'), 0o755);
  fs.copyFileSync(path.join(root, 'README.md'), path.join(main, 'README.md'));
  fs.copyFileSync(path.join(root, 'LICENSE'), path.join(main, 'LICENSE'));
  const pkg = readJson(path.join(root, 'npm/adrmap/package.json'));
  pkg.version = version;
  delete pkg.scripts;
  for (const dep of Object.keys(pkg.optionalDependencies)) {
    pkg.optionalDependencies[dep] = version;
  }
  writeJson(path.join(main, 'package.json'), pkg);

  for (const [platform, binary] of Object.entries(binaries)) {
    if (!PLATFORMS.includes(platform)) {
      throw new Error(`unknown platform ${platform} (expected one of ${PLATFORMS.join(', ')})`);
    }
    const dir = path.join(outDir, `cli-${platform}`);
    fs.mkdirSync(path.join(dir, 'bin'), { recursive: true });
    const exe = path.join(dir, 'bin', platform.startsWith('win32') ? 'adrmap.exe' : 'adrmap');
    fs.copyFileSync(binary, exe);
    fs.chmodSync(exe, 0o755);
    fs.copyFileSync(path.join(root, 'LICENSE'), path.join(dir, 'LICENSE'));
    const platformPkg = readJson(path.join(root, 'npm/platforms', platform, 'package.json'));
    platformPkg.version = version;
    writeJson(path.join(dir, 'package.json'), platformPkg);
  }
}

if (require.main === module) {
  const [version, outDir, ...pairs] = process.argv.slice(2);
  if (!version || !outDir) {
    console.error('usage: node npm/stage.js <version> <out-dir> <platform>=<binary>...');
    process.exit(2);
  }
  const binaries = Object.fromEntries(
    pairs.map((pair) => {
      const at = pair.indexOf('=');
      if (at < 1) {
        console.error(`expected <platform>=<binary>, got: ${pair}`);
        process.exit(2);
      }
      return [pair.slice(0, at), pair.slice(at + 1)];
    })
  );
  stage(version, path.resolve(outDir), binaries);
  console.log(`staged adrmap ${version} in ${outDir}: adrmap, ${Object.keys(binaries).map((p) => `cli-${p}`).join(', ')}`);
}

module.exports = { stage };
