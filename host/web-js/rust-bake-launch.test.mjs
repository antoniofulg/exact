// Web JS Rust-bake end-to-end regressions for mixed live fallback execution,
// production `exactDelivery()` facts, preceding-call float mismatch deferral,
// owned store-reader conflict suppression, and optional-bake timeout fallback
// (expo/exact#3608).
import { afterAll, expect, test as bunTest } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { basename, resolve } from 'node:path';
import { chromium, suiteBrowser } from '../../scripts/agent-launch.mjs';
import { readManifest } from '../../scripts/app.mjs';
import { need } from '../../scripts/coverage.mjs';
import { serveBuildTree } from '../web/serve.mjs';
import { bakeRustPlan, webCompiler } from './module.mjs';

const ROOT = resolve(import.meta.dir, '../..');
const chromeTest = need('chrome', chromium().unavailable, { test: bunTest });
const scratches = [];
const scratch = prefix => {
  const dir = mkdtempSync(resolve(tmpdir(), prefix));
  scratches.push(dir);
  return dir;
};
afterAll(() => {
  for (const dir of scratches) rmSync(dir, { recursive: true, force: true });
});

function run(cmd, args, { cwd = ROOT, env = process.env, timeout = 300_000 } = {}) {
  return spawnSync(cmd, args, { cwd, env, encoding: 'utf8', timeout, maxBuffer: 32 << 20 });
}

function makeRustApp(name) {
  const parent = scratch(`exact-rust-launch-${name}-`), dir = resolve(parent, name);
  const created = run(process.execPath, [resolve(ROOT, 'scripts/exact.mjs'), 'new', dir, '--rust']);
  expect(created.status, created.stdout + created.stderr).toBe(0);
  return dir;
}

function build(dir, out, flags = [], extraEnv = {}) {
  const trust = flags.includes('--production') ? { EXACT_UPDATE_TRUST: 'production' } : {};
  const render = flags.includes('--render') ? [] : ['--render', 'none'];
  return run(
    process.execPath,
    ['host/web-js/build.mjs', basename(dir), '--out', out, ...render, ...flags],
    { env: { ...process.env, ...trust, ...extraEnv, EXACT_APP_DIR: dir } },
  );
}

