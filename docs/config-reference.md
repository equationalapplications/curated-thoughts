# Configuration reference: `ingest` keys

This page documents the user-facing keys of the `ingest` block in
`~/.brain/config.json` (the brain config beside `brain.db`). The keys below
are read by the vault pipeline and the Librarian at synthesis time.

## `ingest.folder_tiers`

Map of vault-relative path prefix → `full | chunks-only | none`. It sets how
each folder is ingested: `full` extracts facts, `chunks-only` chunks the
documents for search without fact extraction, `none` skips the folder. The
**deepest matching prefix wins**. Example:

```json
"ingest": { "folder_tiers": { "src": "chunks-only" } }
```

## `ingest.librarian_guidance`

Optional domain guidance for the Librarian's extraction prompts
(spec `specs/2026-11-28-deposit-kind-guidance/` §C):

```json
"ingest": {
  "librarian_guidance": {
    "default": "The code and the specs are the record.",
    "folders": { "works/api": "Name the endpoint, not the payload." }
  }
}
```

- `default` is brain-wide text; `folders` maps a vault-relative prefix to
  per-folder text.
- Resolution goes through the cached `IngestPolicy` (the same route as the
  tier gate), so an absolute document path still resolves against the vault
  root. **The deepest matching prefix wins**; no match or an unplaceable path
  uses `default`.
- Per-folder text is **appended** to `default`, joined by one newline, the
  deepest folder text last.
- A value that is empty or whitespace-only after trimming counts as unset.
- A malformed entry or a tie (two keys that normalize to one prefix with
  different text) falls back to the built-in prompt for that document, with a
  loud load diagnostic. Guidance is advice, not a safety gate.
- **Cap:** each value AND the assembled text must fit within **2,000 UTF-16
  code units**. Over-cap text is refused with a `guidance_too_long`
  diagnostic — never truncated. When each part fits but the sum does not,
  all guidance is refused for that call.
- **Synthesize-mode only:** guidance is applied to new extraction in
  Synthesize mode. Summarize mode and stored facts are untouched, and
  guidance never enters the ontology watermark hash or the
  `is_doc_clean` synthesis watermark — editing guidance never marks a clean
  document dirty.

### Caution: fixed guidance trades recall for precision

The benchmark gate measured this directly (Run 6, recorded in the spec's
Errata — `specs/2026-11-28-deposit-kind-guidance/`, Benchmark gate, owner Q6
ruling): with one fixed guidance string committed beside the fixtures (arm
(c)), keep-recall fell to **30 of 40** against **40 of 40** for both ungated
arms — a 25% keep-recall cost (single arm-(c) run at N=40) — while restated leave-out content fell to
**11 of 40**. Fixed guidance is a precision-for-recall trade: it helps the
Librarian leave out what a better record holds, but it will also suppress
some facts an agent needs. Measure against your own corpus before
committing fixed guidance, and favor the leave-out rule alone (always on)
unless you have measured evidence that guidance helps.

### Pair guidance with `chunks-only` folders

Guidance is most useful when the Librarian is not asked to extract from code
and specs at all. Set code and spec folders to `chunks-only` beside strong
guidance — the guidance then tells the Librarian what to leave out of
narrative folders, while the raw record stays searchable as chunks:

```bash
ct librarian set --tier 'src=chunks-only' \
  --guidance 'The code and the specs are the record.' --yes
```

Prefixes match **literally** (deepest prefix wins) — no globs. `ct librarian
set` refuses any prefix containing `*` (a glob can never match anything). A
prefix containing `?` or `[` is accepted with a warning that it will match
literally — those characters match themselves, never a character class.

### `attribution_kind:` is NOT deposit `kind:`

Two similar-looking frontmatter keys mean different things:

- **`kind:`** is the deposit's statement-kind field (this lane). It carries a
  fixed vocabulary — `rule`, `decision`, `lesson`, `trap` — and is read by
  the Librarian's deposit reader on deposit files only; it stamps
  `llm_wiki_entries.okf_type` on the facts derived from that deposit, so it
  drives `ct recall` / `ct wisdom brief` ordering.
- **`attribution_kind:`** is the existing attribution frontmatter key. It
  records the provenance/attribution of the deposit's content and is read by
  the attribution renderer when the deposit carries attribution. It is not
  part of the kind vocabulary and never types a fact.

Do not conflate them; a hand-written deposit that means to type a statement
must use `kind:`.

### Privacy warning

The Librarian sends the resolved guidance text to the generation provider
with **every** synthesis call. Hold no secrets, keys, or personal data in
guidance. Diagnostics carry length and source only — never the text.

## `ct librarian set --schema` and the drift report

