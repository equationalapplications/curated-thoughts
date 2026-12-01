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

External embedder models with a calibrated wisdom-gate floor (e.g.
`external:qwen/qwen3-embedding-8b`) change what the operator sees on a
never-activated brain: the doctor/status warning goes quiet (the read-scheme key
now has a floor row) while **recall still returns nothing** for
instr1-stamped deposits until the brain's instr1 scheme is activated
(`activate_instr1`, spec Errata E7 operator contract, RESOLVED 2026-11-30).
The brain is not broken — it stays silent until activation. For brain vaults
that hold only raw-scheme vectors, the calibrated raw floor applies as soon as
the row exists.

## Further keys

`ingest.folder_ontology` (`off | strict` per prefix) and
`ingest.ontology_default` gate ontology node typing; `ingest.folder_ages`
retires searchable chunks after a per-folder age. All three resolve by the
same deepest-prefix rule and are documented in their specs
(`specs/2026-10-03-ontology-node-type-gate-and-heal/`,
`specs/2026-11-13-working-memory-age/`).
