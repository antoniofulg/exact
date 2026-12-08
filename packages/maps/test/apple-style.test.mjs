import { expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  chooseSimulator,
  compareRuntimeVersionDesc,
  isTargetPlatformRuntime,
  simulator,
  simulators,
  useXcode,
} from '../../../host/apple/devices.mjs';
import { need } from '../../../scripts/coverage.mjs';

const root = resolve(import.meta.dir, '../../..');
const PROBE_MS = 10_000;
const RUN_MS = 30_000;
const SHUTDOWN_MS = 15_000;
useXcode();

function execError(cmd, args, timeout, result) {
  if (result.error?.code === 'ETIMEDOUT') {
    return `${[cmd, ...args].join(' ')} timed out after ${timeout}ms`;
  }
  const text = result.stderr || result.error?.message || `exit ${result.status}`;
  return text.trim().split('\n')[0];
}

function exec(cmd, args, timeout, spawn = spawnSync) {
  const result = spawn(cmd, args, { cwd: root, encoding: 'utf8', timeout });
  return { result, err: execError(cmd, args, timeout, result) };
}

function probe(args) {
  if (process.platform !== 'darwin') {
    return null;
  }
  const { result, err } = exec('xcrun', args, PROBE_MS);
  if (!result.error && result.status === 0 && result.stdout.trim()) {
    return null;
  }
  return err;
}

function pickDefaultIosSim(all) {
  const ios = all
    .filter(d => isTargetPlatformRuntime(d.runtime))
    .sort((a, b) => compareRuntimeVersionDesc(a.runtime, b.runtime) || a.name.localeCompare(b.name));
  if (!ios.length) {
    return { missing: 'no available iOS simulator; install an iOS Simulator runtime in Xcode or set EXACT_SIM' };
  }
  const kind = d => d.type || d.name.replaceAll(' ', '-');
  const iphones = ios.filter(d => /^iPhone/.test(kind(d)));
  const booted = iphones.filter(d => d.state === 'Booted');
  if (booted.length === 1) {
    return { sim: booted[0] };
  }
  const idle = iphones.filter(d => d.state === 'Shutdown');
  const sim = idle.find(d => /^iPhone \d+ Pro$/.test(d.name))
    ?? idle.find(d => /^iPhone-\d+-Pro$/.test(kind(d)))
    ?? idle[0]
    ?? ios.find(d => d.state === 'Shutdown')
    ?? booted[0]
    ?? ios[0];
  return { sim };
}

function availableIosSim() {
  try {
    return pickDefaultIosSim(simulators());
  } catch (error) {
    return { missing: error.message };
  }
}

function run(cmd, args, want, spawn = spawnSync) {
  const { result, err } = exec(cmd, args, RUN_MS, spawn);
  if (result.error) {
    throw new Error(err);
  }
  if (want !== undefined) {
    expect(`${result.stdout}${result.stderr}`).toBe(want);
  }
  const suffix = result.signal ? ` (signal ${result.signal})` : '';
  expect(result.status, `${result.stdout}${result.stderr}${suffix}`).toBe(0);
}

