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

import { initWorkspaceId, applyOntologyChange, __resetOntologySelectionForTests } from '../lib/wiki';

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
      const m = /UPDATE llm_wiki_(entries|tasks) SET okf_type = NULL WHERE entity_id = \? AND okf_type IS NOT NULL AND okf_type NOT IN \(\?, \?, \?, \?\)/.exec(
        sql,
      );
      if (m) {
        const table = m[1];
        const entity = String(params[0]);
        const vocab = params.slice(1).map(String);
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

    const rule = rows.find((r) => r.okf_type !== null && r.okf_type === 'rule');
    expect(rule?.table).toBe('entries');
    const lesson = rows.find((r) => r.okf_type !== null && r.okf_type === 'lesson');
    expect(lesson?.table).toBe('tasks');
    // Ontology slug was cleared on the first switch.
    expect(rows.every((r) => r.okf_type !== 'Person')).toBe(true);
  });
});
