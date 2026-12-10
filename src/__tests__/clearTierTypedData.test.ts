import { vi, describe, it, expect, beforeEach } from 'vitest';

// Fixture pattern mirrors applyOntologyChange.test.ts: mock the wiki package,
// the Tauri core/event modules, and the wiki adapter so we can capture every
// command invocation and SQL statement `clearTierTypedData` (via
// `applyOntologyChange`) sends.
//
// Issue #451 (spec §4.1, ruling Q1): the typed-data clear itself no longer
// rides raw SQL — `clearTierTypedData` invokes the Rust command
// `wiki_clear_tier_typed_data` (one BEGIN IMMEDIATE transaction Rust-side:
// vocab-skip UPDATEs, skew-safe bump, one full-row outbox Update per changed
// row with explicit-null `okf_type` and replayed carry fields). What this
// file pins on the TS side is therefore THE COMMAND PATH (one invoke per
// tier, entity id argument correct), the LOCAL-ONLY edge delete (ruling Q3),
// the vocab-skip BEHAVIOR (store simulation through the mocked command), and
// the Rust↔TS KIND_VOCAB drift guard. Payload parity and the NOT IN posture
// are pinned by the command's own Rust unit tests
// (`src-tauri/src/db/tier_switch_clear.rs`).
const { setOntologyManifest, runOntologyBackfill, wikiAdapterRunAsync, wikiAdapterRunQueued, tauriInvoke } =
  vi.hoisted(() => ({
    setOntologyManifest: vi.fn().mockResolvedValue(undefined),
    runOntologyBackfill: vi.fn().mockResolvedValue({ remaining: 0, typed: 0, scanned: 0 }),
    wikiAdapterRunAsync: vi.fn().mockResolvedValue({ changes: 0, lastInsertRowId: 0 }),
    wikiAdapterRunQueued: vi.fn((op: () => Promise<unknown>) => op()),
    tauriInvoke: vi.fn((cmd: string, _args?: Record<string, unknown>): Promise<unknown> => {
      void _args; // consumed: ESLint no-unused-vars does not exempt underscore names (CodeRabbit CI fold)
      if (cmd === 'get_workspace_id') {
        return Promise.resolve('tier_working::abc123deadbeef01');
      }
      return Promise.resolve(undefined);
    }),
  }));

