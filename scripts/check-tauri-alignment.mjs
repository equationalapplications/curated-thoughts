#!/usr/bin/env node
/**
 * Tauri npm<->crate alignment probe (#307).
 *
 * PR-CI never runs tauri-action — `release.yml` is the only place the npm
 * <-> crate Tauri alignment check executes, so a green PR could still ship a
 * broken release tag. v3.10.3 shipped with zero assets through exactly this
 * class (PRs #301 / #306 fixed it after the fact); #306's recurrence guard
 * only pins dependabot majors, it does not check the tree.
 *
 * This script is the fast, near-free pre-merge gate: no Rust toolchain, no
 * bundle build, no network, no secrets. It validates:
 *
 *   1. `src-tauri/tauri.conf.json` parses and carries the identity fields.
 *   2. Every `bundle.icon` path exists on disk under `src-tauri/`.
 *   3. Every `bundle.resources` path exists on disk under `src-tauri/`
 *      (array, object, or string forms).
 *   4. Every `bundle.externalBin` entry is a safe relative path under
 *      `src-tauri/` whose parent directory exists. The target-triple
 *      -suffixed binaries are build outputs (see `src-tauri/binaries/.gitignore`),
 *      so their absence at PR time is expected and only reported as INFO.
 *   5. For each `@tauri-apps/*` npm dependency (except `@tauri-apps/cli`),
 *      the mapped `tauri`/`tauri-plugin-*` crate's EXACT version in the
 *      committed `Cargo.lock` has the same MAJOR as the npm declared range.
 *      A major mismatch is the class that ships zero-asset releases.
 *      npm packages whose crate is not in the lockfile are WARN-only
 *      (possible core plugin, not an alignment failure).
 *
 * Run: node scripts/check-tauri-alignment.mjs
 * Exits 0 when every hard check passes, 1 otherwise.
 */
import { existsSync, readFileSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve } from 'node:path';

const SRC_DIR = 'src-tauri';
const confPath = join(SRC_DIR, 'tauri.conf.json');

let failures = 0;
let warnings = 0;

function fail(msg) {
  failures += 1;
  console.log(`FAIL  ${msg}`);
}
function warn(msg) {
  warnings += 1;
  console.log(`WARN  ${msg}`);
}
function pass(msg) {
  console.log(`pass  ${msg}`);
}

/** Major of a semver range like "^2.8.4", "~2.7.0", "2", ">=2 <3". */
function majorOf(range) {
  const m = /^[\^~>=< ]*(\d+)/.exec(String(range).trim());
  return m ? Number(m[1]) : null;
}