chromeTest('Rust web bake carries delivery facts, defers on preceding arg misses, suppresses owned store-reader conflicts, and falls back on optional timeout', async () => {
  const dir = makeRustApp('rust-launch');
  const manifest = JSON.parse(readFileSync(resolve(dir, 'app.json'), 'utf8'));
  manifest.rust.data.type = manifest.rust.data.type.replace(/::[^:]+$/, '::LaunchData');
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify(manifest, null, 2) + '\n');
  writeFileSync(resolve(dir, 'data/src/lib.rs'), `use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Store, Value};
use std::hint::black_box;

#[derive(Default)]
pub struct LaunchData {
    saved: String,
    route: String,
    currency: String,
}

fn spin_work() -> u64 {
    let mut acc = 0u64;
    for i in 0..50_000u64 {
        acc = black_box(acc.wrapping_add(i.wrapping_mul(31)));
    }
    acc
}

impl DataSource for LaunchData {
    fn query(&mut self, source: &str, _args: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
    fn answer(&mut self, store: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match source {
            "saveDelivery" => {
                let prod = matches!(args.first(), Some(Value::Bool(true)));
                let ver = args.get(1).and_then(Value::as_str).unwrap_or("");
                let build = args.get(2).and_then(Value::as_str).unwrap_or("");
                self.saved = format!("{}:{ver}:{build}", if prod { "prod" } else { "dev" });
                Ok(Answer::Now(Value::from(self.saved.clone())))
            }
            "remember" => {
                let n = match args.first() { Some(Value::Number(n)) => *n, _ => 0.0 };
                self.saved = format!("{n}");
                Ok(Answer::Now(Value::from(self.saved.clone())))
            }
            "rememberLater" => {
                let n = match args.first() { Some(Value::Number(n)) => *n, _ => 0.0 };
                self.saved = format!("{n}");
                Ok(Answer::Later(Request::get("http://127.0.0.1:9/rem")))
            }
            "markRoute" => {
                self.route = args.first().and_then(Value::as_str).unwrap_or("").to_owned();
                Ok(Answer::Now(Value::from(self.route.clone())))
            }
            "badge" => {
                if self.route == "member" {
                    let role = store.get("role").unwrap_or("guest").to_owned();
                    Ok(Answer::Now(Value::from(role)))
                } else {
                    Ok(Answer::Now(Value::str("public")))
                }
            }
            "live" => Ok(Answer::Later(Request::get("http://127.0.0.1:9/live"))),
            "liveCur" => Ok(Answer::Later(Request::get("http://127.0.0.1:9/cur"))),
            "seed" => Ok(Answer::Now(Value::from(self.saved.clone()))),
            "seedCurrency" => {
                self.currency = "EUR".into();
                Ok(Answer::Now(Value::str("seed-cur")))
            }
            "currency" => Ok(Answer::Now(Value::from(self.currency.clone()))),
            "unusedZero" => Ok(Answer::Now(Value::str("unused-zero"))),
            "seedWriteCur" => {
                store.set("role", &self.currency).map_err(DataError::from)?;
                Ok(Answer::Now(Value::from(self.currency.clone())))
            }
            "readRole" => Ok(Answer::Now(Value::from(store.get("role").unwrap_or("none").to_owned()))),
            "seedNotFoundLater" => {
                if self.route == "notfound" {
                    Ok(Answer::Later(Request::get("http://127.0.0.1:9/nf")))
                } else {
                    Ok(Answer::Now(Value::str("home-seed")))
                }
            }
            "seedNotFoundNow" => Ok(Answer::Now(Value::from(format!("nf-seed:{}", self.route)))),
            "seedStrictFloat" => {
                let n = match args.first() { Some(Value::Number(n)) => *n, _ => 0.0 };
                if (n - 0.9623280528348428).abs() == 0.0 {
                    Ok(Answer::Now(Value::str("rust-float")))
                } else {
                    Err(DataError::Unavailable(format!("browser float {n} refused")))
                }
            }
            "slow" => Ok(Answer::Now(Value::from(format!("slow:{}", spin_work())))),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
    fn parse(&mut self, _store: &mut Store, source: &str, _args: &[Value], _outcome: Outcome) -> Result<Answer, DataError> {
        match source {
            "live" | "rememberLater" => Ok(Answer::Now(Value::str("net"))),
            "liveCur" => Ok(Answer::Now(Value::from(format!("net:{}", self.currency)))),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
    fn grants(&self) -> &str {
        "net.fetch http://127.0.0.1:9\\nsecret.keep role\\n"
    }
}
`);
  writeFileSync(resolve(dir, 'app.contract'), `shape DeliveryInfo
  production: bool
  version: string
  buildNumber: string

component Launch
  resource d = exactDelivery() as shape DeliveryInfo
  resource saved = saveDelivery(d.production, d.version, d.buildNumber) as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text saved testId="saved"
      text shop testId="title"
`);

  // 1. Dev build sees `production: false` while a production build propagates real `production`,
  // `version`, and `buildNumber` into the bake. Reusing the compiled module via `--data` keeps the
  // production and follow-up builds off a slow `-Zbuild-std` fat-LTO rebuild while exercising the
  // full production web-bake and bundle pipeline.
  const devOut = resolve(dir, 'dist/dev-delivery');
  const devBuilt = build(dir, devOut, []);
  expect(devBuilt.status, devBuilt.stdout + devBuilt.stderr).toBe(0);
  const wasmFile = resolve(devOut, 'rust/wasm/app.module.wasm');
  expect(readFileSync(resolve(devOut, '.gen/app.js'), 'utf8')).toContain('"dev::"');

  const prodOut = resolve(dir, 'dist/prod-delivery');
  const prodBuilt = build(dir, prodOut, ['--production', '--data', wasmFile], {
    EXACT_VERSION: '2.1.0',
    EXACT_BUILD_NUMBER: '42',
  });
  expect(prodBuilt.status, prodBuilt.stdout + prodBuilt.stderr).toBe(0);
  {
    const gate = Promise.withResolvers();
    const srv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') gate.promise.then(() => serveBuildTree(prodOut, req, res));
      else serveBuildTree(prodOut, req, res);
    });
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const page = await browser.newPage(), errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => document.querySelector('[data-testid="title"]')?.textContent === 'prod:2.1.0:42', null, { timeout: 10_000 });
      expect(await page.locator('[data-testid="saved"]').textContent()).toBe('prod:2.1.0:42');
      expect(errors).toEqual([]);
      await page.close();
    } finally {
      gate.resolve();
      await browser.close();
      srv.close();
    }
  }

  // 2. Preceding `remember(sin(24 / 13))` (both `Answer::Now` and `Answer::Later`) beside 0-arg `else seed()`:
  // Chromium computes `0.9623280528348429` vs Rust `0.9623280528348428`; the preceding miss defers boot cleanly
  // and invalidates the 0-arg fallback so both run live with `0.9623280528348429`.
  for (const [label, remSource] of [['now', 'remember'], ['later', 'rememberLater']]) {
    const cPath = resolve(dir, `rem-${label}.contract`), cOut = resolve(dir, `dist/rem-${label}`);
    writeFileSync(cPath, `component Launch
  resource rem = ${remSource}(sin(24 / 13)) as shape string
  resource shop = live() as shape string else seed()
  view
    column
      text rem testId="rem"
      text shop testId="title"
`);
    const built = build(dir, cOut, ['--contract', cPath, '--data', wasmFile]);
    expect(built.status, `${label}: ${built.stdout}${built.stderr}`).toBe(0);
    const emitted = readFileSync(resolve(cOut, '.gen/app.js'), 'utf8');
    expect(emitted, label).toContain('export const wait=false;');
    expect(emitted, label).toContain('0.9623280528348428');
    const gate = Promise.withResolvers();
    const srv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') gate.promise.then(() => serveBuildTree(cOut, req, res));
      else serveBuildTree(cOut, req, res);
    });
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const page = await browser.newPage(), errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.route('http://127.0.0.1:9/**', () => {});
      await page.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => Boolean(globalThis.exact?.ready?.then), null, { timeout: 10_000 });
      expect(errors, label).toEqual([]);
      gate.resolve();
      await page.waitForFunction(
        () => document.querySelector('[data-testid="title"]')?.textContent === '0.9623280528348429',
        null,
        { timeout: 10_000 },
      );
      if (label === 'now') {
        expect(await page.locator('[data-testid="rem"]').textContent()).toBe('0.9623280528348429');
      }
      expect(errors, label).toEqual([]);
      await page.close();
    } finally {
      gate.resolve();
      await browser.close();
      srv.close();
    }
  }

  // 3. Owned child resource returning `"public"` on `/public` and reading granted `role` secret on `/member`
  // suppresses `"public"` so `/member` shows its declared `else empty()` while Wasm is held, then `"admin"`.
  const ownedPath = resolve(dir, 'owned-store.contract'), ownedOut = resolve(dir, 'dist/owned-store');
  writeFileSync(ownedPath, `routes nav
  home "/"
  public "/public"
  member "/member"

component Launch
  resource marker = markRoute(top(nav).name) as shape string
  view
    main testId="root" navigationKey=\`\${top(nav).id}\`
      for e in stack(nav) key=e.id
        column navigationKey=\`\${e.id}\`
          text marker testId="marker"
          if marker != ""
            Badge()

component Badge
  resource b = badge() as shape string else empty()
  view
    text b testId="badge"
`);
  const ownedBuilt = build(dir, ownedOut, ['--contract', ownedPath, '--data', wasmFile]);
  expect(ownedBuilt.status, ownedBuilt.stdout + ownedBuilt.stderr).toBe(0);
  {
    const gate = Promise.withResolvers();
    const srv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') gate.promise.then(() => serveBuildTree(ownedOut, req, res));
      else serveBuildTree(ownedOut, req, res);
    });
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const page = await browser.newPage(), errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.addInitScript(() => {
        globalThis.__exactSeedStored = (_state, secret) => localStorage.setItem(secret + 'role', 'admin');
      });
      await page.goto(`http://127.0.0.1:${srv.address().port}/member`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => globalThis.exact?.ready === true, null, { timeout: 10_000 });
      expect(await page.locator('[data-testid="badge"]').textContent()).toBe('');
      gate.resolve();
      await page.waitForFunction(() => document.querySelector('[data-testid="badge"]')?.textContent === 'admin', null, { timeout: 10_000 });
      expect(errors).toEqual([]);
      await page.close();
    } finally {
      gate.resolve();
      await browser.close();
      srv.close();
    }
  }

  // 4. Optional bake (no Rust `else` row) falls back to the unbaked plan on timeout instead of failing the build,
  // while a plan with a Rust `else` row still refuses on timeout and removes `out`.
  {
    const selected = readManifest(dir, basename(dir));
    const compiler = webCompiler();
    const manyRoutes = 'routes nav\n  home "/"\n' + Array.from({ length: 120 }, (_, i) => `  r${i} "/r${i}"`).join('\n') + '\n\n';
    const slowOptContract = resolve(dir, 'slow-opt.contract'), slowOptOut = resolve(dir, 'dist/slow-opt');
    writeFileSync(slowOptContract, `${manyRoutes}component Launch\n  resource x = slow() as shape string\n  view\n    text x\n`);
    mkdirSync(resolve(slowOptOut, '.gen'), { recursive: true });
    const compiledOpt = run(compiler.cmd, [...compiler.pre, 'js', slowOptContract, '-o', resolve(slowOptOut, '.gen'), '--app', dir], { env: compiler.env });
    expect(compiledOpt.status, compiledOpt.stderr).toBe(0);
    const warnings = [], origError = console.error;
    console.error = (...a) => warnings.push(a.join(' '));
    let optRes;
    try {
      optRes = await bakeRustPlan({
        app: basename(dir),
        planFile: resolve(slowOptOut, '.gen/app.plan'),
        gen: resolve(slowOptOut, '.gen'),
        out: slowOptOut,
        builtModule: () => wasmFile,
        selected,
        runtimeAppId: selected.app.id,
        production: false,
        devReload: false,
        timeoutMs: 50,
      });
    } finally {
      console.error = origError;
    }
    expect(optRes).toBe(false);
    expect(warnings.join('\n')).toContain('warning: the first frame shows none of the Rust module\'s answers');
    expect(warnings.join('\n')).toContain('web-bake deadline');
    expect(existsSync(slowOptOut)).toBe(true);
    expect(existsSync(resolve(slowOptOut, '.gen/app.baked.plan'))).toBe(false);

    const slowElseContract = resolve(dir, 'slow-else.contract'), slowElseOut = resolve(dir, 'dist/slow-else');
    writeFileSync(slowElseContract, `${manyRoutes}component Launch\n  resource x = live() as shape string else slow()\n  view\n    text x\n`);
    mkdirSync(resolve(slowElseOut, '.gen'), { recursive: true });
    const compiledElse = run(compiler.cmd, [...compiler.pre, 'js', slowElseContract, '-o', resolve(slowElseOut, '.gen'), '--app', dir], { env: compiler.env });
    expect(compiledElse.status, compiledElse.stderr).toBe(0);
    const reqRes = run(process.execPath, ['-e', `
      import { bakeRustPlan } from ${JSON.stringify(resolve(ROOT, 'host/web-js/module.mjs'))};
      import { readManifest } from ${JSON.stringify(resolve(ROOT, 'scripts/app.mjs'))};
      const selected = readManifest(${JSON.stringify(dir)}, ${JSON.stringify(basename(dir))});
      await bakeRustPlan({
        app: ${JSON.stringify(basename(dir))},
        planFile: ${JSON.stringify(resolve(slowElseOut, '.gen/app.plan'))},
        gen: ${JSON.stringify(resolve(slowElseOut, '.gen'))},
        out: ${JSON.stringify(slowElseOut)},
        builtModule: () => ${JSON.stringify(wasmFile)},
        selected,
        runtimeAppId: selected.app.id,
        production: false,
        devReload: false,
        timeoutMs: 50,
      });
    `]);
    expect(reqRes.status).not.toBe(0);
    expect(reqRes.stderr).toContain('web-bake deadline');
    expect(existsSync(slowElseOut)).toBe(false);
  }

  // 5. `--render js` compiles `gen/server.js` from the unbaked `app.server.js` so `render=build` executes
  // 0-arg `else` sources live (initializing `self.currency = "EUR"` for `parse()` and `currency()`) and never
  // leaks unread 0-arg client-baked resources into the checkpoint, while `/client` still boots from client-baked
  // `initial` with Wasm held.
  {
    const ssrPath = resolve(dir, 'ssr-zero-arg.contract'), ssrOut = resolve(dir, 'dist/ssr-zero-arg');
    writeFileSync(ssrPath, `routes nav
  home "/"
  baked "/baked" render=build
  client "/client"

component Launch
  resource shop = liveCur() as shape string else seedCurrency()
  resource cur = currency() as shape string
  resource extra = unusedZero() as shape string
  view
    main testId="root" navigationKey=\`\${top(nav).id}\`
      for e in stack(nav) key=e.id
        column navigationKey=\`\${e.id}\`
          text \`\${e.name}:\${shop}:\${cur}\` testId="title"
          if e.name == "client"
            text extra testId="extra"
`);
    const ssrBuilt = build(dir, ssrOut, ['--contract', ssrPath, '--render', 'js', '--data', wasmFile]);
    expect(ssrBuilt.status, ssrBuilt.stdout + ssrBuilt.stderr).toBe(0);
    expect(readFileSync(resolve(ssrOut, '.gen/app.js'), 'utf8')).toContain('"seed-cur"');
    expect(readFileSync(resolve(ssrOut, '.gen/app.server.js'), 'utf8')).not.toContain('"seed-cur"');
    const bakedHtml = readFileSync(resolve(ssrOut, 'baked/index.html'), 'utf8');
    expect(bakedHtml).toContain('baked:net:EUR:EUR');
    expect(bakedHtml).not.toContain('baked:net::');

    const gate = Promise.withResolvers();
    const srv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') gate.promise.then(() => serveBuildTree(ssrOut, req, res));
      else serveBuildTree(ssrOut, req, res);
    });
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const page = await browser.newPage(), errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.route('http://127.0.0.1:9/**', () => {});
      await page.goto(`http://127.0.0.1:${srv.address().port}/client`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => globalThis.exact?.ready === true, null, { timeout: 10_000 });
      expect(await page.locator('[data-testid="title"]').textContent()).toBe('client:seed-cur:');
      expect(await page.locator('[data-testid="extra"]').textContent()).toBe('unused-zero');
      expect(errors).toEqual([]);
      await page.close();
    } finally {
      gate.resolve();
      await browser.close();
      srv.close();
    }
  }

  // 6. Store-writing fallback beside an earlier fallback leaves all fallbacks unbaked (`wait=true`) so
  // `seedCurrency()` sets `self.currency = "EUR"` before `seedWriteCur()` persists `"EUR"` to `role`.
  {
    const chainPath = resolve(dir, 'chained-store-else.contract'), chainOut = resolve(dir, 'dist/chained-store-else');
    writeFileSync(chainPath, `component Launch
  resource a = live() as shape string else seedCurrency()
  resource b = liveCur() as shape string else seedWriteCur()
  resource saved = readRole() as shape string
  view
    column
      text a testId="a"
      text b testId="b"
      text saved testId="saved"
`);
    const chainBuilt = build(dir, chainOut, ['--contract', chainPath, '--data', wasmFile]);
    expect(chainBuilt.status, chainBuilt.stdout + chainBuilt.stderr).toBe(0);
    const emitted = readFileSync(resolve(chainOut, '.gen/app.js'), 'utf8');
    expect(emitted).toContain('export const wait=true;');
    expect(emitted).not.toContain('"seed-cur"');
    const srv = createServer((req, res) => serveBuildTree(chainOut, req, res));
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const page = await browser.newPage(), errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.route('http://127.0.0.1:9/**', () => {});
      await page.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(
        () => document.querySelector('[data-testid="b"]')?.textContent === 'EUR'
          && document.querySelector('[data-testid="saved"]')?.textContent === 'EUR',
        null,
        { timeout: 10_000 },
      );
      expect(await page.locator('[data-testid="a"]').textContent()).toBe('seed-cur');
      expect(errors).toEqual([]);
      await page.close();
    } finally {
      await browser.close();
      srv.close();
    }
  }

  // 7. Explicit `notfound` (`render=client`): refused when `notfound` answers later, and boots on `/nowhere` when valid.
  {
    const nfBadPath = resolve(dir, 'nf-bad.contract'), nfBadOut = resolve(dir, 'dist/nf-bad');
    writeFileSync(nfBadPath, `routes nav
  home "/"
  slug "/:slug"
  notfound

component Launch
  resource m = markRoute(top(nav).name) as shape string
  resource shop = live() as shape string else seedNotFoundLater()
  view
    main testId="root" navigationKey=\`\${top(nav).id}\`
      for e in stack(nav) key=e.id
        column navigationKey=\`\${e.id}\`
          text m testId="m"
          text shop testId="title"
`);
    const nfBad = build(dir, nfBadOut, ['--contract', nfBadPath, '--data', wasmFile]);
    expect(nfBad.status).not.toBe(0);
    expect(nfBad.stderr).toContain('on route `notfound`');
    expect(nfBad.stderr).toContain('answers later');
    expect(existsSync(nfBadOut)).toBe(false);

    const nfGoodPath = resolve(dir, 'nf-good.contract'), nfGoodOut = resolve(dir, 'dist/nf-good');
    writeFileSync(nfGoodPath, readFileSync(nfBadPath, 'utf8').replace('seedNotFoundLater()', 'seedNotFoundNow()'));
    const nfGood = build(dir, nfGoodOut, ['--contract', nfGoodPath, '--data', wasmFile]);
    expect(nfGood.status, nfGood.stdout + nfGood.stderr).toBe(0);
    const gate = Promise.withResolvers();
    const srv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') gate.promise.then(() => serveBuildTree(nfGoodOut, req, res));
      else serveBuildTree(nfGoodOut, req, res);
    });
    await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      const homePage = await browser.newPage(), homeErrors = [];
      homePage.on('pageerror', err => homeErrors.push(err.message));
      await homePage.route('http://127.0.0.1:9/**', () => {});
      await homePage.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
      await homePage.waitForFunction(() => globalThis.exact?.ready === true, null, { timeout: 10_000 });
      expect(await homePage.locator('[data-testid="title"]').textContent()).toBe('nf-seed:home');
      expect(homeErrors).toEqual([]);
      await homePage.close();

      gate.resolve();
      const nfPage = await browser.newPage(), nfErrors = [];
      nfPage.on('pageerror', err => nfErrors.push(err.message));
      await nfPage.route('http://127.0.0.1:9/**', () => {});
      await nfPage.goto(`http://127.0.0.1:${srv.address().port}/nowhere/missing`, { waitUntil: 'domcontentloaded' });
      await nfPage.waitForFunction(
        () => document.querySelector('[data-testid="title"]')?.textContent === 'nf-seed:notfound',
        null,
        { timeout: 10_000 },
      );
      expect(nfErrors).toEqual([]);
      await nfPage.close();
    } finally {
      gate.resolve();
      await browser.close();
      srv.close();
    }
  }

  // 8. When a deferred boot retry fails (either Wasm fails to load or the fallback refuses the browser's actual
  // argument), `globalThis.exact.ready` rejects promptly instead of hanging indefinitely.
  {
    const remNowOut = resolve(dir, 'dist/rem-now');
    const failWasmSrv = createServer((req, res) => {
      if (new URL(req.url, 'http://127.0.0.1').pathname === '/rust/wasm/app.module.wasm') {
        res.writeHead(500).end('wasm broken');
      } else {
        serveBuildTree(remNowOut, req, res);
      }
    });
    await new Promise(ok => failWasmSrv.listen(0, '127.0.0.1', ok));
    const strictPath = resolve(dir, 'strict-float.contract'), strictOut = resolve(dir, 'dist/strict-float');
    writeFileSync(strictPath, `component Launch
  resource shop = live() as shape string else seedStrictFloat(sin(24 / 13))
  view
    text shop testId="title"
`);
    const strictBuilt = build(dir, strictOut, ['--contract', strictPath, '--data', wasmFile]);
    expect(strictBuilt.status, strictBuilt.stdout + strictBuilt.stderr).toBe(0);
    const strictSrv = createServer((req, res) => serveBuildTree(strictOut, req, res));
    await new Promise(ok => strictSrv.listen(0, '127.0.0.1', ok));
    const browser = await suiteBrowser();
    try {
      for (const [label, srv, pattern] of [
        ['wasm-500', failWasmSrv, /Rust module did not load|HTTP 500/],
        ['fallback-refuse', strictSrv, /browser float .* refused/],
      ]) {
        const page = await browser.newPage();
        await page.route('http://127.0.0.1:9/**', () => {});
        await page.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
        const outcome = await page.evaluate(async () => {
          const deadline = Date.now() + 5_000;
          while (!globalThis.exact?.ready && Date.now() < deadline) await new Promise(r => setTimeout(r, 10));
          if (!globalThis.exact?.ready) return { ok: false, error: 'no exact.ready' };
          try {
            await globalThis.exact.ready;
            return { ok: true };
          } catch (e) {
            return { ok: false, error: String(e?.message ?? e) };
          }
        });
        expect(outcome.ok, label).toBe(false);
        expect(outcome.error, label).toMatch(/boot refused/);
        expect(outcome.error, label).toMatch(pattern);
        await page.close();
      }
    } finally {
      await browser.close();
      failWasmSrv.close();
      strictSrv.close();
    }
  }
}, 420_000);