vi.mock('@equationalapplications/react-llm-wiki', () => ({
  createWiki: vi.fn().mockReturnValue({
    setup: vi.fn().mockResolvedValue(undefined),
    setOntologyManifest,
    runOntologyBackfill,
  }),
  WikiBusyError: class WikiBusyError extends Error {},
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: tauriInvoke,
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock('../lib/wikiAdapter', () => ({
  tauriWikiAdapter: { runAsync: wikiAdapterRunAsync },
  runQueued: wikiAdapterRunQueued,
}));

vi.mock('../hooks/useWikiStatus', () => ({
  useWikiStatus: vi.fn(),
}));

import {
  initWorkspaceId,
  applyOntologyChange,
  __resetOntologySelectionForTests,
  KIND_VOCAB,
} from '../lib/wiki';

// Captured `wiki_clear_tier_typed_data` invocations (the command path that
// replaced the raw-SQL UPDATE pair).
function clearCommandCalls(): { entityId: string }[] {
  return tauriInvoke.mock.calls
    .filter((c) => c[0] === 'wiki_clear_tier_typed_data')
    .map((c) => (c[1] ?? {}) as { entityId: string });
}

describe('clearTierTypedData rides the Rust command (issue #451, ruling Q1)', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('one wiki_clear_tier_typed_data invoke per tier, entity-scoped; NO raw-SQL okf_type UPDATE through the adapter', async () => {
    await applyOntologyChange('schema-software-org');

    const calls = clearCommandCalls();
    expect(calls.length).toBeGreaterThan(0);
    for (const { entityId } of calls) {
      expect(entityId).toMatch(/^tier_(fact|wisdom|working::)/);
    }
    // The adapter sees ONLY the local-only edge delete — the typed-data
    // clear moved Rust-side (no `SET okf_type` statement may pass through
    // the adapter anymore, in any shape).
    const adapterSql = wikiAdapterRunAsync.mock.calls
      .filter((c) => typeof c[0] === 'string')
      .map((c) => c[0] as string);
    expect(adapterSql.length).toBeGreaterThan(0);
    for (const sql of adapterSql) {
      expect(sql).not.toMatch(/okf_type/i);
    }
  });

  it('switch away and back: the command runs on BOTH switches, once per tier each', async () => {
    await applyOntologyChange('schema-software-org');
    const first = clearCommandCalls();
    expect(first.length).toBeGreaterThan(0);

    await applyOntologyChange('schema-org');
    const all = clearCommandCalls();
    expect(all.length).toBeGreaterThan(first.length);
    for (const { entityId } of all) {
      expect(entityId).toMatch(/^tier_(fact|wisdom|working::)/);
    }
  });

  it('the clear rides the adapter operation queue, not a bare invoke (T4 fold M2)', async () => {
    // The command runs its own BEGIN IMMEDIATE transaction Rust-side. A
    // bare invoke could nest that transaction inside an open engine
    // `withTransactionAsync` (BEGIN … awaits … COMMIT over IPC on the
    // shared connection) — SQLite rejects nested BEGIN, and the failure
    // would land on the rollback path. The mock's runQueued is a
    // pass-through that RECORDS the wrapper, so this asserts the ROUTING;
    // true serialization is enforced by the real queue (wikiAdapter.ts).
    await applyOntologyChange('schema-software-org');

    const calls = clearCommandCalls();
    expect(calls.length).toBeGreaterThan(0);
    // Routing is 1:1 — every command invocation was wrapped by the queue
    // (T4 m5 fold: the previous second assertion compared the same mock
    // against itself and could not fail; dropped).
    expect(wikiAdapterRunQueued).toHaveBeenCalledTimes(calls.length);
  });
});

describe('clearTierTypedData vocab-skip behavior (T4/Q6 AS FOLDED, via the command)', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('command invoked per tier on both switches; the mock store applies the skip the Rust tests own', async () => {
    // NOTE ON COVERAGE (T1.5 rung-3 fold): this mock REIMPLEMENTS the
    // vocab-skip mutation — the REAL skip behavior is owned by the Rust
    // unit tests in `src-tauri/src/db/tier_switch_clear.rs` (the NOT IN
    // predicate lives there). What this test owns on the TS side is the
    // COMMAND CONTRACT: one `wiki_clear_tier_typed_data` invoke per tier
    // per switch, entity id passed through, on both switch directions.
    // Simulate the Rust command as a real store: vocab-slug rows survive
    // (the KIND_VOCAB skip — the Q6 fold), non-vocab rows are nulled. The
    // same mutation logic the Rust unit tests pin runs here against the
    // TS-side KIND_VOCAB export.
    const rows: { table: string; entity: string; okf_type: string | null }[] = [
      { table: 'entries', entity: 'tier_fact', okf_type: 'rule' },
      { table: 'entries', entity: 'tier_fact', okf_type: 'Person' },
      { table: 'tasks', entity: 'tier_fact', okf_type: 'lesson' },
    ];
    tauriInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'get_workspace_id') {
        return 'tier_working::abc123deadbeef01';
      }
      if (cmd === 'wiki_clear_tier_typed_data') {
        const entity = String(args?.entityId);
        for (const r of rows) {
          if (r.entity === entity && r.okf_type !== null && !KIND_VOCAB.includes(r.okf_type as never))
            r.okf_type = null;
        }
        return { cleared_entries: [], cleared_tasks: [] };
      }
      return undefined;
    });

    // Default selection is 'schema-org'; switch away then back.
    await applyOntologyChange('schema-software-org');
    await applyOntologyChange('schema-org');

    const rule = rows.find((r) => r.okf_type === 'rule');
    expect(rule?.table).toBe('entries');
    const lesson = rows.find((r) => r.okf_type === 'lesson');
    expect(lesson?.table).toBe('tasks');
    // Ontology slug was cleared on the first switch.
    expect(rows.every((r) => r.okf_type !== 'Person')).toBe(true);
  });
});

describe('edge delete stays frontend-side and local-only (ruling Q3, issue #451)', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('edge delete is unchanged: entity-wide DELETE with no selective retention, and the only adapter write', async () => {
    await applyOntologyChange('schema-software-org');

    const deletes = wikiAdapterRunAsync.mock.calls.filter(
      (c) => typeof c[0] === 'string' && c[0].includes('DELETE FROM'),
    );
    expect(deletes.length).toBeGreaterThan(0);
    for (const [sql, params] of deletes) {
      expect(sql).toBe('DELETE FROM llm_wiki_edges WHERE entity_id = ?');
      expect(params).toEqual([expect.stringMatching(/^tier_/)]);
    }
    // Local-only BY CONSTRUCTION (ruling Q3 — commit.rs "No outbox rows:
    // edges are not replicated"): the edge delete rides the raw adapter
    // (`wiki_run`) path, which never emits an outbox row — the exact
    // mechanism that made the typed-data clear diverge (spec D1) is
    // deliberately the mechanism that keeps the edge delete local. The
    // switch flow adds exactly ONE command (`wiki_clear_tier_typed_data`);
    // no other edge write is introduced on this path (T4 m6 fold: a
    // reject-list of invented command names cannot fail, so it was
    // dropped — the real guard is the switchFlow shape asserted above and
    // the DELETE statement shape below).
  });
});

