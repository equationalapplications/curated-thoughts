import * as React from 'react';
import { vi, describe, it, expect, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';

vi.mock('@equationalapplications/react-llm-wiki', () => ({
  createWiki: vi.fn().mockReturnValue({
    setup: vi.fn().mockResolvedValue(undefined),
    read: vi.fn().mockResolvedValue({ facts: [] }),
    runReconcile: vi.fn().mockResolvedValue(undefined),
  }),
  WikiBusyError: class WikiBusyError extends Error {},
}));

vi.mock('../hooks/useWikiStatus', () => ({
  useWikiStatus: vi.fn(),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock('../lib/wikiAdapter', () => ({
  tauriWikiAdapter: {},
}));

import { createWiki } from '@equationalapplications/react-llm-wiki';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useWikiStatus } from '../hooks/useWikiStatus';
import { VaultPanel } from '../components/settings/VaultPanel';
import { initWorkspaceId, getWorkspaceId, tieredRead, startAutoReconcile, getEntityRoutingForPath, wiki, setupWiki, forwardWikiDiagnostic, makeWikiOptions } from '../lib/wiki';
import { runWikiReindex } from '../lib/tauri';

describe('initWorkspaceId', () => {
  beforeEach(() => vi.clearAllMocks());

  it('calls get_workspace_id Tauri command with vault path', async () => {
    vi.mocked(invoke).mockResolvedValue('tier_working::abc123deadbeef01');
    await initWorkspaceId('/Users/foo/Vault');
    expect(invoke).toHaveBeenCalledWith('get_workspace_id', { path: '/Users/foo/Vault' });
  });

  it('updates getWorkspaceId() after init', async () => {
    vi.mocked(invoke).mockResolvedValue('tier_working::abc123deadbeef01');
    await initWorkspaceId('/Users/foo/Vault');
    expect(getWorkspaceId()).toBe('tier_working::abc123deadbeef01');
  });

  it('ignores stale initWorkspaceId results when active path changes', async () => {
    let resolveOld!: (value: string) => void;
    const oldWorkspaceId = new Promise<string>((resolve) => {
      resolveOld = resolve;
    });

    vi.mocked(invoke)
      .mockImplementationOnce(() => oldWorkspaceId)
      .mockImplementationOnce(() => Promise.resolve('tier_working::newid'));

    const first = initWorkspaceId('/Users/foo/OldVault');
    const second = initWorkspaceId('/Users/foo/NewVault');

    await second;
    resolveOld('tier_working::oldid');
    await first;

    expect(getWorkspaceId()).toBe('tier_working::newid');
  });
});

describe('tieredRead', () => {
  beforeEach(() => vi.clearAllMocks());

  it('calls wiki.read with all three tier IDs and correct weights', async () => {
    vi.mocked(invoke).mockResolvedValue('tier_working::abc123deadbeef01');
    await initWorkspaceId('/Users/foo/Vault');

    const mockRead = vi.spyOn(wiki, 'read').mockResolvedValue({ facts: [], tasks: [], events: [] });
    await tieredRead('test query');

    expect(mockRead).toHaveBeenCalledWith(
      ['tier_fact', 'tier_wisdom', 'tier_working::abc123deadbeef01'],
      'test query',
      {
        tierWeights: {
          tier_fact: 1.5,
          tier_wisdom: 1.0,
          'tier_working::abc123deadbeef01': 0.6,
        },
        excludeDrafts: false,
      }
    );
  });

  it('creates wiki with enableOutbox true when outbox is configured', async () => {
    vi.clearAllMocks();
    vi.mocked(createWiki).mockReturnValue({
      setup: vi.fn().mockResolvedValue(undefined),
      read: vi.fn().mockResolvedValue({ facts: [] }),
      runReconcile: vi.fn().mockResolvedValue(undefined),
    });
    vi.mocked(listen).mockResolvedValue(() => {});
    vi.mocked(invoke).mockResolvedValue(true);

    await setupWiki();

    expect(vi.mocked(createWiki)).toHaveBeenLastCalledWith(
      expect.anything(),
      expect.objectContaining({
        config: expect.objectContaining({
          enableOutbox: true,
        }),
      })
    );
  });

  it('creates wiki with enableOutbox false when outbox is not configured', async () => {
    vi.clearAllMocks();
    vi.mocked(createWiki).mockReturnValue({
      setup: vi.fn().mockResolvedValue(undefined),
      read: vi.fn().mockResolvedValue({ facts: [] }),
      runReconcile: vi.fn().mockResolvedValue(undefined),
    });
    vi.mocked(listen).mockResolvedValue(() => {});
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_ontology_selection') return 'schema-org';
      throw new Error('not configured');
    });

    await setupWiki();

    expect(vi.mocked(createWiki)).toHaveBeenLastCalledWith(
      expect.anything(),
      expect.objectContaining({
        config: expect.not.objectContaining({
          enableOutbox: true,
        }),
      })
    );
  });

  it('recreates wiki with enableOutbox true when outbox-worker-started fires', async () => {
    vi.clearAllMocks();
    const setupMock = vi.fn().mockResolvedValue(undefined);
    vi.mocked(createWiki).mockImplementation(() => ({
      setup: setupMock,
      read: vi.fn().mockResolvedValue({ facts: [] }),
      runReconcile: vi.fn().mockResolvedValue(undefined),
    }));
    vi.mocked(listen).mockResolvedValue(() => {});
    vi.mocked(invoke).mockResolvedValue(false);

    await setupWiki();

    const startedCallback = vi.mocked(listen).mock.calls[0][1] as unknown as () => Promise<void>;
    await startedCallback();

    expect(vi.mocked(createWiki).mock.calls[1][1]).toEqual(
      expect.objectContaining({
        config: expect.objectContaining({
          enableOutbox: true,
        }),
      })
    );
    expect(setupMock).toHaveBeenCalledTimes(2);
  });

  it('rethrows an engine-init failure with the schema named', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_ontology_selection') return 'schema-software-org';
      if (cmd === 'outbox_is_configured') return false;
      return undefined;
    });
    vi.mocked(createWiki).mockImplementation(() => {
      throw new Error('duplicate node type slug: design_spec');
    });

    await expect(setupWiki()).rejects.toThrow(/schema-software-org/);
    await expect(setupWiki()).rejects.toThrow(/duplicate node type slug/);
  });

  it('recreates wiki with enableOutbox false when outbox-worker-stopped fires', async () => {
    vi.clearAllMocks();
    const setupMock = vi.fn().mockResolvedValue(undefined);
    vi.mocked(createWiki).mockImplementation(() => ({
      setup: setupMock,
      read: vi.fn().mockResolvedValue({ facts: [] }),
      runReconcile: vi.fn().mockResolvedValue(undefined),
    }));
    vi.mocked(listen).mockResolvedValue(() => {});
    vi.mocked(invoke).mockResolvedValue(true);

    await setupWiki();

    const stoppedCallback = vi.mocked(listen).mock.calls[1][1] as unknown as () => Promise<void>;
    await stoppedCallback();

    expect(vi.mocked(createWiki).mock.calls[1][1]).toEqual(
      expect.objectContaining({
        config: expect.not.objectContaining({
          enableOutbox: true,
        }),
      })
    );
    expect(setupMock).toHaveBeenCalledTimes(2);
  });

  it('passes the resolved ontology config to createWiki under config', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_ontology_selection') return 'schema-software-org';
      if (cmd === 'outbox_is_configured') return false;
      return undefined;
    });

    await setupWiki();

    const options = vi.mocked(createWiki).mock.calls.at(-1)?.[1] as {
      config: { ontology?: { mode?: string; seedManifests?: Record<string, unknown> } };
    };
    expect(options.config.ontology?.mode).toBe('strict');
    expect(Object.keys(options.config.ontology?.seedManifests ?? {})).toContain('tier_fact');
    expect(Object.keys(options.config.ontology?.seedManifests ?? {})).toContain('tier_wisdom');
  });

  it('propagates the read failure instead of defaulting to schema-org', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_ontology_selection') throw new Error('no config');
      if (cmd === 'outbox_is_configured') return false;
      return undefined;
    });

    await expect(setupWiki()).rejects.toThrow(/no config/);
  });

  it('forwards graphExpansion option when provided', async () => {
    await tieredRead('test query', { graphExpansion: { hops: 1 } });
    expect(wiki.read).toHaveBeenCalledWith(
      expect.any(Array),
      'test query',
      expect.objectContaining({ graphExpansion: { hops: 1 } })
    );
  });

  it('passes excludeDrafts: false explicitly', async () => {
    await tieredRead('test query');
    const readMock = vi.mocked(wiki.read);
    expect(readMock).toHaveBeenLastCalledWith(
      expect.any(Array),
      'test query',
      expect.objectContaining({ excludeDrafts: false }),
    );
  });

  it('routes vault-relative paths through entityIdForPath for ingestion routing', () => {
    vi.mocked(invoke).mockResolvedValue('tier_working::abc123deadbeef01');
    return initWorkspaceId('/Users/foo/Vault').then(() => {
      expect(getEntityRoutingForPath('documents/api-ref.md')).toEqual({
        entityId: 'tier_fact',
        sourceType: 'immutable_document',
      });
      expect(getEntityRoutingForPath('wiki/auth-patterns.md')).toEqual({
        entityId: 'tier_wisdom',
        sourceType: 'user_confirmed',
      });
      expect(getEntityRoutingForPath('src/db/init.rs')).toEqual({
        entityId: 'tier_working::abc123deadbeef01',
        sourceType: 'librarian_inferred',
      });
    });
  });
});

