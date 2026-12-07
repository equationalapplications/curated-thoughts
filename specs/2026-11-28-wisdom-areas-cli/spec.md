# `ct wisdom areas set` + `check`: CLI for areas files (Lane 4, CTI #97)

**Date:** 2026-11-28
**Status:** Reviewed (rev 2 — owner-approved 2026-11-28 with explicit rulings on decisions 1–5 incl. the Decision-5 areas_paths registration; rulings recorded verbatim in PR #409 comment); **Implemented** (lane 4 delivery, tasks 1–7 converged 2026-12-01 — delivery-time errata in §13)
**Issue:** CTI #97 (the consumer); owner ruling 2026-11-28 split this lane out of CTI #97.

## 1. Problem

The areas feature shipped in `specs/2026-11-14-areas/spec.md`. It gave CT the
`.ct-areas.yaml` file format, the `wisdom.areas_paths` config, hub
resolution, and the area vocabulary rules. CT today ships exactly one areas
CLI command: `ct wisdom areas rename` (`tools/src/cmds.rs:2050-2062`).

Nothing creates or updates an areas file. Nothing reports drift between the
file, the disk, and the brain. The owner ruled on 2026-11-28: split
`ct wisdom areas` (`set` and `check`) out as a small separate Lane 4, so
Lane 2's critical path stays small. Quoting the ruling's intent: the CTI #97
skill "writes the first areas file from a repo's layout, updates it when
files move, and runs CT's check command". CTI #97 is therefore NOT this
lane. This lane ships the `ct` commands the skill calls. The lane merges
after CT Lane 2.

The areas spec itself deferred this work: its §14.5 defers the check command
to "its own small lane", and this spec is that lane. Its §14.5 names the
same three findings this spec's `check` reports.

**Scope note (parent-spec divergence, stated out loud).** The parent spec
promises two more `check` duties elsewhere: the misconfiguration sweep (a
`wisdom.org_entity_id` that does not resolve to a live survivor, parent
§9.3) and the sweep count for hub-less deposits (parent §6). CTI #97's
ruling names exactly three checks, so this lane does NOT deliver those
duties. They are re-deferred to a follow-up lane; CTI #97 must record that
deferral so the parent spec stops promising a sweep nothing delivers.

## 2. Consumers

1. **The CTI #97 skill (primary).** An agent drives both commands
   non-interactively through shell. `set` must accept scripted input. `check`
   must return a script-friendly exit code and a machine-parsable report.
2. **The owner.** The owner runs both commands by hand, as they run
   `ct wisdom areas rename` today.

## 3. Settled decisions (do not re-ask)

- The clap group `WisdomCmd::Areas` (`tools/src/bin/ct.rs:500-503`) and its
  `AreasCmd` enum (`tools/src/bin/ct.rs:508-525`) exist. Both new
  subcommands join THIS group. No new top-level command.
- Both commands follow the thin-CLI-over-db-module pattern that
  `wisdom_areas_rename_cmd` (`tools/src/cmds.rs:2062`) sets: the CLI opens
  the brain, loads config, and prints; a lib module holds the rules.
- Both commands reuse `hub_resolver.rs` resolution through its existing
  functions (`configured_survivors`, `detect_collision`, `live_survivor`,
  `load_areas_file`; the rename module's reuse imports sit at
  `src-tauri/src/db/areas_rename.rs:27`). Two of the reused functions are
  private today; section 8 allows a VISIBILITY-ONLY change to
  `hub_resolver.rs` (`pub(crate)` on `checkout_root` and `match_area`).
  Finding (b) compiles each pattern separately from `AreasFile.areas`;
  that is matching, not resolution, so it breaks no "no new resolution
  logic" rule. No new resolution logic.
- Both commands obey the existing refusal rules: unconfigured
  `wisdom.areas_paths`, unloadable areas file, schema too old. Refusal texts
  follow the rename precedents (`tools/src/cmds.rs:2093-2099` for
  unconfigured; `tools/src/cmds.rs:2103-2115` for schema too old).
- The areas file format is `specs/2026-11-14-areas/spec.md` §3.2: a YAML
  mapping `areas: { name: [glob patterns] }`. Parsing rules live in
  `parse_areas_file` (`src-tauri/src/config/hub_resolver.rs:80-119`): string
  names, non-empty names, string patterns, every pattern a valid glob.
  `set` must validate through THIS parser before it writes. No new
  validation vocabulary.
- Duplicate keys: `parse_areas_file` deserializes into `serde_yaml::Value`,
  and serde_yaml 0.9 returns `DuplicateKeyError` on duplicate keys. Exact
  duplicates are ALREADY refused; `set` adds no raw-text scan. Case-only
  near-duplicates (`Deploy` + `deploy`) pass that check but collide in the
  §6.5 NOCASE union; `set` refuses them too, because the file defines the
  spelling (owner decision on file naming stands; see section 12.2 note).
- The vocabulary rule of record is §6.6 of the areas spec: a fact naming an
  area outside the loaded vocabulary drops with a report
  (`src-tauri/src/librarian/synthesis.rs:1039-1090`), and a configured hub
  whose areas file failed to load never silently passes
  (`src-tauri/src/librarian/synthesis.rs:1048-1057`, keyed on
  `areas_configured` at `src-tauri/src/librarian/synthesis.rs:1376`). The
  loaded vocabulary structure is `AreasVocab`
  (`src-tauri/src/librarian/synthesis.rs:656`), built by `load_areas_vocab`
  (`src-tauri/src/librarian/mod.rs:630-660`), which calls `load_areas_file`
  (`:650`). `check` finding (c) reports the same drift from the tool side.
  The §6.6 compare is byte-EXACT (`names.iter().any(|n| n == area)`), so
  `check` finding (c) also compares EXACTLY (section 5.1c).
- Dry-run default on any write, `--yes` to execute: the rename precedent
  (`tools/src/cmds.rs:2053-2061`). A dry run must not migrate the database
  (`tools/src/cmds.rs:2073-2085`).
- INTENT rule 1 stands (`INTENT.md:78-84`): agents never write facts.
  Neither new command writes brain fact state. Section 9 states exactly
  what each command writes. The CTI #97 ruling's constraint is ALSO
  CTI INTENT rule 7: the pack edits a repo file directly and sets CT
  settings only through CT's own commands (section 7).

## 4. `ct wisdom areas set`

### 4.1 Purpose

Create or replace one hub's areas file. The CTI #97 skill computes the
entries from the repo layout and hands them to `set`. `set` validates and
writes. `set` generates nothing from the repo itself (owner decision 1,
section 12).

### 4.2 CLI surface (clap sketch)

```rust
/// Set an areas file for one configured hub (lane 4, CTI #97). Validates
/// the entries, then writes the file. Dry-run preview by default; `--yes`
/// executes.
Set {
    /// The hub's entity id, named DIRECTLY by its configured
    /// `wisdom.areas_paths` key (the rename selector precedent).
    #[arg(long)]
    hub: String,
    /// Read `areas: { name: [patterns] }` YAML from stdin instead of
    /// inline args. For scripted writes.
    #[arg(long)]
    stdin: bool,
    /// First-register an UNREGISTERED hub at this ABSOLUTE areas-file path
    /// (owner decision 5, section 12): `set` records
    /// `wisdom.areas_paths[<hub>] = <path>` through CT's own config write.
    /// Preview by default; `--yes` executes. A REGISTERED hub is never
    /// re-pointed — a differing `--file` refuses.
    #[arg(long)]
    file: Option<String>,
    /// Overwrite an existing areas file. Without it, an existing file
    /// refuses (owner decision 2, section 12).
    #[arg(long)]
    force: bool,
    /// Execute the write. Without it: validate and print the preview only.
    #[arg(long)]
    yes: bool,
    #[arg(long)]
    json: bool,
},
```

Inline (non-`--stdin`) form: repeatable `--area <name> --pattern <glob>`
pairs, so a human can set one small file without a heredoc. Each
`--pattern` binds to the most recent `--area`; one area may carry several
patterns by repeating `--pattern` after it. `--stdin` and inline `--area`
are mutually exclusive.

### 4.3 Behavior

1. `set` resolves the hub exactly as `areas_rename` does: the exact
   `wisdom.areas_paths` key, no path resolution, no fuzzy lookup. An unknown
   hub refuses with the error that lists all configured keys
   (`src-tauri/src/db/areas_rename.rs:81-96`, bail at `:92`; the refusal
   text precedent).
2. `set` validates the full candidate file BEFORE any write:
   - YAML must parse through `parse_areas_file`
     (`src-tauri/src/config/hub_resolver.rs:80-119`). Malformed input is an
     error with no partial state. Duplicate keys are refused by
     `parse_areas_file` itself (serde_yaml `DuplicateKeyError`); a unit test
     feeds a duplicate key and pins that error.
   - Case-only near-duplicate names refuse. Two names differing only by
     ASCII case (`Deploy` and `deploy`) refuse loudly: the file defines the
     spelling, and the near-duplicate collides in the §6.5 NOCASE union.
   - Pattern overlap rules follow the areas spec §3.2: the first area whose
     pattern matches wins, in file order. `set` permits overlapping
     patterns (order resolves them) but must PRINT a warning line per
     overlap it detects. Overlap here means: a file on disk under the
     checkout, using the same walk as section 5.1a, is matched by patterns
     of two different areas. Overlap is not an error.
3. On `--yes` with no existing file: `set` writes the file and prints one
   summary line naming the hub, the file path, and the area count.
4. On `--yes` with an existing file and no `--force`: refuse. Never merge.
   The owner decision 2 in section 12 covers the `--force` semantics.
5. On `--yes --force`: replace the whole file. No merge, no diff-apply.
   `set` must not edit an existing file in place; it replaces the bytes.
6. Without `--yes`: print the validated preview (hub, target path, area
   names with pattern counts, would-overwrite flag) and write NOTHING.
   The preview also previews the section 4.3.7 config write, when one is
   due.
7. `set` writes the areas file named by the configured `wisdom.areas_paths`
   key for `--hub`, as stdin bytes VERBATIM after validation (no re-render,
   so developer comments survive; inline `--area` input renders
   canonically, preserving first-match-wins file order). `set` writes no
   brain state and no database row. Registration of the path in
   `wisdom.areas_paths` follows owner decision 5 (section 12, ratified
   option (i)): a missing key plus `--file <abs-path>` registers —
   `set` records `wisdom.areas_paths[<hub>] = <absolute path>` through
   CT's own config write, dry-run preview by default, `--yes` to
   execute. If the key already exists and matches, no config write
   happens. A missing key with no `--file` refuses — `set` never infers a
   path.

The supported update flow for the skill is: read the file, edit it, then
`set --stdin --force --yes`. Decision 2's `--force` guard exists for humans;
the skill always passes it on updates. Section 12.2 says so.

### 4.4 Why `set` does not generate from a repo layout

Generation needs repo-layout heuristics (directory naming, file grouping).
Those belong in the CTI #97 skill, which sees the repo and can ask the
owner. Keeping generation out of `ct` keeps this lane small and keeps `ct`
deterministic. This is owner decision 1; section 12 records the
recommendation.

## 5. `ct wisdom areas check`

### 5.1 Purpose

Report drift for one hub, in three finding classes, per the areas spec
§14.5 deferral:

- **(a) Uncovered files:** files in the live hub checkout matching NO area
  pattern. The checkout root is the parent directory of the hub's areas
  file (`checkout_root`, `src-tauri/src/config/hub_resolver.rs:199-204`).
  The walk roots at `canonicalize_lenient(checkout_root)`
  (`src-tauri/src/config/mod.rs:1296`), the same form `match_area` strips
  at match time (`:564-566`), so a symlinked configured path agrees
  between (a) and matching. The walk follows git's view of the tree: it
  honors `.gitignore` through the `ignore` crate (a new dependency,
  budgeted in section 8 the way the parent spec budgeted `globset`), and it
  ALWAYS skips, even when not ignored: `.git/`,
  `.cargo-shared-target/` (AGENTS.md: the one canonical build dir; the skip
  matches the name as a path component at ANY depth — nested `.git/` in a
  submodule stays excluded), `node_modules/`, `target/`, and the areas file
  itself. Nothing else is skipped: the walk must be the same file universe
  `match_area` routes over, so a pattern targeting any walked-out file
  class reports live. The
  walk is capped: past the cap it stops and the report carries a
  `truncated: true` marker instead of running unbounded. Each enumerated
  path matches RELATIVE to the root, the §9.3 matching form.
- **(b) Dead patterns:** patterns matching NOTHING on disk. Reported per
  area name with its pattern. A pattern that matches only ignored or
  skipped files counts as dead, because those files are outside the walk's
  file set. (b) compiles each pattern separately from `AreasFile.areas`;
  `match_area` alone cannot serve it (it answers per-path, not
  per-pattern).
- **(c) Unknown stored area names:** area names the brain's stored facts
  use that the areas file does not define. Stored facts carry area in the
  `llm_wiki_entries.area` column, added by migration V30
  (`src-tauri/src/db/connection.rs:1398`); the value rides the `fact_add`
  payload (`src-tauri/src/db/commit.rs:1722`, payload field at
  `src-tauri/src/db/commit.rs:1289`) and the outbox payload
  (`wiki_fact_outbox_payload`, `src-tauri/src/db/commit.rs:1267` region).
  `check` runs
  `SELECT area, COUNT(*) FROM llm_wiki_entries WHERE entity_id IN (<group>)
  AND area IS NOT NULL GROUP BY area` over the hub's merge group
  (`cluster_ids`, the §9.2 merge-group expansion; the id list binds through
  the `in_placeholders` + `params_from_iter` precedent,
  `src-tauri/src/db/areas_rename.rs:33`, `:150-161`). The query counts ALL
  rows with a non-NULL area, including soft-deleted ones
  (`deleted_at IS NOT NULL` rows are counted): `areas_rename` rewrites all
  rows regardless of liveness (`src-tauri/src/db/areas_rename.rs:150-153`),
  so the count and the remedy agree. Comparison is EXACT (byte-equal):
  the §6.6 validate compare is exact
  (`src-tauri/src/librarian/synthesis.rs:1067`), SCOPED delivery is exact
  (`e.area = :band_area`, `src-tauri/src/wisdom_match.rs:724`) on a plain
  `TEXT` BINARY-collation column, and rename is exact (`WHERE area = ?1`,
  `areas_rename.rs:157`). NOCASE belongs to the §6.5 edge-name rule only.
  A stored `Deploy` against a file defining `deploy` IS a finding: it never
  delivers in SCOPED mode and rename cannot reach it. When a mismatch is
  case-only, the finding says so explicitly, so the remedy (rename) is
  obvious.

### 5.2 CLI surface (clap sketch)

```rust
/// Check one hub's areas file against the disk and the brain (lane 4).
/// Exit 0 when clean; exit 3 when any finding exists; exit 1 on refusal
/// or error. See section 5.3.
Check {
    /// The hub's entity id, named DIRECTLY by its configured
    /// `wisdom.areas_paths` key.
    #[arg(long)]
    hub: String,
    /// Print the report as JSON (owner decision 4, section 12).
    #[arg(long)]
    json: bool,
},
```

Scope is ONE hub per invocation (owner decision 3, section 12). No
`--yes`, no write: `check` is read-only. Usability note recorded under
decision 3: the skill must learn the hub's entity id some other way, since
`ct` offers no areas list command today.

### 5.3 Report and exit-code contract

Text mode uses typed blocks, one `ERROR`-style block per class, one line
per finding, and a summary count (the doctor convention,
`src-tauri/src/doctor/mod.rs:39`, `:51`, `:62`). Doctor's own exit codes
(0/1/2/3) are config-remediation classes, not clean/findings/refusal; the
doctor command itself is reachable only as `curated-thoughts --doctor`
(`src-tauri/src/main.rs:62`), not as `ct`.

Text mode shape:

```text
hub: <entity id>
file: <absolute areas-file path>
uncovered (N): <relative path>
  ...
dead patterns (N): <area>: <pattern>
  ...
unknown stored areas (N): <name> (M fact rows)[ [case-only]]
  ...
check: N finding(s)
```

JSON mode (`--json`) prints one object via `print_json`
(`tools/src/paths.rs:27`, re-exported through `cli_common`; the house
`--json` convention: most `ct` subcommands carry a `json: bool` flag and
print `serde_json::to_string_pretty`, e.g. the `SchemeCmd` siblings at
`tools/src/bin/ct.rs:531-533`). `AreasCmd::Rename` carries no `json` flag
today (`tools/src/bin/ct.rs:508-525`); `check` adds the first one to this
group. The dispatch arms live at `tools/src/bin/ct.rs:956-958`:

```json
{
  "hub": "<entity id>",
  "file": "<absolute areas-file path>",
  "clean": false,
  "truncated": false,
  "uncovered_files": ["<relative path>"],
  "dead_patterns": [{"area": "<name>", "pattern": "<glob>"}],
  "unknown_stored_areas": [{"area": "<name>", "fact_rows": 3, "case_only": false}]
}
```

`truncated` is the §5.1a cap marker; a truncated walk is never
`clean: true` (§5.4 — findings past the cap were never seen).

Exit codes (reworked against the `ct` house contract; the house `run`
returns 0 ok / 1 error / 2 no results, and clap usage errors deliberately
exit 1, `tools/src/bin/ct.rs:739-761`):

- `0`: no findings. `clean` is `true`.
- `1`: refusal or error. The house error code. Every refusal
  (unconfigured, unknown hub, unloadable file, schema too old, collision,
  dead/unresolvable hub) is CAUGHT by `wisdom_areas_check_cmd` itself,
  which prints the JSON `error` object on stdout in JSON mode (or the
  refusal text on stderr in text mode) and returns `Ok(1)`. The command
  never lets a refusal reach the dispatcher as `Err`, so the dispatcher's
  stderr-only path never handles one. The same catch covers the
  non-refusal runtime failures the command can detect itself: missing
  `brain.db` (the rename bail precedent, `tools/src/cmds.rs:2066-2071`)
  and config load failure. Each prints its own JSON error object.
- `3`: one or more findings of class (a), (b), or (c). The skill treats 3
  as "act, then re-run". 3 follows doctor's four-code shape and avoids the
  house meanings of 1 (error) and 2 (no results), so a typo'd flag or a
  crash can never masquerade as drift.
- Paths OUTSIDE the command's control stay at the house codes and must be
  listed here: clap usage errors (missing `--hub`, misspelled flag) exit 1
  via clap/`main` with nothing on stdout (`tools/src/bin/ct.rs:748-751`);
  any unplanned `anyhow` error escaping `run` exits 1 via the dispatcher
  (`:755-759`). A skill must treat stdout-without-parseable-JSON at exit 1
  as a usage or infrastructure error, not drift.

Recommendation recorded in owner decision 4. The split (refusal/error = 1,
findings = 3) is not genuinely ambiguous, so it is not a separate owner
question; decision 4 records it for approval with the JSON shape.

### 5.4 Loud-failure rule for `check`

A configured hub whose areas file fails to load must report class (c)
finding risk, not pass silently — the brain-side rule
(`src-tauri/src/librarian/synthesis.rs:1048-1057`) and the scoped-match
rule (`src-tauri/src/config/hub_resolver.rs:398-408`) both fail loud.
`check` refuses (exit 1, section 5.3) when the hub's areas file is
unloadable; it never reports a false "clean".

## 6. Refusal paths (both commands)

Both commands refuse, never degrade, and reuse the existing texts. `check`
refusals exit 1 and print their own JSON error object in JSON mode
(section 5.3); `set` refusals exit 1 as errors.

1. **Unconfigured `wisdom.areas_paths`:** the rename text
   (`tools/src/cmds.rs:2093-2099`). This text also covers `wisdom` present
   with an EMPTY `areas_paths` map. It also covers a `wisdom` block that
   `WisdomConfig::from_value` dropped fail-closed (duplicate areas-file
   directories, or a relative areas path;
   `src-tauri/src/config/mod.rs:1157`, `:1180`, `:1204-1210`). For that
   dropped-block case `check` surfaces the drop diagnostic alongside the
   refusal, so a misconfiguration never masquerades as plain
   "unconfigured".
2. **Unknown hub key:** the `areas_rename` text that lists all configured
   keys (`src-tauri/src/db/areas_rename.rs:81-96`), reworded per command
   ("set refused" / "check refused" in place of "rename refused").
3. **Unloadable areas file:** `check` refuses (section 5.4).
   `set --force` overwrites it after validation, since the target content
   is fully supplied by the caller and validated fresh. Plain `set` (no
   `--force`) on an unloadable existing file refuses, because overwrite
   requires `--force` anyway. `set`'s existing/unloadable branching tests
   file EXISTENCE first (`load_areas_file` errors "areas file not found"
   on a missing path, `hub_resolver.rs:155-156`); "load failed" is not the
   existence signal.
4. **Schema too old:** the rename dry-run pattern
   (`tools/src/cmds.rs:2103-2115`). `set` does not read fact tables, so
   only `check` needs this: without the `area` column (pre-V30,
   `src-tauri/src/db/connection.rs:1398`), `check` refuses with the
   upgrade hint. `check` never migrates; it opens the database read-only
   (`tools/src/cmds.rs:2073-2085` precedent).
5. **Same-survivor collision:** the §3.3 fail-closed rule
   (`detect_collision`, `src-tauri/src/config/hub_resolver.rs:271-282`).
   Both commands refuse, like `areas_rename`
   (`src-tauri/src/db/areas_rename.rs:114-115`).
6. **Dead or unresolvable hub:** the rename refusal
   (`live_survivor`, `src-tauri/src/db/areas_rename.rs:118-120`). Both
   commands reuse it.
7. **`set` on an existing file without `--force`:** refuse (section 4.3.4).
8. **Missing `brain.db`:** both commands need the brain (`set` for
   collision and dead-hub checks through `configured_survivors` /
   `live_survivor`; `check` for finding (c)). Both open `brain.db`
   READ-ONLY and never run `migrate_brain_db`. On a missing database both
   refuse the way rename does (`tools/src/cmds.rs:2066-2071`, the
   "run ingest first" hint). The skill's first `set` on a fresh machine
   therefore needs an ingested brain first; section 9 tests it.

## 7. INTENT alignment

INTENT rule 1 (`INTENT.md:78-84`): no agent tool may add, change, approve,
or archive facts in the database. CTI INTENT rule 7 (CTI #97, status
comment 2026-11-28): the pack edits a repo file directly, and it sets CT
settings ONLY through CT's own commands.

- `set` writes the repo's areas file — a repo file, which the agent may
  edit directly under rule 7. It writes no brain state at all: no database
  connection write, no outbox row, no `curated_agent_log` row. The ONE
  config write it may perform — recording
  `wisdom.areas_paths[<hub>] = <abs path>` — goes through CT's own config
  command with dry-run preview and `--yes`, per owner decision 5, which is
  exactly the rule-7-clean path.
- `check` READS the brain (the `area` column, section 5.1c) and READS the
  disk. It writes nothing anywhere.
- Neither command writes a fact. Rule 1 is untouched. This mirrors the
  areas spec §12.5 reasoning in reverse: that spec justified ONE
  `curated_agent_log` row for a brain-writing rename; these commands
  write no brain state, so they write no audit row.
- Remedy rule for the skill: for finding (c) the skill may add the missing
  area to the file (a repo write) but must NOT run
  `ct wisdom areas rename` itself. Rename is a brain write and stays
  owner-invoked, per the areas spec §12.5. This keeps CTI #97's "writes
  nothing to the brain" true end to end.

## 8. Files this spec touches

- `tools/src/bin/ct.rs`: `AreasCmd::Set` and `AreasCmd::Check` variants
  (beside `Rename`, `tools/src/bin/ct.rs:508-525`) and their dispatch
  arms (`tools/src/bin/ct.rs:956-958`). The dispatch needs a nested
  `match cmd` inside the `WisdomCmd::Areas` arm (the `Scheme` shape at
  `:949-955`), not only sibling arms.
- `tools/src/cmds.rs`: `wisdom_areas_set_cmd` and `wisdom_areas_check_cmd`
  — thin shells in the `wisdom_areas_rename_cmd` pattern
  (`tools/src/cmds.rs:2062`). `wisdom_areas_check_cmd` catches its own
  refusals and detectable runtime failures and returns `Ok(1)` with its
  own JSON error output (section 5.3); it never bails to the dispatcher.
- `src-tauri/src/config/hub_resolver.rs`: VISIBILITY-ONLY change. Make
  `checkout_root` (`:199`) and `match_area` (`:562`) `pub(crate)`. No
  behavior change. `match_area` stays first-match-per-path; finding (b)
  compiles per-pattern GlobSets in the new check module instead, from
  `AreasFile.areas`, preserving file order.
- `src-tauri/Cargo.toml`: add the `ignore` crate (gitignore-honoring walk
  for `check`; budgeted here the way the parent spec budgeted `globset`).
  `walkdir` is already a dependency (`src-tauri/Cargo.toml:45`).
- NEW `src-tauri/src/db/areas_set.rs`: validation, preview, atomic write
  (write-to-temp, rename into place), refusals. Lib-side unit tests in its
  `mod tests`, the `areas_rename.rs` layout (`src-tauri/src/db/areas_rename.rs:1-33`).
- NEW `src-tauri/src/db/areas_check.rs`: the three finding classes, the
  report structs (Serialize for `--json`), exit-code mapping. Lib-side
  unit tests in its `mod tests`.
- `src-tauri/src/db/mod.rs`: two module declarations.
- NEW `tools/tests/ct_areas_set.rs` and `tools/tests/ct_areas_check.rs`:
  contract tests, the `tools/tests/ct_areas_rename.rs` layout
  (`tools/tests/ct_areas_rename.rs:1-13`).

No change to `areas_rename.rs`, `synthesis.rs`, `commit.rs`,
`connection.rs`, or INTENT.md.

## 9. Test plan

Contract tests follow `tools/tests/ct_areas_rename.rs`: each test runs the
built `ct` binary against a seeded fixture brain
(`tools/tests/ct_areas_rename.rs:1-13` states the split; lib unit tests
live beside the db modules).

`ct_areas_set.rs`:

1. Happy path: `set --stdin --yes` on a hub whose `wisdom.areas_paths` key
   is configured but whose file does not exist yet writes the file; the
   bytes parse through `parse_areas_file`; the summary line prints.
2. Refusal: unknown hub key. Assert the error lists all configured keys.
3. Refusal: unconfigured `wisdom.areas_paths`. Assert the rename refusal
   text form.
4. Refusal: existing file without `--force`. Assert nothing written.
5. Happy path: `set --force --yes` replaces an existing file's bytes,
   verbatim, preserving comments.
6. Refusal: duplicate area names in `--stdin` input. Assert nothing
   written.
7. Refusal: case-only near-duplicate names (`Deploy` + `deploy`). Assert
   nothing written.
8. Refusal: invalid glob pattern. Assert nothing written.
9. Dry-run default: `set --stdin` (no `--yes`) validates and previews;
   the file does not exist afterward.
10. Refusal: `--stdin` together with inline `--area`. Assert mutual
   exclusion error.
11. Refusal: configured path whose parent directory is missing. Assert
   nothing written and the refusal names the missing directory.
12. Refusal: missing `brain.db`. Assert the "run ingest first" form
   (section 6.8).
13. Unit test: a duplicate YAML key fed to `parse_areas_file` errors
   (pins the serde_yaml behavior, replacing the old silent-collapse claim).

`ct_areas_check.rs`:

1. Happy path (clean): a hub whose patterns cover the checkout and whose
   stored areas all resolve exits 0 and prints `check: 0 finding(s)`.
2. Finding (a): a file under the checkout matching no pattern appears
   under `uncovered`; exit 3.
3. Finding (b): a pattern matching nothing on disk appears under
   `dead patterns`; exit 3.
4. Finding (c), EXACT compare: a fact row whose `area` names an undefined
   area appears under `unknown stored areas` with its row count; exit 3.
   A stored `Deploy` against a file defining `deploy` IS a finding, and
   the finding labels the mismatch as case-only.
5. Ignored-build-dir fixture: a directory that is gitignored (and one that
   is hard-skipped, e.g. `target/`) under the checkout produces NO
   uncovered findings, and the walk terminates quickly.
6. Refusal: unconfigured `wisdom.areas_paths`; exit 1 with parseable
   error output.
7. Refusal: unknown hub key; exit 1.
8. Refusal: unloadable areas file; exit 1, never a false clean.
9. Refusal: pre-V30 schema; exit 1 with the upgrade hint, and `check`
   never migrates (it opens the database read-only;
   `tools/src/cmds.rs:2142-2146` precedent:
   `areas_rename_dry_run_on_pre_v30_db_writes_nothing`).
10. `--json` mode: the report object parses and matches the section 5.3
    shape, including `clean` and `error` keys.
11. Refusal: same-survivor collision; exit 1.
12. Refusal: missing `brain.db`; exit 1 with its own JSON error object on
    stdout (never the dispatcher's stderr-only path).

Each lib module additionally carries the unit tests its `mod tests` needs
(validation order, atomic-write failure leaving the old file intact, and
the merge-group count query binding the expanded id list through
`in_placeholders` + `params_from_iter`, the `areas_rename.rs` precedent).

## 10. Rejected alternatives

1. **`set` generates a starter file from the repo layout.** Rejected for
   this lane: generation is heuristic, belongs with the CTI skill that
   sees the repo, and would make `ct` non-deterministic. Section 12
   records the owner recommendation.
2. **Merge semantics for `set` on an existing file.** Rejected: a merge
   needs conflict rules (same name, different patterns) with no
   consumer-pull for them. Replace-with-`--force` is predictable.
3. **`check --all` over every configured hub.** Rejected for this lane:
   mixed-hub reports complicate the exit code and the JSON shape. One hub
   per call keeps the skill's loop trivial.
4. **Plain-text-only `check` output.** Rejected: the CTI skill needs a
   machine-parsable report; the house already has the `--json` flag
   convention on every subcommand.
5. **A new top-level `ct areas` command.** Rejected: `WisdomCmd::Areas`
   exists and rename lives there; splitting the family breaks discovery.
6. **Silent overlap handling in `set`.** Rejected: overlap is legal (order
   resolves it, §3.2) but invisible; a printed warning surfaces it without
   refusing.
7. **Exit 1 for findings, exit 2 for refusal (original draft).** Rejected:
   the house contract already means 1 = error and 2 = no results
   (`tools/src/bin/ct.rs:739-761`), and clap usage errors exit 1, so a
   skill would loop on its own typos. Findings move to 3; refusals join
   the house error code 1, printed by the command itself.
8. **A NOCASE compare for finding (c).** Rejected: every consumer of
   `area` compares byte-exactly (section 5.1c); NOCASE would report
   `check: 0 finding(s)` over a broken SCOPED binding.

## 11. Cite note

Cites name the worktree branch `lane4-wisdom-areas-cli` at base
`c0959527` (v3.21.0). Line numbers may shift; reviewers re-locate by
symbol name if a line moves.

## 12. Owner decisions (stop for approval)

1. **Does `set` generate a starter file from a repo layout, or only
   accept explicit entries?**
   Recommendation: explicit entries + validation only. The CTI #97 skill
   does the generation, since it sees the repo and can ask the owner;
   `ct` stays deterministic.
2. **Overwrite semantics for `set` on an existing file?**
   Recommendation: refuse without `--force`; `--force` replaces the whole
   file. No merge, no in-place edit. Note for the skill path: the
   supported update flow is read → edit → `set --stdin --force --yes`;
   the skill always passes both flags, so the guard protects humans, not
   the skill.
3. **`check` scope: one hub or all configured hubs?**
   Recommendation: one hub per invocation via `--hub <entity id>`, the
   rename selector precedent. The skill loops over hubs itself. Recorded
   usability cut: the skill must learn the hub's entity id without a
   `ct areas list` command, and without reading `config.json` directly
   (CTI rule 7). If this blocks the skill, a follow-up lane may add a
   `--path` selector built on `longest_prefix_match` or a small list
   surface; not in this lane.
4. **Machine-parsable output shape and exit codes for `check`?**
   Recommendation: a `--json` flag printing one report object through the
   house `print_json` convention, per section 5.3. Exit codes: 0 clean,
   1 refusal/error (the house error code; the command catches its own
   refusals and prints its own JSON error object, never via the
   dispatcher; clap usage errors and unplanned errors also exit 1 but
   print no stdout JSON), 3 findings (doctor-style, clear of the house
   meanings of 1 and 2). This replaces the draft's 0/1/2 scheme.
5. **How does `set` register the hub in `wisdom.areas_paths`?** The
   CTI #97 status comment (2026-11-28T16:08Z) requires the skill's first
   flow to end with the key present: CT reads an areas file only through
   that entry, CT has no command that sets it today, and CTI rule 7 bars
   the pack from hand-editing brain config. Without a path, the skill's
   first flow cannot finish.
   Options:
   (i) `set` also records `wisdom.areas_paths[<hub>] = <abs path>`
   through CT's own config command, dry-run preview + `--yes`.
   (ii) A sibling `register` subcommand for the config write alone.
   (iii) Registration stays an owner hand step, and CTI #97 records that.
   **RATIFIED:** option (i), approved by the owner 2026-11-28 (recorded
   in the Status line) — the smallest fix that makes the CTI #97 flow
   possible and stays rule-7-clean. Sections 4.3.7 and 7 are written
   against option (i).

## 13. Errata — delivery-time records (2026-12-01, owner-CONFIRMED 2026-12-01)

Rulings made during delivery (T5–T7 review cycles), each confirmed by
the owner 2026-12-01; items unchanged. The confirmation is recorded in the
PR #409 body disposition ledger
(https://github.com/equationalapplications/curated-thoughts/pull/409) and
the vault handoff
`records/handoffs/2026-12-02-handoff-ct-lane4-merged-lane5-spec-kickoff.md`.
Recorded here because the in-flight LEDGER carrying them is deleted in the
same cleanup commit.

1. **Dot-file walk invisibility (§5.1a) — spec-literal behavior stands.**
   A delegated default (dot-entries invisible to the walk) was REVERTED at
   the T5 delta review: pruning any file class the matcher still routes
   makes patterns targeting it report DEAD while `match_area` still routes
   it — walk/matcher disagreement. Current behavior: `.gitignore` (etc.)
   ARE walked and DO surface as uncovered findings. Reviving invisibility
   needs a §5.1a amendment PLUS matcher-side design (refuse or downgrade
   dot-file patterns).
2. **Symlinked files — KNOWN EXCLUSION, pinned by test.** With
   `follow_links(false)`, symlinked files are never enumerated: never
   uncovered, and a pattern matching only a symlink reports dead. Same
   disagreement class as erratum 1; escalate together if the owner wants
   links walked.
3. **`truncated` report key (§5.3) — exit 3 chosen over refusal.** §5.1a
   mandates the cap marker, but the rev-2 §5.3 JSON example omitted it
   (spec-internal conflict). Resolved per §5.4 (never a false clean): the
   report carries `truncated: bool`, a truncated walk is never clean
   (exit 3), and text mode now says WHY (T7 review M1: marker line +
   summary suffix). The owner may prefer a refusal (exit 1) instead — a
   one-line change in `areas_check_hub`.
4. **Symlinked areas-file target — `set` replaces the link.** Write-to-temp
   + rename does not follow symlinks: a symlinked areas file is REPLACED by
   a regular file, so a dotfiles-managed areas file must be re-linked after
   `set`. Owner-confirmable; follow-the-link or refuse-on-symlink are the
   alternatives.
5. **Empty pattern list — the loader accepts; `set` refuses.** An
   intermediate delivery fold briefly rejected an empty pattern list
   (`docs: []`) inside the SHARED parser, changing load-time behavior for
   pre-existing areas files — a violation of this spec's VISIBILITY-ONLY
   contract for `hub_resolver.rs` (§8). Reverted at T4 review (Fable,
   cycle 1). Shipped behavior: the loader ACCEPTS an empty pattern list
   (the area matches nothing; its files surface as uncovered findings),
   while `set` REFUSES an area with no patterns at authoring time
   ("remove the area or give it at least one pattern"). Owner-confirmable.