function withStyleBinary(platform, body) {
  const dir = mkdtempSync(resolve(tmpdir(), `exact-maps-${platform}-style-`));
  const bin = resolve(dir, `apple-style-${platform}`);
  const arch = process.arch === 'arm64' ? 'arm64' : 'x86_64';
  const flags = platform === 'ios'
    ? ['--sdk', 'iphonesimulator', 'swiftc', '-target', `${arch}-apple-ios17.0-simulator`]
    : ['swiftc'];
  try {
    run('xcrun', [
      ...flags, '-emit-library', '-static', '-emit-module', '-parse-as-library',
      '-module-name', 'ExactPackage',
      '-emit-module-path', resolve(dir, 'ExactPackage.swiftmodule'),
      resolve(root, 'host/apple/modules/ExactPackage.swift'),
      '-o', resolve(dir, 'libExactPackage.a'),
    ]);
    run('xcrun', [
      ...flags, '-I', dir, '-L', dir, '-lExactPackage',
      resolve(root, 'packages/maps/apple/Maps.swift'),
      resolve(import.meta.dir, 'apple-style.swift'),
      '-o', bin,
    ]);
    body(bin);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const darwin = test.skipIf(process.platform !== 'darwin');
const missingSwift = probe(['swiftc', '--version']);
const check = need('swift', missingSwift, { test: darwin });
const missingIosSdk = missingSwift ? null : probe(['--sdk', 'iphonesimulator', '--show-sdk-path']);
const missingTvosSdk = missingSwift ? null : probe(['--sdk', 'appletvsimulator', '--show-sdk-path']);
const simPick = process.env.EXACT_SIM?.trim() || '';
const defaultSim = process.platform === 'darwin' && !missingSwift && !missingIosSdk && !simPick
  ? availableIosSim()
  : null;
const iosCheck = missingSwift
  ? check
  : missingIosSdk
    ? need('iOS Simulator SDK', missingIosSdk, { test: darwin })
    : defaultSim?.missing
      ? need('iOS simulator', defaultSim.missing, { test: darwin })
      : darwin;
const tvosCheck = missingSwift
  ? check
  : missingTvosSdk
    ? need('tvOS Simulator SDK', missingTvosSdk, { test: darwin })
    : darwin;

test('@exact/maps declares style words, marker image shapes, chooses an iOS simulator, and reports subprocess timeouts', () => {
  const manifest = JSON.parse(readFileSync(resolve(root, 'packages/maps/exact.json'), 'utf8'));
  expect(manifest.version).toBe('1.4.0');
  const props = manifest.views['exact-map'].props;
  expect(props['apple.mapType']).toBe('option<enum<standard|satellite|hybrid|mutedStandard>>');
  expect(props['apple.emphasisStyle']).toBe('option<enum<default|muted>>');
  expect(manifest.shapes.MapMarkerAnchor).toEqual({ x: 'number', y: 'number' });
  expect(manifest.shapes.MapMarkerImage).toEqual({
    src: 'string',
    width: 'number',
    height: 'number',
    anchor: 'option<MapMarkerAnchor>',
    selected: 'option<string>',
  });
  expect(manifest.shapes.MapMarker.image).toBe('option<MapMarkerImage>');

  const sim = (udid, state, { os = 'iOS', ver = '27-0', name = 'iPhone 18 Pro', type = 'iPhone-18-Pro' } = {}) => ({
    udid,
    name,
    runtime: `com.apple.CoreSimulator.SimRuntime.${os}-${ver}`,
    state,
    type,
  });

  const oneBooted = pickDefaultIosSim([
    sim('U1', 'Shutdown'),
    sim('U3', 'Booted', { os: 'tvOS', name: 'Apple TV', type: 'Apple-TV' }),
    sim('U4', 'Booted', { name: 'iPad Pro', type: 'iPad-Pro' }),
    sim('U2', 'Booted'),
  ]);
  expect(oneBooted.sim.udid).toBe('U2');

  const noneBooted = pickDefaultIosSim([
    sim('U1', 'Shutdown', { ver: '26-5', name: 'iPhone 17 Pro', type: 'iPhone-17-Pro' }),
    sim('U2', 'Shutdown', { ver: '27-0', name: 'iPhone 18', type: 'iPhone-18' }),
    sim('U3', 'Shutdown', { ver: '27-0', name: 'iPhone 18 Pro', type: 'iPhone-18-Pro' }),
  ]);
  expect(noneBooted.sim.udid).toBe('U3');

  const manyBooted = pickDefaultIosSim([
    sim('U1', 'Booted', { name: 'lane-a' }),
    sim('U2', 'Booted', { name: 'lane-b' }),
    sim('U3', 'Booting', { name: 'iPhone 18 Pro' }),
    sim('U4', 'Shutdown', { ver: '26-5', name: 'iPhone 17 Pro', type: 'iPhone-17-Pro' }),
  ]);
  expect(manyBooted.sim.udid).toBe('U4');

  const allBooted = pickDefaultIosSim([
    sim('U1', 'Booted', { ver: '26-5', name: 'iPhone 17 Pro', type: 'iPhone-17-Pro' }),
    sim('U2', 'Booted', { ver: '27-0', name: 'iPhone 18 Pro', type: 'iPhone-18-Pro' }),
  ]);
  expect(allBooted.sim.udid).toBe('U2');

  const noIos = pickDefaultIosSim([
    sim('U3', 'Booted', { os: 'tvOS', name: 'Apple TV', type: 'Apple-TV' }),
  ]);
  expect(noIos.missing).toMatch(/no available iOS simulator/);

  let seenTimeout = 0;
  const timedOut = (_cmd, _args, opts) => {
    seenTimeout = opts.timeout;
    const error = Object.assign(new Error('spawnSync xcrun ETIMEDOUT'), { code: 'ETIMEDOUT' });
    return { status: null, signal: 'SIGTERM', stdout: '', stderr: '', error };
  };
  expect(() => run('xcrun', ['simctl', 'spawn', 'U1', 'bin'], undefined, timedOut))
    .toThrow(/xcrun simctl spawn U1 bin timed out after 30000ms/);
  expect(seenTimeout).toBe(RUN_MS);
  expect(execError('apple-style-macos', [], RUN_MS, { error: { code: 'ETIMEDOUT' } }))
    .toBe('apple-style-macos timed out after 30000ms');
});

check('MapsModule applies apple.mapType and apple.emphasisStyle before hatch, restores on clear, and refuses unknown values (macos)', () => {
  withStyleBinary('macos', bin => {
    run(bin, [], 'apple-style ok\n');
  });
}, 60_000);

iosCheck('MapsModule applies apple.mapType and apple.emphasisStyle before hatch, restores on clear, and refuses unknown values (ios)', () => {
  const target = simPick
    ? chooseSimulator(simPick, { rememberChoice: false })
    : defaultSim.sim;
  withStyleBinary('ios', bin => {
    const dev = simulator(target.udid, { rememberChoice: false, exactUdid: true });
    let failed = false;
    try {
      run('xcrun', ['simctl', 'spawn', dev.udid, bin], 'apple-style ok\n');
    } catch (error) {
      failed = true;
      throw error;
    } finally {
      if (dev.bootedHere) {
        const { result, err } = exec('xcrun', ['simctl', 'shutdown', dev.udid], SHUTDOWN_MS);
        if (!failed && result.error?.code === 'ETIMEDOUT') {
          throw new Error(err);
        }
      }
    }
  });
}, 180_000);

tvosCheck('Maps.swift compiles cleanly for tvOS simulator', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-maps-tvos-'));
  const arch = process.arch === 'arm64' ? 'arm64' : 'x86_64';
  const flags = ['--sdk', 'appletvsimulator', 'swiftc', '-target', `${arch}-apple-tvos17.0-simulator`];
  try {
    run('xcrun', [
      ...flags, '-emit-library', '-static', '-emit-module', '-parse-as-library',
      '-module-name', 'ExactPackage',
      '-emit-module-path', resolve(dir, 'ExactPackage.swiftmodule'),
      resolve(root, 'host/apple/modules/ExactPackage.swift'),
      '-o', resolve(dir, 'libExactPackage.a'),
    ]);
    run('xcrun', [
      ...flags, '-typecheck', '-parse-as-library', '-I', dir,
      resolve(root, 'packages/maps/apple/Maps.swift'),
    ]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}, 60_000);