describe('startAutoReconcile', () => {
  beforeEach(() => vi.clearAllMocks());

  it('subscribes to vault-event and returns cleanup', () => {
    const cleanup = startAutoReconcile();
    expect(listen).toHaveBeenCalledWith('vault-event', expect.any(Function));
    expect(typeof cleanup).toBe('function');
  });

  it('invokes the Rust auto-reconcile command only on Deleted events', async () => {
    vi.useFakeTimers();
    vi.mocked(invoke).mockResolvedValue(undefined);

    const cleanup = startAutoReconcile();
    const callback = vi.mocked(listen).mock.calls[0][1] as (event: { payload: { kind: string; path: string } }) => void;

    callback({ payload: { kind: 'Added', path: '/Users/foo/documents/note.md' } });
    await vi.advanceTimersByTimeAsync(3000);
    expect(vi.mocked(invoke)).not.toHaveBeenCalled();

    callback({ payload: { kind: 'Deleted', path: '/Users/foo/documents/note.md' } });
    await vi.advanceTimersByTimeAsync(3000);
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('run_wiki_reconcile');

    cleanup();
    vi.useRealTimers();
  });
});

describe('VaultPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(useWikiStatus).mockReturnValue({
      ingest: 'idle',
      ingestStage: null,
      ingestSubject: null,
      librarian: false,
      reconciling: false,
      pruning: true,
      forgetting: false,
      busy: true,
      activeJob: 'pruning',
      activeJobLabel: 'Pruning',
    });
  });

  it('blocks Change vault when a prune job is active', () => {
    render(React.createElement(VaultPanel, { vaultPath: '/Users/test/vault' }));
    expect(screen.getByRole('button', { name: /Change vault/i })).toBeDisabled();
  });
});