`ct librarian set --schema <schema-org|schema-software-org|emergent|off>`
writes the TOP-LEVEL `ontology.schema` key (`"ontology": { "schema": ... }`)
— the same value the Desktop settings writer sets — under the same
validate-before-write / one-write discipline as `ct ontology set` (one
writer shape, no drift). Unlike guidance, this write **does** enter
`ontology_config_watermark_hash` when `ingest.ontology_default` is absent
(the resolver then reads `ontology.schema` live), and it **fires a drift
report** on the next pass. On a brain with no manifest rows yet it prints
the NO-manifest-rows warning: the write is recorded but gates nothing
until the wiki engine seeds `tier_fact`.

## Wisdom gate floors and `activate_instr1`

External embedder models with a calibrated wisdom-gate floor (the two external
Qwen3 models, e.g. `external:qwen/qwen3-embedding-8b`) get the `instr1` read
scheme activated for them automatically (issue #414). Operator contract:

1. **Auto-activation.** A brain on a calibrated profile with zero unstamped
   rows activates `instr1` automatically at the first read-write open by the
   app, the sidecar, `ct watch`, `ct ingest`, `ct librarian run`,
   `ct proposals review`, or the hooked `ct wisdom` commands `ct wisdom
   status`, `ct wisdom pending`, and the deposit/supersession paths. One
   stderr line records the activation. (The admin command `ct wisdom scheme
   status` is deliberately NOT hooked — see item 6.)
2. **Unstamped rows.** A brain with unstamped rows keeps the E7 operator
   contract: run `ct wisdom scheme sweep`, then
   `ct wisdom scheme activate instr1`.
3. **Uncalibrated profiles.** A brain on an uncalibrated profile (the default
   included) keeps the E7 operator contract: nothing activates automatically
   and the gate still abstains. Manual activation makes MCP `wiki_search`
   return rows.
4. **Rollback.** Follow #265 mechanism 4 with the amended order: install the
   rollback build (without the open-time hooks), sweep under `raw`, then set
   the read scheme to `raw`. Hand SQL that only rewrites stamps is forbidden.
5. **Facts missing after an upgrade.** Run `ct wisdom scheme status`, then
   `ct wisdom scheme sweep`, then a hooked command or
   `ct wisdom scheme activate instr1` — the sweep re-embeds and re-stamps
   the remaining rows but does not change the read scheme (see item 6).
6. **Re-evaluation timing.** Activation is evaluated only when a host opens
   the brain. After a profile change or a completed sweep, restart the host
   or run a hooked command (`ct wisdom status` — NOT the admin `ct wisdom
   scheme status` — a `ct wisdom` deposit or supersession, or
   `ct wisdom pending`).
7. **Activity gate.** The flip makes the message gate deliver. The activity
   gate (`--path`, `--command`, `--pattern`) still abstains with
   `uncalibrated` until `:activity:instr1` floors exist.
8. **`CURATED_EMBED_STUB` (dev/test).** A set stub re-keys the calibration
   check to `stub:constant8`, so a shell that exports it outside tests
   would auto-flip a default `nomic` brain on open. Unset it in production
   shells.

The older E7 statement, "recall still returns nothing for instr1-stamped
deposits until the brain's instr1 scheme is activated" (`activate_instr1`,
spec Errata E7, RESOLVED 2026-11-30), stays true for uncalibrated profiles,
for brains with unstamped rows, for brains no fixed build has opened
read-write yet, and for the activity gate on every profile. For brain vaults
that hold only raw-scheme vectors, the calibrated raw floor applies as soon as
the row exists. A pre-fix populated brain on a calibrated profile with zero
unstamped rows is fixed at its first hooked open after the upgrade; a brain
with unstamped rows follows item 2.

## Read-only contradiction and signature commands

These add no config keys. Both open `brain.db` read-only and never migrate.
Neither signs nor reverses anything; that stays in the desktop app.

- `ct wisdom contradictions [--json] [--since-ms N] [--limit N]
  [--before-ms N --before-id S]` — the contradiction report, newest first.
  `--limit` is at least 1 (default 200, at most 1000). The two cursor flags
  go together and must name an existing row of this brain. To page, pass the
  last row's `created_at` and `id` until a page has fewer rows than
  `min(limit, 1000)` (a limit above the cap still returns at most 1000 rows).
- `ct wisdom signatures [--json]` — corrections waiting for a signature.
  Empty when `confirmations.enabled` is `false`. In `contradiction.mode`
  `flag_unsigned` it also needs the `contradiction_log` table.

A refusal or failure exits 1. With `--json` it prints
`{"error": …, "hint": …}` on stdout; otherwise it prints the hint. The MCP
tools `curated_contradictions` and `curated_signature_list` serve the same
rows.

## Further keys

`ingest.folder_ontology` (`off | strict` per prefix) and
`ingest.ontology_default` gate ontology node typing; `ingest.folder_ages`
retires searchable chunks after a per-folder age. All three resolve by the
same deepest-prefix rule and are documented in their specs
(`specs/2026-10-03-ontology-node-type-gate-and-heal/`,
`specs/2026-11-13-working-memory-age/`).
