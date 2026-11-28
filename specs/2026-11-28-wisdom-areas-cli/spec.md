# `ct wisdom areas set` + `check`: CLI for areas files (Lane 4, CTI #97)

**Date:** 2026-11-28
**Status:** Draft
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

## 2. Consumers

1. **The CTI #97 skill (primary).** An agent drives both commands
   non-interactively through shell. `set` must accept scripted input. `check`
   must return a script-friendly exit code and a machine-parsable report.
2. **The owner.** The owner runs both commands by hand, as they run
   `ct wisdom areas rename` today.

## 3. Settled decisions (do not re-ask)

- The clap group `WisdomCmd::Areas` (`tools/src/bin/ct.rs:500-503`) and its
  `AreasCmd` enum (`tools/src/bin/ct.rs:508`) exist. Both new subcommands
  join THIS group. No new top-level command.
- Both commands follow the thin-CLI-over-db-module pattern that
  `wisdom_areas_rename_cmd` (`tools/src/cmds.rs:2062`) sets: the CLI opens
  the brain, loads config, and prints; a lib module holds the rules.
- Both commands reuse `hub_resolver.rs` resolution. No new resolution logic.
  The rename module already reuses `configured_survivors`,
  `detect_collision`, `live_survivor`, and `load_areas_file`
  (`src-tauri/src/db/areas_rename.rs:21-23`); the new db modules do the same.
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
- The vocabulary rule of record is §6.6 of the areas spec: a fact naming an
  area outside the loaded vocabulary drops with a report
  (`src-tauri/src/librarian/synthesis.rs:1039-1090`), and a configured hub
  whose areas file failed to load never silently passes
  (`src-tauri/src/librarian/synthesis.rs:1048-1057`, keyed on
  `areas_configured` at `src-tauri/src/librarian/synthesis.rs:1376`). The
  loaded vocabulary structure is `AreasVocab`
  (`src-tauri/src/librarian/synthesis.rs:656`), built through
  `load_areas_file` (`src-tauri/src/config/hub_resolver.rs:193-195`).
  `check` finding (c) reports the same drift from the tool side.
- Dry-run default on any write, `--yes` to execute: the rename precedent
  (`tools/src/cmds.rs:2053-2061`). A dry run must not migrate the database
  (`tools/src/cmds.rs:2073-2085`).
- INTENT rule 1 stands (`INTENT.md:78-84`): agents never write facts.
  Neither new command writes brain fact state. Section 9 states exactly
  what each command writes.

## 4. `ct wisdom areas set`

### 4.1 Purpose