/** Exact versions from the committed Cargo.lock: { name: version }. */
function lockfileVersions() {
  const map = {};
  const text = readFileSync('Cargo.lock', 'utf8');
  const re = /\[\[package\]\]\r?\nname = "([^"]+)"\r?\nversion = "([^"]+)"/g;
  for (const m of text.matchAll(re)) {
    if (!(m[1] in map)) map[m[1]] = m[2];
  }
  return map;
}

/** Declared [dependencies] names from src-tauri/Cargo.toml. */
function declaredCrateNames() {
  const names = new Set();
  let inDeps = false;
  for (const line of readFileSync(join(SRC_DIR, 'Cargo.toml'), 'utf8').split(/\r?\n/)) {
    if (/^\[/.test(line)) {
      inDeps = line === '[dependencies]';
      continue;
    }
    if (inDeps) {
      const m = /^([A-Za-z0-9_-]+)\s*=/.exec(line);
      if (m) names.add(m[1]);
    }
  }
  return names;
}

// --- 1. tauri.conf.json parses + identity -----------------------------------
if (!existsSync(confPath)) {
  fail(`${confPath} does not exist`);
  console.log('\nAlignment probe: 1 failure, 0 warnings — exiting 1');
  process.exit(1);
}
let conf;
try {
  conf = JSON.parse(readFileSync(confPath, 'utf8'));
  pass(`${confPath} parses as JSON`);
} catch (e) {
  fail(`${confPath} is not valid JSON: ${e.message}`);
  console.log('\nAlignment probe: 1 failure, 0 warnings — exiting 1');
  process.exit(1);
}
for (const field of ['productName', 'identifier']) {
  if (typeof conf[field] === 'string' && conf[field].length > 0) {
    pass(`identity field "${field}" = "${conf[field]}"`);
  } else {
    fail(`identity field "${field}" missing/empty in tauri.conf.json`);
  }
}

const bundle = conf.bundle ?? {};
const srcAbs = resolve(SRC_DIR);

/** Resolve a bundle path against src-tauri/, rejecting escapes. */
function safeUnderSrcTauri(entry) {
  if (typeof entry !== 'string' || entry.length === 0) return null;
  if (isAbsolute(entry)) return null;
  const abs = resolve(join(SRC_DIR, entry));
  if (!abs.startsWith(srcAbs + '/')) return null;
  return abs;
}

// --- 2. bundle.icon existence -----------------------------------------------
const iconRaw = bundle.icon ?? [];
const icons = typeof iconRaw === 'string' ? [iconRaw] : iconRaw;
if (!Array.isArray(icons)) {
  fail(`bundle.icon has an unexpected form (${typeof icons}) — probe covers string and array forms`);
} else if (icons.length === 0) {
  warn('bundle.icon is empty — releases would ship without an app icon');
} else {
  for (const icon of icons) {
    const abs = safeUnderSrcTauri(icon);
    if (abs === null) {
      fail(`bundle.icon entry "${icon}" is not a relative path under src-tauri/`);
    } else if (existsSync(abs)) {
      pass(`icon exists: ${icon}`);
    } else {
      fail(`icon MISSING: src-tauri/${icon}`);
    }
  }
}

// --- 3. bundle.resources existence ------------------------------------------
// Tauri v2 forms: array of source globs, a single source string, or a map
// { sourceGlob: targetDir } — in the map form the KEYS are the sources (the
// values are destinations), so existence is checked on the keys.
const resources = bundle.resources ?? [];
const resList = typeof resources === 'string'
  ? [resources]
  : Array.isArray(resources)
    ? resources
    : Object.keys(resources ?? {});
if (resList.length === 0) {
  pass('bundle.resources is empty (nothing to verify)');
} else {
  for (const res of resList) {
    const abs = safeUnderSrcTauri(res);
    if (abs === null) {
      fail(`bundle.resources entry "${res}" is not a relative path under src-tauri/`);
    } else if (existsSync(abs)) {
      pass(`resource exists: ${res}`);
    } else {
      fail(`resource MISSING: src-tauri/${res}`);
    }
  }
}

// --- 4. bundle.externalBin shape --------------------------------------------
const externalBin = bundle.externalBin ?? [];
for (const entry of externalBin) {
  const abs = safeUnderSrcTauri(entry);
  if (abs === null) {
    fail(`bundle.externalBin entry "${entry}" is not a relative path under src-tauri/`);
    continue;
  }
  if (!existsSync(dirname(abs))) {
    fail(`externalBin parent dir MISSING: src-tauri/${dirname(entry)}`);
    continue;
  }
  pass(`externalBin "${entry}" resolves under an existing src-tauri/ directory`);
  // Suffixed variants (<name>-<target-triple>) are build outputs, gitignored
  // (src-tauri/binaries/.gitignore) — absent at PR time is EXPECTED. Only an
  // unsuffixed base binary sitting in-tree would be a mistake worth flagging.
  if (existsSync(abs)) {
    warn(`externalBin base file present in-tree without target-triple suffix: src-tauri/${entry} (expected form is ${entry}-<target-triple>)`);
  } else {
    console.log(`info  externalBin "${entry}" has no in-tree base binary — target-suffixed variants are build outputs (expected, see src-tauri/binaries/.gitignore)`);
  }
}
if (externalBin.length === 0) {
  warn('bundle.externalBin is empty — the MCP sidecar would not be bundled');
}

// --- 5. npm <-> crate major alignment ---------------------------------------
const pkg = JSON.parse(readFileSync('package.json', 'utf8'));
const lock = lockfileVersions();
const crates = declaredCrateNames();

const npmTauri = { ...pkg.dependencies, ...pkg.devDependencies };
const tauriPkgs = Object.entries(npmTauri).filter(([name]) => name.startsWith('@tauri-apps/'));
if (!tauriPkgs.some(([name]) => name === '@tauri-apps/cli')) {
  warn('package.json has no @tauri-apps/cli devDependency — pnpm tauri build would fail');
}

for (const [npmName, range] of tauriPkgs) {
  if (npmName === '@tauri-apps/cli') continue; // npm-only tool, no crate counterpart
  const npmMajor = majorOf(range);
  if (npmMajor === null) {
    fail(`cannot parse major from package.json range "${range}" for ${npmName}`);
    continue;
  }
  // @tauri-apps/api -> tauri ; @tauri-apps/plugin-X -> tauri-plugin-X
  const crateName = npmName === '@tauri-apps/api' ? 'tauri' : `tauri-${npmName.slice('@tauri-apps/'.length)}`;
  const crateVersion = lock[crateName];
  if (crateVersion === undefined) {
    warn(`${npmName}@${range} maps to crate "${crateName}" which is not in Cargo.lock (possible core plugin — not an alignment failure, review when adding the crate)`);
    continue;
  }
  const crateMajor = Number(crateVersion.split('.')[0]);
  if (npmMajor !== crateMajor) {
    fail(`${npmName}@${range} (major ${npmMajor}) vs Cargo.lock ${crateName} ${crateVersion} (major ${crateMajor}) — MAJOR MISMATCH, the zero-asset release class`);
  } else if (crates.has(crateName)) {
    pass(`${npmName}@${range} aligns with Cargo.lock ${crateName} ${crateVersion}`);
  } else {
    // Version agrees, but the crate is only a transitive dependency.
    warn(`${npmName}@${range} aligns with lockfile ${crateName} ${crateVersion}, but ${crateName} is not declared in src-tauri/Cargo.toml [dependencies] (transitive/core-provided)`);
  }
}

// --- summary ----------------------------------------------------------------
console.log(`\nAlignment probe: ${failures} failure(s), ${warnings} warning(s)`);
if (failures > 0) {
  console.log('Alignment probe FAILED — fix the FAIL lines above before merging.');
  process.exit(1);
}
console.log('Alignment probe PASSED.');