chromeTest('a mixed app validates Rust fallbacks at build and runs them live at launch so parse sees fallback module state', async () => {
  const dir = makeRustApp('rust-mixed-live');
  const manifest = JSON.parse(readFileSync(resolve(dir, 'app.json'), 'utf8'));
  manifest.rust.data.type = manifest.rust.data.type.replace(/::[^:]+$/, '::MixedLive');
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify(manifest, null, 2) + '\n');
  writeFileSync(resolve(dir, 'app.contract'), `component MixedLive
  resource label = tsLabel() as shape string
  resource shop = rustLive() as shape string else rustSeed()
  view
    column
      text label testId="label"
      text shop testId="shop"
`);
  writeFileSync(resolve(dir, 'app.ts'), `import type { TypeScriptAnswer, TypeScriptSources } from './app.contract.d.ts';
export const appId = ${JSON.stringify(manifest.app.id)};
export const grants = '';
const sources: TypeScriptSources = { tsLabel: () => 'ts-ready' };
export const answer: TypeScriptAnswer = (source, args, store, storage, native) => sources[source](args, store, storage, native);
`);
  writeFileSync(resolve(dir, 'data/src/lib.rs'), `use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Store, Value};
pub const RUST_SOURCES: &[&str] = &["rustLive", "rustSeed"];
#[derive(Default)]
pub struct MixedLive {
    currency: String,
    seed_calls: usize,
}
impl DataSource for MixedLive {
    fn query(&mut self, source: &str, _args: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
    fn answer(&mut self, _store: &mut Store, source: &str, _args: &[Value]) -> Result<Answer, DataError> {
        match source {
            "rustLive" => Ok(Answer::Later(Request::get("http://127.0.0.1:9/live"))),
            "rustSeed" => {
                self.seed_calls += 1;
                self.currency = "EUR".into();
                Ok(Answer::Now(Value::str("rust-seed")))
            }
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
    fn parse(&mut self, _store: &mut Store, source: &str, _args: &[Value], _outcome: Outcome) -> Result<Answer, DataError> {
        match source {
            "rustLive" => Ok(Answer::Now(Value::from(format!("net:{}:{}", self.seed_calls, self.currency)))),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
    fn grants(&self) -> &str { "net.fetch http://127.0.0.1:9\\n" }
}
`);
  const out = resolve(dir, 'dist/mixed-live'), built = build(dir, out, []);
  expect(built.status, built.stdout + built.stderr).toBe(0);
  const emitted = readFileSync(resolve(out, '.gen/app.js'), 'utf8');
  expect(emitted).toContain('export const wait=true;');
  expect(emitted).not.toContain('"rust-seed"');

  const fetchGate = Promise.withResolvers();
  const srv = createServer((req, res) => serveBuildTree(out, req, res));
  await new Promise(ok => srv.listen(0, '127.0.0.1', ok));
  const browser = await suiteBrowser();
  try {
    const page = await browser.newPage(), errors = [];
    page.on('pageerror', err => errors.push(err.message));
    await page.route('http://127.0.0.1:9/live', async route => {
      await fetchGate.promise;
      await route.abort();
    });
    await page.goto(`http://127.0.0.1:${srv.address().port}/`, { waitUntil: 'domcontentloaded' });
    await page.waitForFunction(
      () => document.querySelector('[data-testid="shop"]')?.textContent === 'rust-seed'
        && document.querySelector('[data-testid="label"]')?.textContent === 'ts-ready',
      null,
      { timeout: 10_000 },
    );
    fetchGate.resolve();
    await page.waitForFunction(
      () => document.querySelector('[data-testid="shop"]')?.textContent === 'net:1:EUR',
      null,
      { timeout: 10_000 },
    );
    expect(errors).toEqual([]);
    await page.close();
  } finally {
    fetchGate.resolve();
    await browser.close();
    srv.close();
  }
}, 300_000);