// F1 (ladder c3, spec §E test-plan item 15): the TypeScript KIND_VOCAB must
// equal the Rust `pub const KIND_VOCAB` in `src-tauri/src/wisdom_match.rs`,
// IN ORDER. We parse the Rust source at test time (no runtime export exists),
// so adding/removing a slug on either side alone fails here. The Rust command
// (`wiki_clear_tier_typed_data`) consumes the SAME Rust const, so this guard
// also pins the command's skip list.
describe('Rust↔TS KIND_VOCAB drift guard (spec test-plan item 15)', () => {
  it('KIND_VOCAB matches the Rust KIND_VOCAB from wisdom_match.rs', async () => {
    const fs = await import('node:fs');
    const path = await import('node:path');
    const rustPath = path.resolve(import.meta.dirname, '../../src-tauri/src/wisdom_match.rs');
    const src = fs.readFileSync(rustPath, 'utf8');
    const m = /pub const KIND_VOCAB: &\[&str\] = &\[([\s\S]*?)\];/.exec(src);
    expect(m, 'KIND_VOCAB const found in wisdom_match.rs').toBeTruthy();
    const parsed = [...m![1].matchAll(/"([^"]+)"/g)].map((s) => s[1]);
    expect(parsed.length, 'at least one slug parsed').toBeGreaterThan(0);
    expect(parsed).toEqual([...KIND_VOCAB]);
  });
});

// F1 (Fable T4 whole-PR review, spec test-plan item 15 rollback case): a
// mid-switch `runOntologyBackfill` REJECTION must (a) issue NO further
// typed-data clear after the failure (no re-clear on rollback) — in ANY
// shape: the command invocation OR any raw-SQL okf_type-to-NULL statement
// through the adapter — (b) leave a kept kind row holding its slug, and
// (c) leave the edge DELETE already issued (edges-cleared outcome, per the
// Q6 folded branch).
//
// COVERAGE NOTE (T1.5 rung-3 fold): the rollback-event ordering asserted
// here is the TS-side contract (clear → delete → backfill → no re-clear).
// The Rust unit tests own the command's internals; the rung-2 VERIFIED
// gap that backfill re-typing emits NO events is an owner-ruling hold
// point (LEDGER "OPEN QUESTION" — now RULED Q4, msg 1580411241766199329;
// see spec §10 Errata E1), not covered by mocks here.
//
// GREEN-BY-CONSTRUCTION DISCLOSURE: the catch block (wiki.ts) rolls back via
// `setOntologyManifest` + backfill only and never re-clears, so this test
// passes against the current code — it stays worth having because any
// re-clear after the failure (through `wiki_clear_tier_typed_data` OR any
// raw-SQL okf_type-to-NULL shape) is logged via the mocks' detection and
// applied by the store simulation, so assertions (a)/(b) genuinely fail on
// that regression.
describe('mid-switch backfill failure rollback (F1, Fable T4)', () => {
  // Repeat the sibling describe's setup: this describe must not inherit the
  // previous describe's ontology selection (Fable delta F3).
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('rollback never re-clears: no typed-data clear after the failure, kind row survives, edges already deleted', async () => {
    // Order log across BOTH mocks: every adapter call, every command call,
    // and every backfill call appends an event, so "no clear after the
    // failure" is checkable across BOTH shapes.
    const events: { kind: 'clear' | 'delete' | 'backfill' }[] = [];
    const rows: { table: string; entity: string; okf_type: string | null }[] = [
      { table: 'entries', entity: 'tier_fact', okf_type: 'rule' },
      { table: 'entries', entity: 'tier_fact', okf_type: 'Person' },
    ];
    tauriInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'get_workspace_id') {
        return 'tier_working::abc123deadbeef01';
      }
      if (cmd === 'wiki_clear_tier_typed_data') {
        events.push({ kind: 'clear' });
        const entity = String(args?.entityId);
        for (const r of rows) {
          if (r.entity === entity && r.okf_type !== null && !KIND_VOCAB.includes(r.okf_type as never))
            r.okf_type = null;
        }
        return { cleared_entries: [], cleared_tasks: [] };
      }
      return undefined;
    });
    wikiAdapterRunAsync.mockImplementation(async (sql: string, params: unknown[] = []) => {
      if (typeof sql === 'string' && sql.startsWith('DELETE FROM')) {
        events.push({ kind: 'delete' });
        return { changes: 0, lastInsertRowId: 0 };
      }
      // ANY-SHAPE DETECTION (fable-confirm F6; final delta F6; final2 F5,
      // extended for #451): log a clear event for ANY okf_type-to-NULL
      // statement through the adapter — a LITERAL-NULL shape
      // (`/okf_type\s*=\s*NULL/i`, whatever its WHERE shape or literal
      // case) AND the parameter-bound shape (`okf_type = ?` with a null
      // param, the form kind_retag.rs uses) — so a raw-SQL re-clear
      // regression after the command migration is DETECTED (event logged →
      // the zero-events assertion below can fail) even if not applied.
      const paramNull =
        /okf_type\s*=\s*\?/.test(sql) && params.some((p) => p === null || p === undefined);
      if (/okf_type\s*=\s*NULL/i.test(sql) || paramNull) {
        events.push({ kind: 'clear' });
      }
      return { changes: 0, lastInsertRowId: 0 };
    });
    let backfillCalls = 0;
    runOntologyBackfill.mockImplementation(async () => {
      backfillCalls += 1;
      events.push({ kind: 'backfill' });
      if (backfillCalls === 1) throw new Error('backfill blew up mid-switch');
      // Later calls (the rollback's own backfill) succeed normally.
      return { remaining: 0, typed: 0, scanned: 0 };
    });

    await expect(applyOntologyChange('schema-software-org')).rejects.toThrow(
      'backfill blew up mid-switch',
    );

    const firstBackfill = events.findIndex((e) => e.kind === 'backfill');
    expect(firstBackfill, 'the mocked backfill must have been called').toBeGreaterThan(-1);
    const firstDelete = events.findIndex((e) => e.kind === 'delete');
    // (c) the edge DELETE was issued BEFORE the failure.
    expect(firstDelete, 'edge DELETE issued before the failure').toBeGreaterThan(-1);
    expect(firstDelete).toBeLessThan(firstBackfill);
    // (a) NO typed-data clear runs after the failure — the catch block must
    // not re-clear during rollback, in ANY shape (the command invocation via
    // the invoke mock, or any okf_type-to-NULL SQL through the adapter via
    // the any-shape detection above).
    const clearsAfterFailure = events
      .slice(firstBackfill + 1)
      .filter((e) => e.kind === 'clear').length;
    expect(clearsAfterFailure).toBe(0);
    // (b) the kept kind row still holds its slug.
    expect(rows.find((r) => r.entity === 'tier_fact' && r.table === 'entries')?.okf_type).toBe(
      'rule',
    );
    // The ontology slug row was cleared by the forward pass before failing.
    expect(rows.every((r) => r.okf_type !== 'Person')).toBe(true);
  });
});