describe('runWikiReindex', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('forwards the command to Tauri', async () => {
    vi.mocked(invoke).mockResolvedValue(7);
    const result = await runWikiReindex();
    expect(invoke).toHaveBeenCalledWith('run_wiki_reindex');
    expect(result).toBe(7);
  });
});

describe('onDiagnostic forwarding', () => {
  beforeEach(() => vi.clearAllMocks());

  const diagnostic = {
    code: 'embedding_failed',
    severity: 'warn',
    operation: 'ontologyBackfill',
    trigger: 'call',
    entityId: 'tier_fact',
    at: 1758000000000,
    message: 'Embedding failed.',
  } as const;

  it('makeWikiOptions wires onDiagnostic to forwardWikiDiagnostic', () => {
    const opts = makeWikiOptions(false, 'schema-org');
    expect(opts.onDiagnostic).toBe(forwardWikiDiagnostic);
  });

  it('forwards to record_wiki_diagnostic', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    forwardWikiDiagnostic(diagnostic as never);
    expect(invoke).toHaveBeenCalledWith('record_wiki_diagnostic', { diagnostic });
  });

  it('never throws when the IPC call rejects', async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error('ipc down'));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    expect(() => forwardWikiDiagnostic(diagnostic as never)).not.toThrow();
    await new Promise((r) => setTimeout(r, 0));
    expect(warn).toHaveBeenCalledWith('[wiki] diagnostic forward failed:', expect.any(Error));
    warn.mockRestore();
  });

  it('never throws when invoke throws synchronously', () => {
    vi.mocked(invoke).mockImplementationOnce(() => {
      throw new Error('no bridge');
    });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    expect(() => forwardWikiDiagnostic(diagnostic as never)).not.toThrow();
    warn.mockRestore();
  });
});

