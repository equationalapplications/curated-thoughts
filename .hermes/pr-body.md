# INTENT charter revision — PM-readable rewrite + CONTRIBUTING eviction

Closes nothing; companions: #445 (read-audit fail-closed), #446 (rule 8 recall filter), #447 (privacy UI copy). Spec: `specs/2026-12-06-intent-charter-revision/`.

## What this does

Rewrites `INTENT.md` as a **product charter a non-technical product owner can read end-to-end**, and evicts the engineering ledger into a new **`CONTRIBUTING.md`** that carries charter rank by incorporation. Docs-only — no code, schema, or wire changes.

- **INTENT.md** (458 lines): Parts 1–7 — why CT exists, plain-language concepts, privacy and data boundaries, product rules, who verifies, the Librarian, scope boundaries, quality bar. Rules **1–12 keep their numbers and titles permanently** (205 live "INTENT rule N" citations across 74 files). Rule 11 expands to clauses **11.1–11.10** verified against `src-tauri/src/privacy/{mod,enforce}.rs` and the shipped UI strings; rule 12 is a stub; **rules 13 (live brain) and 14 (degrade, never break, never silent) are new**.
- **CONTRIBUTING.md** (new): §Change process, §Review ladder, §Benchmark gates G1–G5, §Standing exceptions (**E1 only — the 2026-12-05 #396 waiver is deliberately not carried over**; it lives in that spec's Errata, the PR #439 body, and ROADMAP), §Mechanics by rule (all evicted detail arranged by rule number, including the former rule-12 body).
- **AGENTS.md**: authority chain incorporates the CONTRIBUTING sections; INTENT is cited by rule number/part name, never by line.
- **README.md**: links the [Company in a Box tutorial](https://equationalapplications.github.io/company-in-a-box-tutorial/) from the Integrations section (CTI was already linked).

## Accuracy fixes the old file needed

- "Strict privacy mode cuts all networking" was **false** (loopback services and local Ollama pulls work in Strict; sync pauses rather than drops). Replaced by clauses 11.1/11.2/11.5.
- The live mode names are now used verbatim: **Strict (default) / Ephemeral cloud inference / Connected agent (Cloud Bridge)**.
- Sync is described honestly: CT pushes changes as plain JSON to the configured `DATABASE_URL` Postgres and **adds no encryption** (11.5) — with UI-copy corrections tracked in #447.

## Citation continuity

Rules 1–12 map to themselves (11 gains clause numbers, 12 becomes a stub). Rules 13–14 are new; nothing previously cited them. The two pre-existing "rule 14" strings (`specs/2026-12-01-label-harvest/spec.md:55`, `synthesis.rs:9816`) are spec-local parser rules, unrelated; the loose "Rule 13" in `specs/2026-12-03-contradiction-precedence/investigation.md:97` is historical investigation prose, not a governing cite. The old "How changes are made" **step numbers** were never citable as rules and do not survive; the content now lives in CONTRIBUTING §Change process.

## Provenance

Owner-directed full-file redesign (thread 1574816807137841193, 2026-12-06). IOC series: three Opus 5.5 effort-high read-only consults, Claude session `eea87058`, **$9.82 total**; two consecutive consults agreed on the merged design (convergence bar met); owner approved all ten open items plus four execution folds; consult 3's confirmation pass caught the rule-14-vs-fail-closed wording defect fixed here. Verdicts archived in the equational-wiki vault, `records/investigations/2026-12-06-intent-charter-revision/../2026-12-06-intent-revision/`.

## Gates

Docs-only: no §Benchmark gate triggers (no behavior, wire, or store change). §Review ladder: two independent AI reviews + CI, then **merge held for the owner**.