Create or replace one hub's areas file. The CTI #97 skill computes the
entries from the repo layout and hands them to `set`. `set` validates and
writes. `set` generates nothing from the repo itself (owner decision (a),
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
    /// Overwrite an existing areas file. Without it, an existing file
    /// refuses (owner decision (b), section 12).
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
pairs, so a human can set one small file without a heredoc. `--stdin` and
inline `--area` are mutually exclusive.

### 4.3 Behavior

1. `set` resolves the hub exactly as `areas_rename` does: the exact
   `wisdom.areas_paths` key, no path resolution, no fuzzy lookup. An unknown
   hub refuses with the error that lists all configured keys
   (`src-tauri/src/db/areas_rename.rs:88-104`, the refusal text precedent).
2. `set` validates the full candidate file BEFORE any write:
   - YAML must parse through `parse_areas_file`
     (`src-tauri/src/config/hub_resolver.rs:80-119`). Malformed input is an
     error with no partial state.
   - Duplicate area names refuse. YAML mappings silently collapse duplicate
     keys, so `set` must detect duplicates in the raw input text or the
     parsed pair list and refuse loudly. Name comparison is exact
     (NOCASE folding is NOT applied to file names; §6.6 compares NOCASE
     against stored facts, but the file defines the spelling).
   - Pattern overlap rules follow the areas spec §3.2: the first area whose
     pattern matches wins, in file order. `set` permits overlapping
     patterns (order resolves them) but must PRINT a warning line per
     overlap it detects. Overlap is not an error.
3. On `--yes` with no existing file: `set` writes the file and prints one
   summary line naming the hub, the file path, and the area count.
4. On `--yes` with an existing file and no `--force`: refuse. Never merge.
   The owner decision (b) in section 12 covers the `--force` semantics.
5. On `--yes --force`: replace the whole file. No merge, no diff-apply.
   `set` must not edit an existing file in place; it replaces the bytes.
6. Without `--yes`: print the validated preview (hub, target path, area
   names with pattern counts, would-overwrite flag) and write NOTHING.
7. `set` writes ONLY the areas file named by the configured
   `wisdom.areas_paths` key for `--hub`. It writes no config, no brain
   state, no database row. If the key is missing from
   `wisdom.areas_paths`, `set` refuses — it never infers a path.

### 4.4 Why `set` does not generate from a repo layout

Generation needs repo-layout heuristics (directory naming, file grouping).
Those belong in the CTI #97 skill, which sees the repo and can ask the
owner. Keeping generation out of `ct` keeps this lane small and keeps `ct`
deterministic. This is owner decision (a); section 12 records the
recommendation.

## 5. `ct wisdom areas check`

### 5.1 Purpose

Report drift for one hub, in three finding classes, per the areas spec
§14.5 deferral:

- **(a) Uncovered files:** files in the live hub checkout matching NO area
  pattern. The checkout root is the parent directory of the hub's areas
  file (`checkout_root`, `src-tauri/src/config/hub_resolver.rs:199-204`).
  The walk enumerates files under the root and matches each path RELATIVE
  to the root, the §9.3 matching form (`match_area`,
  `src-tauri/src/config/hub_resolver.rs:562-575`). The walk skips
  `.git/` and the areas file itself.
- **(b) Dead patterns:** patterns matching NOTHING on disk. Reported per
  area name with its pattern.
- **(c) Unknown stored area names:** area names the brain's stored facts
  use that the areas file does not define. Stored facts carry area in the
  `llm_wiki_entries.area` column, added by migration V30
  (`src-tauri/src/db/connection.rs:1398`); the value rides the `fact_add`
  payload (`src-tauri/src/db/commit.rs:1722`, payload field at
  `src-tauri/src/db/commit.rs:1289`) and the outbox payload
  (`wiki_fact_outbox_payload`, `src-tauri/src/db/commit.rs:1249` region).
  `check` runs `SELECT DISTINCT area FROM llm_wiki_entries WHERE entity_id
  IN :repo_group AND area IS NOT NULL` over the hub's merge group
  (`cluster_ids`, the §9.2 merge-group expansion
  `src-tauri/src/config/hub_resolver.rs:453-456`) and reports each distinct
  value the loaded areas file does not define. Comparison follows §6.6:
  NOCASE.

### 5.2 CLI surface (clap sketch)

```rust
/// Check one hub's areas file against the disk and the brain (lane 4).
/// Exit 0 when clean; exit 1 when any finding exists; exit 2 on refusal.
Check {
    /// The hub's entity id, named DIRECTLY by its configured
    /// `wisdom.areas_paths` key.
    #[arg(long)]
    hub: String,
    /// Print the report as JSON (owner decision (d), section 12).
    #[arg(long)]
    json: bool,
},
```

Scope is ONE hub per invocation (owner decision (c), section 12). No
`--yes`, no write: `check` is read-only.

### 5.3 Report and exit-code contract

Text mode follows the doctor conventions (`src-tauri/src/doctor/mod.rs:17-27`):
typed, one `ERROR`-style finding block per class, one line per finding,
and a summary count. Doctor uses distinct exit codes per remediation class
(`src-tauri/src/doctor/mod.rs:5-10`); `check` follows that shape.

Text mode shape:

```text
hub: <entity id>
file: <absolute areas-file path>
uncovered (N): <relative path>
  ...
dead patterns (N): <area>: <pattern>
  ...
unknown stored areas (N): <name> (M fact rows)
  ...
check: N finding(s)
```

JSON mode (`--json`) prints one object via `print_json`
(`tools/src/paths.rs:27`, re-exported through `cli_common`; the house
`--json` convention: most `ct` subcommands carry a `json: bool` flag and
print `serde_json::to_string_pretty`, e.g. the `SchemeCmd` siblings at
`tools/src/bin/ct.rs:531-533`). `AreasCmd::Rename` carries no `json` flag
today (`tools/src/bin/ct.rs:508-528`); `check` adds the first one to this
group. The dispatch arms live at `tools/src/bin/ct.rs:956-958`:

```json
{
  "hub": "<entity id>",
  "file": "<absolute areas-file path>",
  "clean": false,
  "uncovered_files": ["<relative path>"],
  "dead_patterns": [{"area": "<name>", "pattern": "<glob>"}],
  "unknown_stored_areas": [{"area": "<name>", "fact_rows": 3}]
}
```

Exit codes:

- `0`: no findings. `clean` is `true`.
- `1`: one or more findings of class (a), (b), or (c). The skill treats 1
  as "act, then re-run".
- `2`: refusal (unconfigured, unknown hub, unloadable file, schema too
  old, collision). The refusal prints to stderr; JSON mode prints the
  refusal as a JSON object with an `error` key on stdout, so a scripted
  caller always gets parseable output.

### 5.4 Loud-failure rule for `check`

A configured hub whose areas file fails to load must report class (c)
finding risk, not pass silently — the brain-side rule
(`src-tauri/src/librarian/synthesis.rs:1048-1057`) and the scoped-match
rule (`src-tauri/src/config/hub_resolver.rs:398-408`) both fail loud.
`check` refuses with exit 2 when the hub's areas file is unloadable; it
never reports a false "clean".

## 6. Refusal paths (both commands)

Both commands refuse, never degrade, and reuse the existing texts:

1. **Unconfigured `wisdom.areas_paths`:** the rename text
   (`tools/src/cmds.rs:2093-2099`). Exit 2 for `check`; nonzero error for
   `set`.
2. **Unknown hub key:** the `areas_rename` text that lists all configured
   keys (`src-tauri/src/db/areas_rename.rs:88-104`), reworded per command
   ("set refused" / "check refused" in place of "rename refused").
3. **Unloadable areas file:** `check` refuses with exit 2 (section 5.4).
   `set --force` overwrites it after validation, since the target content
   is fully supplied by the caller and validated fresh. Plain `set` (no
   `--force`) on an unloadable existing file refuses, because overwrite
   requires `--force` anyway.
4. **Schema too old:** the rename dry-run pattern
   (`tools/src/cmds.rs:2103-2115`). `set` does not read fact tables, so
   only `check` needs this: without the `area` column (pre-V30,
   `src-tauri/src/db/connection.rs:1398`), `check` refuses with exit 2 and
   the upgrade hint. `check` never migrates; it opens the database
   read-only (`tools/src/cmds.rs:2073-2085` precedent).
5. **Same-survivor collision:** the §3.3 fail-closed rule
   (`detect_collision`, `src-tauri/src/config/hub_resolver.rs:271-282`).
   Both commands refuse with exit 2 / error, like `areas_rename`
   (`src-tauri/src/db/areas_rename.rs:114-115`).
6. **`set` on an existing file without `--force`:** refuse (section 4.3.4).

## 7. INTENT alignment

INTENT rule 1 (`INTENT.md:78-84`): no agent tool may add, change, approve,
or archive facts in the database.

- `set` writes ONLY the repo's areas file. It writes no brain state at
  all: no database connection write, no config edit, no outbox row, no
  `curated_agent_log` row. It is a file-write tool, the same class as the
  owner editing `.ct-areas.yaml` by hand.
- `check` READS the brain (the `area` column, section 5.1c) and READS the
  disk. It writes nothing anywhere.
- Neither command writes a fact. Rule 1 is untouched. This mirrors the
  areas spec §12.5 reasoning in reverse: that spec justified ONE
  `curated_agent_log` row for a brain-writing rename; these commands
  write no brain state, so they write no audit row.

## 8. Files this spec touches

- `tools/src/bin/ct.rs`: `AreasCmd::Set` and `AreasCmd::Check` variants
  (beside `Rename`, `tools/src/bin/ct.rs:508-533`) and their dispatch arms
  (`tools/src/bin/ct.rs:956-958`).
- `tools/src/cmds.rs`: `wisdom_areas_set_cmd` and `wisdom_areas_check_cmd`
  — thin shells in the `wisdom_areas_rename_cmd` pattern
  (`tools/src/cmds.rs:2062`).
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

No change to `hub_resolver.rs`, `areas_rename.rs`, `synthesis.rs`,
`commit.rs`, `connection.rs`, or INTENT.md.

## 9. Test plan

Contract tests follow `tools/tests/ct_areas_rename.rs`: each test runs the
built `ct` binary against a seeded fixture brain
(`tools/tests/ct_areas_rename.rs:1-13` states the split; lib unit tests
live beside the db modules).

`ct_areas_set.rs`:

1. Happy path: `set --stdin --yes` on an unconfigured-path hub writes the
   file; the bytes parse through `parse_areas_file`; the summary line
   prints.
2. Refusal: unknown hub key. Assert the error lists all configured keys.
3. Refusal: unconfigured `wisdom.areas_paths`. Assert the rename refusal
   text form.
4. Refusal: existing file without `--force`. Assert nothing written.
5. Happy path: `set --force --yes` replaces an existing file's bytes.
6. Refusal: duplicate area names in `--stdin` input. Assert nothing
   written.
7. Refusal: invalid glob pattern. Assert nothing written.
8. Dry-run default: `set --stdin` (no `--yes`) validates and previews;
   the file does not exist afterward.
9. Refusal: `--stdin` together with inline `--area`. Assert mutual
   exclusion error.

`ct_areas_check.rs`:

1. Happy path (clean): a hub whose patterns cover the checkout and whose
   stored areas all resolve exits 0 and prints `check: 0 finding(s)`.
2. Finding (a): a file under the checkout matching no pattern appears
   under `uncovered`; exit 1.
3. Finding (b): a pattern matching nothing on disk appears under
   `dead patterns`; exit 1.
4. Finding (c): a fact row whose `area` names an undefined area appears
   under `unknown stored areas` with its row count; exit 1. NOCASE
   comparison pinned: a stored `Deploy` against a file defining `deploy`
   is NOT a finding.
5. Refusal: unconfigured `wisdom.areas_paths`; exit 2.
6. Refusal: unknown hub key; exit 2.
7. Refusal: unloadable areas file; exit 2, never a false clean.
8. Refusal: pre-V30 schema; exit 2 with the upgrade hint, and the dry-run
   no-migration rule holds (`tools/src/cmds.rs:2142-2146` precedent:
   `areas_rename_dry_run_on_pre_v30_db_writes_nothing`).
9. `--json` mode: the report object parses and matches the section 5.3
   shape, including `clean` and `error` keys.
10. Refusal: same-survivor collision; exit 2.

Each lib module additionally carries the unit tests its `mod tests` needs
(validation order, atomic-write failure leaving the old file intact, and
the merge-group DISTINCT query binding the expanded id list).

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
   file. No merge, no in-place edit.
3. **`check` scope: one hub or all configured hubs?**
   Recommendation: one hub per invocation via `--hub <entity id>`, the
   rename selector precedent. The skill loops over hubs itself.
4. **Machine-parsable output shape for `check`?**
   Recommendation: a `--json` flag printing one report object through the
   house `print_json` convention, per section 5.3, plus typed exit codes
   0/1/2 in the doctor style. Refusals print an `error` key in JSON mode
   so scripted callers always get parseable stdout.