describe('makeWikiOptions classifier wiring', () => {
  it('omits classify and backfillClassifier when unavailable', () => {
    const opts = makeWikiOptions(false, 'schema-org', { available: false, min_confidence: 0.5 });
    expect('classify' in opts.llmProvider).toBe(false);
    expect(opts.config?.ontology?.backfillClassifier).toBeUndefined();
  });

  it('wires classify and auto backfill with min confidence when available', async () => {
    const opts = makeWikiOptions(false, 'schema-org', { available: true, min_confidence: 0.7 });
    expect(opts.config?.ontology?.backfillClassifier).toBe('auto');
    expect(opts.config?.ontology?.classifyMinConfidence).toBe(0.7);
    vi.mocked(invoke).mockResolvedValueOnce({ answers: {} });
    const request = { state: 's', questions: {} };
    await opts.llmProvider.classify!(request);
    expect(invoke).toHaveBeenCalledWith('classify', { request });
  });

  it('defaults to classifier off', () => {
    const opts = makeWikiOptions(false, 'schema-org');
    expect('classify' in opts.llmProvider).toBe(false);
  });
});

describe('makeWikiOptions engine-default pins (llm-wiki 8.0.2 bump)', () => {
  it('pins librarian and maintenance so the 8.0.0 default flip cannot leak in', () => {
    // spec 2026-11-10-llm-wiki-8-bump: engine 8.0.0 changed the defaults to
    // librarian 'ops' and maintenance 'deferred'. An unpinned config would
    // silently stop write()-time extraction and reconcile — this assertion is
    // the tripwire; remove it only when the ops/deferred adoption spec lands.
    const opts = makeWikiOptions(false, 'schema-org');
    expect(opts.config?.librarian).toEqual({ strategy: 'legacy' });
    expect(opts.config?.maintenance).toBe('auto');
  });
});

describe('setupWiki boot gate', () => {
  beforeEach(() => vi.clearAllMocks());

  it('completes setup when one boot listener fails to register, warning exactly once', async () => {
    vi.mocked(createWiki).mockReturnValue({
      setup: vi.fn().mockResolvedValue(undefined),
      read: vi.fn().mockResolvedValue({ facts: [] }),
      runReconcile: vi.fn().mockResolvedValue(undefined),
    });
    vi.mocked(listen).mockImplementation((async (event: string) => {
      if (event === 'outbox-worker-started') {
        throw new Error('registration eval failed');
      }
      return () => {};
    }) as never);
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'get_ontology_selection') return 'schema-org';
      if (cmd === 'outbox_is_configured') return false;
      return undefined;
    });

    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    // Boot gate: a rejected listen() must not fail setupWiki.
    await expect(setupWiki()).resolves.toBeUndefined();

    const listenWarns = warn.mock.calls.filter(([first]) =>
      typeof first === 'string' && first.startsWith('[events] listen failed ('),
    );
    expect(listenWarns).toHaveLength(1);
    expect(listenWarns[0][0]).toBe('[events] listen failed (outbox-worker-started)');
    expect(listenWarns[0][1]).toBeInstanceOf(Error);
    warn.mockRestore();
  });
});
