import { vi, describe, it, expect, beforeEach } from 'vitest';

// Fixture pattern mirrors applyOntologyChange.test.ts: mock the wiki package,
// the Tauri core/event modules, and the wiki adapter so we can capture every
// SQL statement + param list `clearTierTypedData` (via `applyOntologyChange`)
// sends.
const { setOntologyManifest, runOntologyBackfill, wikiAdapterRunAsync } = vi.hoisted(() => ({
  setOntologyManifest: vi.fn().mockResolvedValue(undefined),
  runOntologyBackfill: vi.fn().mockResolvedValue({ remaining: 0, typed: 0, scanned: 0 }),
  wikiAdapterRunAsync: vi.fn().mockResolvedValue({ changes: 0, lastInsertRowId: 0 }),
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
  invoke: vi.fn((cmd: string) => {
    if (cmd === 'get_workspace_id') {
      return Promise.resolve('tier_working::abc123deadbeef01');
    }
    return Promise.resolve(undefined);
  }),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock('../lib/wikiAdapter', () => ({
  tauriWikiAdapter: { runAsync: wikiAdapterRunAsync },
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

// Captured UPDATE statements for one table ('entries' | 'tasks') across all tiers.
function updateStatements(table: 'entries' | 'tasks'): { sql: string; params: unknown[] }[] {
  return wikiAdapterRunAsync.mock.calls
    .filter((c) => typeof c[0] === 'string' && c[0].includes(`UPDATE llm_wiki_${table} SET okf_type = NULL`))
    .map((c) => ({ sql: c[0] as string, params: c[1] as unknown[] }));
}

describe('clearTierTypedData vocab-skip (T4, spec Q6 AS FOLDED)', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('entries + tasks UPDATEs exclude exactly the four KIND_VOCAB slugs via NOT IN placeholders', async () => {
    await applyOntologyChange('schema-software-org');

    for (const table of ['entries', 'tasks'] as const) {
      const stmts = updateStatements(table);
      expect(stmts.length).toBeGreaterThan(0);
      for (const { sql, params } of stmts) {
        expect(sql).toMatch(/AND okf_type NOT IN \(\?, \?, \?, \?\)$/);
        // No vocab values interpolated into SQL text — they ride as params.
        expect(sql).not.toMatch(/'(rule|decision|lesson|trap)'/);
        expect(params.slice(-4)).toEqual(['rule', 'decision', 'lesson', 'trap']);
        expect(params[0]).toMatch(/^tier_(fact|wisdom|working::)/);
      }
    }
  });

  it('non-vocab okf_type values still clear under the WHERE predicate', async () => {
    await applyOntologyChange('schema-software-org');

    const stmts = updateStatements('entries');
    expect(stmts.length).toBeGreaterThan(0);
    for (const { sql, params } of stmts) {
      // Full WHERE clause: entity-scoped, skips NULL rows, skips the four vocab
      // slugs only. `fact`, `handoff`, ontology slugs (`Person`, ...) and any
      // other value fall through to the clear.
      expect(sql).toBe(
        'UPDATE llm_wiki_entries SET okf_type = NULL ' +
          'WHERE entity_id = ? AND okf_type IS NOT NULL ' +
          'AND okf_type NOT IN (?, ?, ?, ?)',
      );
      expect(params).toEqual([expect.stringMatching(/^tier_/), 'rule', 'decision', 'lesson', 'trap']);
    }
  });

  it('edge delete is unchanged: entity-wide DELETE with no selective retention', async () => {
    await applyOntologyChange('schema-software-org');

    const deletes = wikiAdapterRunAsync.mock.calls.filter(
      (c) => typeof c[0] === 'string' && c[0].includes('DELETE FROM'),
    );
    expect(deletes.length).toBeGreaterThan(0);
    for (const [sql, params] of deletes) {
      expect(sql).toBe('DELETE FROM llm_wiki_edges WHERE entity_id = ?');
      expect(params).toEqual([expect.stringMatching(/^tier_/)]);
    }
  });

  it('switch away and back: a kept kind row still holds its okf_type', async () => {
    // Simulate the adapter as a real store: vocab-slug rows survive the UPDATE
    // (the NOT IN clause excludes them), non-vocab rows are nulled.
    const rows: { table: string; entity: string; okf_type: string | null }[] = [
      { table: 'entries', entity: 'tier_fact', okf_type: 'rule' },
      { table: 'entries', entity: 'tier_fact', okf_type: 'Person' },
      { table: 'tasks', entity: 'tier_fact', okf_type: 'lesson' },
    ];
    wikiAdapterRunAsync.mockImplementation(async (sql: string, params: unknown[] = []) => {
      // Apply BOTH shapes: the new vocab-skip UPDATE (WHERE ... NOT IN) and
      // the OLD unconditional UPDATE (`WHERE entity_id = ? AND okf_type IS
      // NOT NULL`, pre-T4). Under the old code the new shape never matched
      // but the old one did — so a RED run genuinely nulls a kind row and
      // the GREEN run guards the vocab-skip regression (F3, ladder c3).
      const vocabSkip = /UPDATE llm_wiki_(entries|tasks) SET okf_type = NULL WHERE entity_id = \? AND okf_type IS NOT NULL AND okf_type NOT IN \(\?, \?, \?, \?\)/.exec(
        sql,
      );
      const oldShape =
        vocabSkip ??
        /UPDATE llm_wiki_(entries|tasks) SET okf_type = NULL WHERE entity_id = \? AND okf_type IS NOT NULL$/.exec(
          sql,
        );
      if (oldShape) {
        const table = oldShape[1];
        const entity = String(params[0]);
        const vocab = vocabSkip ? params.slice(1).map(String) : [];
        for (const r of rows) {
          if (r.table === table && r.entity === entity && r.okf_type !== null && !vocab.includes(r.okf_type))
            r.okf_type = null;
        }
      }
      return { changes: 0, lastInsertRowId: 0 };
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

// F1 (ladder c3, spec §E test-plan item 15): the TypeScript KIND_VOCAB must
// equal the Rust `pub const KIND_VOCAB` in `src-tauri/src/wisdom_match.rs`,
// IN ORDER. We parse the Rust source at test time (no runtime export exists),
// so adding/removing a slug on either side alone fails here.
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
// mid-switch `runOntologyBackfill` REJECTION must (a) make the catch block
// issue NO further `SET okf_type = NULL` (no re-clear on rollback), (b) leave
// a kept kind row holding its slug, and (c) leave the edge DELETE already
// issued (edges-cleared outcome, per the Q6 folded branch).
//
// GREEN-BY-CONSTRUCTION DISCLOSURE: the catch block (wiki.ts:217) rolls back
// via `setOntologyManifest` + backfill only and never re-clears, so this test
// passes against the current code — it stays worth having because any
// re-clear after the failure (through `clearTierTypedData`'s vocab-skip shape
// OR the old unconditional shape) is logged via the mock's regex detection
// and applied by the dual-shape mock, so assertions (a)/(b)
// genuinely fail on that regression.
describe('mid-switch backfill failure rollback (F1, Fable T4)', () => {
  // Repeat the sibling describe's setup: this describe must not inherit the
  // previous describe's ontology selection (Fable delta F3).
  beforeEach(async () => {
    vi.clearAllMocks();
    __resetOntologySelectionForTests();
    await initWorkspaceId('/Users/foo/Vault');
  });

  it('rollback never re-clears: no okf_type UPDATE after the failure, kind row survives, edges already deleted', async () => {
    // Order log across BOTH mocks: every adapter call and every backfill
    // call appends an event, so "no clear after the failure" is checkable.
    const events: { kind: 'clear' | 'delete' | 'backfill' }[] = [];
    const rows: { table: string; entity: string; okf_type: string | null }[] = [
      { table: 'entries', entity: 'tier_fact', okf_type: 'rule' },
      { table: 'entries', entity: 'tier_fact', okf_type: 'Person' },
    ];
    wikiAdapterRunAsync.mockImplementation(async (sql: string, params: unknown[] = []) => {
      if (typeof sql === 'string' && sql.startsWith('DELETE FROM')) {
        events.push({ kind: 'delete' });
        return { changes: 0, lastInsertRowId: 0 };
      }
      // ANY-SHAPE DETECTION (fable-confirm F6; final delta F6; final2 F5):
      // log a clear event for ANY okf_type-to-NULL statement — any
      // LITERAL-NULL shape (`/okf_type\s*=\s*NULL/i`, whatever its WHERE
      // shape or literal case) AND the parameter-bound shape
      // (`okf_type = ?` with a null param, the form kind_retag.rs uses) —
      // so a THIRD-shape re-clear is DETECTED (event logged → the
      // zero-events assertion below can fail) even if not applied.
      const paramNull =
        /okf_type\s*=\s*\?/.test(sql) && params.some((p) => p === null || p === undefined);
      if (/okf_type\s*=\s*NULL/i.test(sql) || paramNull) {
        events.push({ kind: 'clear' });
      }
      // DUAL-SHAPE mock (mirrors the sibling test at :128-132, ladder c3 F3):
      // BOTH the new vocab-skip UPDATE and the OLD unconditional UPDATE
      // mutate rows — the exact-shape regexes govern ROW MUTATION only.
      const vocabSkip =
        /UPDATE llm_wiki_(entries|tasks) SET okf_type = NULL WHERE entity_id = \? AND okf_type IS NOT NULL AND okf_type NOT IN \(\?, \?, \?, \?\)/.exec(
          sql,
        );
      const oldShape =
        vocabSkip ??
        /UPDATE llm_wiki_(entries|tasks) SET okf_type = NULL WHERE entity_id = \? AND okf_type IS NOT NULL$/.exec(
          sql,
        );
      if (oldShape) {
        const table = oldShape[1];
        const entity = String(params[0]);
        const vocab = vocabSkip ? params.slice(1).map(String) : [];
        for (const r of rows) {
          if (
            r.table === table &&
            r.entity === entity &&
            r.okf_type !== null &&
            !vocab.includes(r.okf_type)
          )
            r.okf_type = null;
        }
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
    // (a) NO okf_type-clearing UPDATE runs after the failure — the catch
    // block must not re-clear during rollback, in ANY SQL shape (the mock
    // detects literal-NULL and parameter-bound NULL via
    // `/okf_type\s*=\s*NULL/i` + the `okf_type = ?`-with-null-param probe —
    // including `SET x = ?, okf_type = NULL` and lowercase `null` — and the
    // dual-shape mock applies both known shapes).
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
