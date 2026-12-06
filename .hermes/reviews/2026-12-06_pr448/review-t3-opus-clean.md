I checked the diff against the repo. Note that HEAD has moved since this diff was made: commit `92b53cf8` already fixes the wrong line counts, the "titles permanent" wording and the missing trailing newlines, so I've left those out. That commit also brings in a new problem (MAJOR-1 below).

## Review: INTENT charter revision (`origin/main...HEAD`)

### BLOCKER
None.

### MAJOR

**MAJOR-1 — Scratch files from the work session are committed.** At HEAD, commit `92b53cf8` adds `.hermes/pr-body.md` (+30) and `.hermes/review-2-sonnet.md` (+31). Neither is a deliverable, and the spec's Deliverables list doesn't mention them. `AGENTS.md` (Lifecycle) says transient scaffolding is deleted in the same PR. A review transcript and a PR-body draft would be merged into `main` permanently. Remove them with `git rm --cached`, and add `.hermes/` to `.gitignore`.

**MAJOR-2 — Some class-wide owner exceptions were moved into INTENT-ranked text and some were left behind, with no consistent rule.**
- `CONTRIBUTING.md:211` adds "Approved divergence (owner, #346 D3)" under §Mechanics Rule 12. This is a section INTENT incorporates, so the text now carries INTENT's authority. The source, `specs/2026-12-03-contradiction-precedence/spec.md:33-39`, deliberately kept it at spec level: "`INTENT.md` is untouched by design." None of the owner rulings O1–O10 or the four execution folds approve moving it up.
- It also contradicts INTENT's own new wording. `INTENT.md:359` says CT "never invents its own" states and operations, while the incorporated mechanics carve out an exception to that.
- The same spec has another class-wide exception: the **opt-out exception to INTENT rule 4** at `spec.md:40-43` (opted-out ingests don't apply supersessions). It was **not** carried over. Yet `CONTRIBUTING.md:66` says standing whole-class rulings live in §Standing exceptions, which lists only E1. The new rule 4 is absolute: "Fixed, published rules decide it at once" (`INTENT.md:245`). Under the new chain in `AGENTS.md:5-8`, the shipped opt-out behaviour now contradicts an incorporated rule.
- **Fix:** move both items into §Standing exceptions (for example E2 for D3 and E3 for the opt-out exception), and get owner sign-off for each. Alternatively, keep them at spec level and drop line 211. Also soften "never invents" or point it at the exception.

**MAJOR-3 — The false privacy sentence this PR removes is still quoted as INTENT elsewhere.** The spec's Problem section says "Strict privacy mode cuts all networking" is literally false, and this PR deletes it. But other files still quote it as current INTENT:
- `docs/ROADMAP.md:122` and `docs/ROADMAP.md:133-134` ("keyed to INTENT rule 11's 'cuts all networking'"). AGENTS.md calls this file the roadmap's status carrier.
- `src-tauri/src/inference/mod.rs:439` and `src-tauri/src/librarian/synthesis.rs:380`, in code comments.

Execution fold 4 (`spec.md:73`) only swept `AGENTS.md` and `README.md`. The rule numbers still work, but the quoted text now points to a promise INTENT no longer makes. Re-word these to cite rule 11.1/11.2. Because the PR is docs-only, the two comment edits could instead be logged as an opportunistic follow-up in the spec's Non-goals.

### MINOR

**MINOR-1 — The review ladder lost its INTENT authority without an explicit ruling.** It used to be INTENT text ("How changes are made" step 3, including the 2026-11-27 ruling that lets a second Claude review replace GLM). Now it sits in a section INTENT doesn't incorporate (`CONTRIBUTING.md:29-36`), so a spec could override it. O9 says CONTRIBUTING is "incorporated by reference" without saying which sections. Part 7 (`INTENT.md:443`) keeps "at least two independent reviews" but drops "AI". Either incorporate §Review ladder or record that the owner chose this.

**MINOR-2 — AGENTS.md and CONTRIBUTING disagree on where standing rulings live.** `AGENTS.md:25` says "Standing owner rulings on gates live in §Standing exceptions". But G3, a whole-class owner ruling from 2026-11-27, is at `CONTRIBUTING.md:51` under §Benchmark gates, and the review-ladder ruling is under §Review ladder. Either move them or say "in CONTRIBUTING.md".

**MINOR-3 — "#346 D3" points to two different things.** The contradiction-precedence spec has a merge-gate D3 (the scheduled-link divergence, `spec.md:33`) and a ROADMAP D3, cited as R2 (no delivery gating, `spec.md:357`). `CONTRIBUTING.md:134` and `CONTRIBUTING.md:211` say "D1–D3" and "#346 D3" without saying which. Cite them as "merge-gate D3 (2026-12-04)".

**MINOR-4 — INTENT-ranked text depends on a spec file.** `CONTRIBUTING.md:132-134` defers the contradiction rules to `specs/.../spec.md §5.1`. That reverses the authority chain: editing the spec would quietly change INTENT-ranked meaning. INTENT rule 4 already restates R3 and R4 in full, so make the pointer a history reference only ("recorded in", not "come from").

**MINOR-5 — A scope boundary was added without approval.** Part 6 now says "No … multi-tenant cloud". The old INTENT only said "no user accounts", and the O-list doesn't approve this addition. It's harmless, but it's a substantive charter change; get an owner acknowledgement or drop the phrase.

**Checked and correct:** `is_loopback_url`, `allows_*` and `set_privacy_mode_config` (it clears the pairing token on leaving Connected); the Connected migration for existing pairings; all three Strict refusal strings; `strict_no_egress.rs`; `calibrate_wisdom_gate.rs`; the "Wisdom gate floors" section of `docs/config-reference.md`; the `wiki_outbox_events` outbox; and the `ct proposals review` refusal of piped stdin (`tools/src/cmds.rs:2451`).

**Verdict:** Needs changes. MAJOR-1 and MAJOR-2 must be fixed before merge, and MAJOR-3 should be fixed in the same PR.