// 3-3 CYCLE-1 FOLD M1 (issue #451 / PR #485): a failure in the tier's edge
// DELETE — which now runs AFTER the tier is registered in `clearedTiers`
// (the M1 split) — must still roll that tier back: the clear already
// committed and emitted replicating events, so the tier cannot be skipped
// by the catch block's rollback loop. This is the exact gap M1 closed; the
// test fails the FIRST tier's DELETE and asserts the rollback reaches it.
describe('edge-delete failure rollback (3-3 cycle-1 fold M1)', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('a DELETE failure after the command still rolls the cleared tier back', async () => {
    const clearedEntities: string[] = [];
    tauriInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === 'get_workspace_id') {
        return 'tier_working::abc123deadbeef01';
      }
      if (cmd === 'wiki_clear_tier_typed_data') {
        clearedEntities.push(String(args?.entityId));
        return { cleared_entries: [], cleared_tasks: [] };
      }
      return undefined;
    });
    let deletes = 0;
    wikiAdapterRunAsync.mockImplementation(async (sql: string) => {
      if (typeof sql === 'string' && sql.startsWith('DELETE FROM')) {
        deletes += 1;
        if (deletes === 1) throw new Error('edge delete failed');
        return { changes: 0, lastInsertRowId: 0 };
      }
      return { changes: 0, lastInsertRowId: 0 };
    });

    await expect(applyOntologyChange('schema-software-org')).rejects.toThrow(
      'edge delete failed',
    );

    // The first tier was cleared (command ran), its DELETE failed — and it
    // WAS registered for rollback: the catch block re-applies the PRIOR
    // manifest (schema-org, strict) for tier_fact and re-runs backfill.
    expect(clearedEntities[0]).toBe('tier_fact');
    const rollbackCalls = setOntologyManifest.mock.calls.filter(
      (c) => c[0] === 'tier_fact' && c[2]?.mode === 'strict',
    );
    expect(
      rollbackCalls.length,
      'rollback must reach the tier whose DELETE failed',
    ).toBeGreaterThan(0);
    expect(runOntologyBackfill).toHaveBeenCalled();
  });
});
