# Harvested leave-out corpus

This directory holds the harvested leave-out realism corpus. Spec:
`specs/2026-12-01-label-harvest/spec.md` (§5, §6).

The fixtures turn the owner's review decisions into extraction labels.
A reviewer-rejected fact item becomes a **leave-out** label (the model must
not restate it). A reviewer-accepted fact item on a `partial` proposal
becomes a **keep** label (the model must keep it).

The corpus is separate from `../leave_out/`. The leave-out gate, its loader
and its `MANIFEST.json` do not read this directory. The corpus never gates a
release.

The corpus may hold zero fixtures. Every deterministic test passes with zero.

## Layout

```
leave_out_harvested/
  README.md          # this file
  hv_001/
    doc.md           # scrubbed fixture body
    labels.json      # keep and leave-out labels
    HARVESTED.json   # provenance + pins; allow-listed keys only
```

`NNN` in `hv_NNN` is a sequence number. It never derives from a path or a
title.

`labels.json`:

```json
{
  "labels": [
    { "id": "L1", "class": "leave_out", "key_phrases": ["phrase restated by the rejected item"] },
    { "id": "L2", "class": "keep", "key_phrases": ["phrase a", "phrase b"] }
  ]
}
```

`HARVESTED.json` holds exactly these eight keys. The loader rejects any
other key:

```json
{
  "name": "hv_001",
  "source": "harvested",
  "decision": "partial",
  "doc_hashes": ["<doc_hash of each pack source, pack order>"],
  "redacted": true,
  "harvested_at": "2026-12-01",
  "doc_sha256": "<sha256 of doc.md>",
  "labels_sha256": "<sha256 of labels.json>"
}
```

## Label rules (the loader enforces each one)

The rule numbers below are local to this file. They do not follow the
numbering of spec §5.3.

1. Each label has a `class` of `keep` or `leave_out`.
2. Each label has 1 to 4 key phrases. The phrases are distinct after
   normalization (case and whitespace).
3. Each key phrase is a substring of `doc.md` after normalization,
   and of the head of `doc.md` that reaches the model (the synthesis
   window; see "Key phrases must sit inside the synthesis window").
4. A fixture has at least one `leave_out` label.
5. No keep phrase contains a leave-out phrase, and no leave-out phrase
   contains a keep phrase, after normalization.
6. The sha256 of `doc.md` and `labels.json` match `doc_sha256` and
   `labels_sha256`.
7. `redacted` is `true`, and `doc_hashes` is not empty.
8. `harvested_at` is a `YYYY-MM-DD` date. Each `doc_hashes` entry is 64
   lowercase sha256 hex chars (the `documents.hash` shape).
9. `name` in `HARVESTED.json` equals the fixture directory name.
   `decision` is `rejected` or `partial`.
10. No key phrase is empty or whitespace-only after normalization.
11. Label ids are unique within a fixture.
12. Only `hv_NNN/` directories and this `README.md` sit in this directory.
    Any other directory (for example `HV_001/`) or file (for example a
    stray pack) fails the load.
13. `labels.json` rejects unknown keys at load, at the top level and inside
    each label. Only `labels`, `id`, `class` and `key_phrases` may appear.
    The failure names the fixture, the file and the key.

A privacy lint also runs on every fixture:

- `doc.md` and `labels.json` hold no absolute home path (`/home/`,
  `/Users/`, `C:\Users\`, matched case-insensitively) and no email address.
- `labels.json` and `HARVESTED.json` carry none of the keys `proposal_id`,
  `doc_path` or `reject_reason`, at any depth.

The lint is a backstop only (see below).

## Authoring path

The **author** is the person or agent who builds a harvested fixture. An
agent may author a scrubbed draft. The owner reviews the diff and approves
each promotion PR before any fixture commits to git.

Work only from packs harvested **without** `--include-agent-reviews`. A
fixture built from an agent-tier review must never be promoted. Ground truth
is strictly human-labeled.

1. Run `ct proposals harvest --list`. Choose proposals with `promotable` =
   `y`.
2. Run `ct proposals harvest --out <DIR> --id <PROPOSAL_ID>`. `DIR` must be
   outside every git working tree and outside the vault (see "The `--out`
   guard"). `--list` and `--out` read separate snapshots: if the trigger
   could have changed since the listing, check the pack's own `promotable`
   and `not_promotable_reason` (for example `no_live_trigger`), or re-run
   `--out`, before drafting.
   Re-running the same command into the same `DIR` is **refused** when the
   pack file already exists (the guard never clobbers manual scrubbing).
   Choose a different output directory, or delete the existing pack file
   yourself, before rerunning.
3. Read the pack. Build `doc.md` from the chunks of the first live trigger
   source, in `position` order.
4. Scrub `doc.md`. Remove names, emails, paths, account names and any
   content the owner marks private.
5. Write the labels. Use only items with a `label_class` and no
   `system_flag`. Prefer items with an `evidence_resolution` entry whose
   `role` is `trigger`. For a leave-out label, choose phrases from `doc.md`
   that the rejected item body restates.
6. Drop a candidate when no phrase survives the scrub. Drop a candidate
   whose evidence resolves only into evidence sources and whose phrases are
   absent from `doc.md`. Drop a candidate when `evidence_current` is `false`
   and the text changed. Never invent a phrase that `doc.md` does not hold.
7. Write `HARVESTED.json`. Copy `doc_hashes` from the pack. Compute both
   sha256 values. `source` is exactly `"harvested"`.
8. Copy the `hv_NNN/` directory into this corpus. Run the deterministic
   tests:

   ```bash
   export CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target
   cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils leave_out_harvested
   ```

9. Open a promotion PR. The owner reviews the full diff of `doc.md` and
   `labels.json` before merge.

**Key phrases must sit inside the synthesis window (enforced).**
Synthesis gives the model only the first 4000 characters of its
assembled context (`truncate_context`,
`src-tauri/src/librarian/synthesis.rs`). Prompt text before the
document also uses that window, so less than 4000 characters of
`doc.md` reach the model. The loader computes that head with the same
assembly code that the replay uses. It refuses a fixture whose key
phrase sits past the head, or is cut by the window edge, with
"key phrase … truncated out of synthesis window". It refuses a phrase
absent from `doc.md` with "key phrase … missing from doc.md". On the
first message, move the target passage toward the top of `doc.md`, or
trim the text before it. The rule applies to keep and leave-out
labels. Issue equationalapplications/curated-thoughts#422.

The pack never moves into the repository. Only the three scrubbed files do.

## Privacy rules

- **A crashed `--out` run leaves a hidden raw-pack copy.** The in-flight
  temp file is named `.<id>.json.<pid>.partial` and holds unscrubbed pack
  text. A crashed run's temp carries that run's pid, so later runs never
  touch it: remove leftover `.partial` files by hand once no harvest is
  running.

- **Packs never enter git.** A pack is the raw export of one proposal. It
  holds private source text, document paths and the reviewer stamp. Never
  commit a pack to any repository, and never copy one into this directory.
- **No `proposal_id` in any committed file.** The `proposal_id` lives only
  in the untracked `--out` pack. `HARVESTED.json` `source` is exactly
  `"harvested"`, never `"harvested:<id>"`.
- **The `HARVESTED.json` allow-list.** Only the eight keys above. No
  `doc_path`, no `reviewed_by`, no `reject_reason`, no text.
- **Scrub by hand.** No mechanical check proves that private content is
  gone. The lint catches home paths and email addresses only. It is a
  backstop, not a scrub.
- **Owner review.** An agent may draft a fixture. The owner reviews every
  promotion diff before any fixture commits to git.

### The `--out` guard

`ct proposals harvest --out DIR` refuses, before the database opens:

- a `DIR` whose not-yet-existing tail holds a `..` component;
- a `DIR` with any `.git` entry (directory or file) on the walk from its
  nearest existing ancestor to the filesystem root, symlinks resolved;
- a `DIR` inside the configured vault root;
- a `DIR` inside the `CURATED_VAULT_ROOT` vault root, which `ct watch` reads.
  An empty or unset variable adds no root. A relative value is refused.

The guard also refuses, fail closed:

- when the nearest existing ancestor of `DIR`, the configured vault root or
  the `CURATED_VAULT_ROOT` root cannot be resolved to a canonical path (it
  vanished, or a symlink loops);
- when the config file cannot be read. A missing config file is fine: step 5
  then has nothing to check.

No flag disables the guard.

**Dotfiles home.** If your home directory is itself a dotfiles git
repository, the guard refuses every path under `$HOME`. This is intended: a
pack there is one `git add` away from a commit. Choose a directory outside
every git tree, for example under `/tmp` or on another volume.

On Unix, `DIR` gets mode `0700` when the command creates it, and each pack
gets mode `0600`.

Each pack is written to a hidden sibling temp file and published with a hard
link, which never replaces an existing file. If a pack file already exists,
or appears during the run, the command exits 1 and leaves it untouched, so
manual scrubbing in an `--out` pack is never clobbered. If a run fails
part-way, it removes the packs it wrote and names them, so a rerun starts
clean. `DIR` must be on a filesystem with hard links (not FAT/exFAT or some
network mounts); otherwise the command exits 1 and says so.

## Known over-count (for the promotion review)

At commit, an evidence entry with an empty stored `content_hash` and a live
`chunk_id` is backfilled from the chunk row, so the commit counted it as
anchored. The harvest never resolves by `chunk_id`, so it flags such an item
`system_unanchored_unverifiable`. That inflates `flagged_unanchored` in the
pack's reconciliation. Such rows are rare.

Treat a count-matched reconciliation as a check on **counts**, not on
**items**: the counts can match while a specific commit-side rejection was
missed. The owner's promotion review is the last check.

## Opt-in replay

The replay runs this corpus through the real synthesis call with the pinned
gate model and the arm (b) prompt. It reports keep hits and leave-out
restatements per fixture and in total. It asserts no rate and never gates.
It is controller-executed only:

```bash
CT_LIVE_LLM=1 cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
  leave_out_harvested_live_replay -- --ignored --nocapture
```

Without `CT_LIVE_LLM=1` it skips and passes. With zero fixtures it prints
"no harvested fixtures".

With a nonempty corpus the replay needs `CT_GATE_GENERATION_JSON` to supply
the generation profile: it runs in a scratch brain and never reads your
normal brain config. For example:

```bash
# keep the key out of shell history: put the JSON in a 0600 file and load it.
# EXPORT it — an unexported assignment never reaches the cargo child process.
export CT_GATE_GENERATION_JSON="$(cat ~/.config/ct/gate-generation.json)"
```

The JSON file holds `{"provider":"external","model_name":"<model>",
"external_url":"<url>/v1","api_key":"<key>"}`.

The replay writes one journal line per label to the absolute path in
`CT_HARVEST_JOURNAL`, or to `<temp>/ct-harvest-journal.jsonl`. It truncates
that file at the start of each run, before it builds the completer. It
refuses a relative `CT_HARVEST_JOURNAL` (it would land inside the working
tree) and one that resolves to the gate journal (`CT_GATE_JOURNAL`), which
it never writes.
