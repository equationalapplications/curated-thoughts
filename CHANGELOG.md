## [3.39.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.38.3...v3.39.0) (2026-12-14)

### Features

* **deposit:** kick failure persist reads back before reporting ([#482](https://github.com/equationalapplications/curated-thoughts/issues/482)) ([5eb044b](https://github.com/equationalapplications/curated-thoughts/commit/5eb044b70a50d6bc0204f3a2be236c17f3650133))
* **deposit:** stage pre-seed watcher outcomes and apply at seed time ([#479](https://github.com/equationalapplications/curated-thoughts/issues/479)) ([9424b0b](https://github.com/equationalapplications/curated-thoughts/commit/9424b0b1e563397a71635eb492b8be51fc2e8a62))
* **librarian:** unknown-target designed empty completes as designed empty ([#481](https://github.com/equationalapplications/curated-thoughts/issues/481)) ([2bdc8d5](https://github.com/equationalapplications/curated-thoughts/commit/2bdc8d5f1d6d5700a5a5f482c5a1ed3ab67e11a8))
* **pipeline:** ingest-leg errors advance queued_watcher to failed ([#484](https://github.com/equationalapplications/curated-thoughts/issues/484)) ([fd5b02a](https://github.com/equationalapplications/curated-thoughts/commit/fd5b02a1d74618a0ddb2de36ccbbfc1fb0dc18a1))
* **pipeline:** watcher worker gains the kick lane's config gate ([#483](https://github.com/equationalapplications/curated-thoughts/issues/483)) ([8e91797](https://github.com/equationalapplications/curated-thoughts/commit/8e91797b305b1e52a516139d3f471c46d0530b87))

### Bug Fixes

* **deposit:** task-1 controller fmt/clippy fixup — gate-caught rustfmt wrapping + cloned_ref_to_slice_refs on the plan's verbatim no-match arms ([839bc15](https://github.com/equationalapplications/curated-thoughts/commit/839bc15333bcb728b66dac6949c836ce9702fd69))
* **deposit:** task-3 controller gate fixup — wi_c test fixtures simulate a rooted V22-settled brain (v29 precedent: rootless in-memory opens defer V22 so the V25 deposit_kick_state table never exists) + rustfmt wrapping ([b79d8b2](https://github.com/equationalapplications/curated-thoughts/commit/b79d8b2ea88ad11c43f2b1676dc239e86585a38f))
* **librarian:** relativize the canonical source spelling against the canonicalized vault root ([aabfd5c](https://github.com/equationalapplications/curated-thoughts/commit/aabfd5c84163a0c18ee839621259563a086aaaa3))
* **librarian:** task-2 controller fmt/clippy fixup — ParsedSynthesisOutput type alias (clippy type_complexity on the 4-tuple return) + rustfmt wrapping ([5c7906f](https://github.com/equationalapplications/curated-thoughts/commit/5c7906fc9a9bee5b93498bed083d9d8237e50310))
* **pipeline:** epoch-guard the failure markers — superseded worker must not mark a row the replacement owns (CodeRabbit 4918288340, MAJOR) ([ff1be52](https://github.com/equationalapplications/curated-thoughts/commit/ff1be52e748bed86d517e6210c1b5bb79abcd918))
* **pipeline:** task-4 controller gate fixup — wi_d fixtures seed kick rows via a rooted V22-settled brain (3rd occurrence of the rootless-V22-deferral fixture pattern: the V25 deposit_kick_state table does not exist on rootless opens) + rustfmt wrapping ([9971516](https://github.com/equationalapplications/curated-thoughts/commit/997151621327808f377a8aa931f1fada8bc75c0b))
* **pipeline:** task-5 controller gate fixup — wi_e fixtures seed kick rows via a rooted V22-settled brain (4th occurrence of the rootless-V22-deferral fixture pattern) + rustfmt wrapping ([0951710](https://github.com/equationalapplications/curated-thoughts/commit/0951710219296d2589a71984657c760d4d4a4c16))
* **waveA:** battery-caught pin completions — v35_reopen_is_noop tail assert moves to V37 (plan Task 1 Step 3 tail-pin update, missed by the v35-named grep), deposit_pending_watcher_outcome gains its clear-vault SWEPT disposition + sweep DELETE (repo spec §2 S6 invariant) ([e3ddaff](https://github.com/equationalapplications/curated-thoughts/commit/e3ddaff2f1fdfdd012dd31eb23dcab13c1f18394))
* **waveA:** CodeRabbit fold sweep — serialize the flip against the seed, stage the observed file revision, make the apply recoverable, clear staged outcomes on failed-deposit cleanup ([b5d75d5](https://github.com/equationalapplications/curated-thoughts/commit/b5d75d5592f0073d8c9b8185c3c67b1f97e33b1d))
* **waveA:** CodeRabbit fold sweep CI repair — macOS symlink-root cleanup + deterministic T1 seed-abort trigger ([26b1e7e](https://github.com/equationalapplications/curated-thoughts/commit/26b1e7eacf074457d6dbc70aee4ed5ac9d147f72))
* **waveA:** T4 r1 folds — carry the privacy cause through the watcher non-outcome flip ([4cf8f96](https://github.com/equationalapplications/curated-thoughts/commit/4cf8f96f554275127a7ac623cd127b11298f909e))
* **waveA:** T4 r2 folds — re-land the lost V37 stamp-gate test, pin the staged privacy cause, repair receipts ([9ff99e0](https://github.com/equationalapplications/curated-thoughts/commit/9ff99e0d60ed24a2b37112d4f86a9562b1249f2f))
* **waveA:** task-1 controller fmt fixup remainder — rustfmt wrapping in connection.rs v37 tests (missed by the 839bc153 single-file commit) ([5c85074](https://github.com/equationalapplications/curated-thoughts/commit/5c850745fe3abd02ffbb4f244876041673d639de))
* **waveA:** task-1 controller gate fixup — v37 upgrade test fixture simulates a rooted V22-settled brain (plan-verbatim fixture contradicted the ladder's V22-deferral invariant; v29 precedent); errata renumber 17->20 (collision with existing Errata (17)) ([010bea0](https://github.com/equationalapplications/curated-thoughts/commit/010bea072634d72a2bea444e81a813cad54e2af4))
* **waveA:** whole-branch review r1 folds — stage-vs-seed re-probe closes the stranding window, dispatcher source-text pin, AGENTS_DEPOSIT_PREFIX reuse, redundant eligibility check dropped, v37 test placement, V35 comment alignment, test_only take semantics (2 MINOR + 5 NIT, all reviewer-suggested) ([ae4c3c3](https://github.com/equationalapplications/curated-thoughts/commit/ae4c3c3110918d85ab785bd48c3e53092fddab70))

## [3.38.3](https://github.com/equationalapplications/curated-thoughts/compare/v3.38.2...v3.38.3) (2026-12-14)

### Dependencies

* **deps:** bump cross-spawn 7.0.6 -> 7.1.2 (alerts [#131](https://github.com/equationalapplications/curated-thoughts/issues/131) [#135](https://github.com/equationalapplications/curated-thoughts/issues/135) [#137](https://github.com/equationalapplications/curated-thoughts/issues/137)) ([59ab774](https://github.com/equationalapplications/curated-thoughts/commit/59ab7744d1092bc43372556bb8b59cc07110f30b)), closes [#416](https://github.com/equationalapplications/curated-thoughts/issues/416)

## [3.38.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.38.1...v3.38.2) (2026-12-13)

### Bug Fixes

* align rebased-in [#493](https://github.com/equationalapplications/curated-thoughts/issues/493) rearm state lookup with the ReconcileScheduler rename ([940dedb](https://github.com/equationalapplications/curated-thoughts/commit/940dedbc34ee21bc10b3d14b73d3bcba6d4b8586))
* **cli:** fold Tier-4 cycle-1 review — 8 of 10 minors, 3 new verdict pins (PR [#491](https://github.com/equationalapplications/curated-thoughts/issues/491)) ([8281c57](https://github.com/equationalapplications/curated-thoughts/commit/8281c57ad07a39059825080c2ed7e90fb386dd8f))
* **db:** carry quote-fallback chunk into deposit-tier classification (fold CodeRabbit round 1, [#491](https://github.com/equationalapplications/curated-thoughts/issues/491)) ([e04dec8](https://github.com/equationalapplications/curated-thoughts/commit/e04dec8eec3ee1a0e15fe1a67f8f7c4b0e313def))
* **db:** quote-fallback tier classification inspects ALL grounded quotes (fold CodeRabbit round 2, [#491](https://github.com/equationalapplications/curated-thoughts/issues/491)) ([1516caa](https://github.com/equationalapplications/curated-thoughts/commit/1516caa61634904a2fdb6866516d7a130fe8bb30))
* flag tier-2 straddle rescues in the re-anchor report ([#410](https://github.com/equationalapplications/curated-thoughts/issues/410)) ([2340791](https://github.com/equationalapplications/curated-thoughts/commit/2340791a51a5aa3eeb8f4a28efc34e50c5bd05c5))
* gate embed-recovery synthesis on a current watermark ([#480](https://github.com/equationalapplications/curated-thoughts/issues/480)) ([8087263](https://github.com/equationalapplications/curated-thoughts/commit/80872636ee865422a1257253d199759baead60dc))
* ground evidence by doc-scoped quote resolution when no anchor hash is live ([#410](https://github.com/equationalapplications/curated-thoughts/issues/410)) ([70b9860](https://github.com/equationalapplications/curated-thoughts/commit/70b9860270dfb4614099168d06bb7c25e39a386a))
* regenerate docs/a11y/index.css mirror — rename commit updated the src/index.css comment but not the mirror (CI payload check) ([b1916fb](https://github.com/equationalapplications/curated-thoughts/commit/b1916fb862e2ca1d32382939b3095c3ba29d671b))
* scope the re-anchor quote match to the proposal's source documents ([#410](https://github.com/equationalapplications/curated-thoughts/issues/410); hash probes stay global) ([79e2ee1](https://github.com/equationalapplications/curated-thoughts/commit/79e2ee16c4bf10ac2c6012b28cc602309a9cb194))

## [3.38.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.38.0...v3.38.1) (2026-12-12)

### Bug Fixes

* **areas:** chunk the rename IN lists below the SQLite variable limit ([#367](https://github.com/equationalapplications/curated-thoughts/issues/367) item 3) ([ea4e1cc](https://github.com/equationalapplications/curated-thoughts/commit/ea4e1cc8f6b317089dcaec9d603296f96e5ee92a))
* **css:** regenerate docs/a11y/index.css payload for the queue-modal widening ([#296](https://github.com/equationalapplications/curated-thoughts/issues/296)) ([5555e49](https://github.com/equationalapplications/curated-thoughts/commit/5555e49ce80c71d050af68143412da0d0c7a4d7b))
* **ct:** refuse a padded or empty --repo-path on wisdom deposit ([#367](https://github.com/equationalapplications/curated-thoughts/issues/367) item 7) ([32876de](https://github.com/equationalapplications/curated-thoughts/commit/32876de5a29203a81039b4b856f262221b3527c2))
* **ct:** rename names the real reason when the wisdom block fails to load ([#367](https://github.com/equationalapplications/curated-thoughts/issues/367) item 2) ([b4599c6](https://github.com/equationalapplications/curated-thoughts/commit/b4599c6decc7e9619622c75653e8cdca2bec218f))
* **lib:** T4 Fable cycle-1 fold — m1 exhausted-message advice, m4 logging-claim precision; m3 deferred to ROADMAP ([fd61305](https://github.com/equationalapplications/curated-thoughts/commit/fd61305112068dff3125bb86b427ed9c3cf32f97))
* **ui:** widen the queue modal to 48rem and wrap long tokens ([#296](https://github.com/equationalapplications/curated-thoughts/issues/296)) ([2cb5a1f](https://github.com/equationalapplications/curated-thoughts/commit/2cb5a1f574b6bd3e39d7b1428699a920f27760e4))
* **watcher:** re-arm a missing watcher on a bounded backoff ([#297](https://github.com/equationalapplications/curated-thoughts/issues/297)) ([5477d39](https://github.com/equationalapplications/curated-thoughts/commit/5477d3995739e4c834b73cd1691c9a19f7e42405))

## [3.38.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.37.0...v3.38.0) (2026-12-11)

### Features

* **#365:** sweep stale areas in pending proposal payloads at rename time (C4) ([cc7fbed](https://github.com/equationalapplications/curated-thoughts/commit/cc7fbed08722d85a1365f55c85653ac24ea1e332)), closes [#365](https://github.com/equationalapplications/curated-thoughts/issues/365)
* **#424:** harvest marks packs with recorded skips inspection-only (C3) ([46fdc5e](https://github.com/equationalapplications/curated-thoughts/commit/46fdc5eb82224d9deacfe54a0d8e15c945484122)), closes [#424](https://github.com/equationalapplications/curated-thoughts/issues/424)
* **#424:** skipped-item identity on resolution events — V36 migration (C2) ([be2c79d](https://github.com/equationalapplications/curated-thoughts/commit/be2c79dbfcc7e064d59536749eb9be1020e24a3f)), closes [#424](https://github.com/equationalapplications/curated-thoughts/issues/424)

### Bug Fixes

* **#390:** fold items 1-3 in commit.rs (stale comment, fail-open opt-out, test strength) ([bd97b4c](https://github.com/equationalapplications/curated-thoughts/commit/bd97b4c57b438e0713f20cd9a4e9850d758d64b1)), closes [#390](https://github.com/equationalapplications/curated-thoughts/issues/390)
* **#423:** require a decision per live item — in-tx completeness check (C1) ([601270e](https://github.com/equationalapplications/curated-thoughts/commit/601270e308b46d5500779e8865d8d8a16a9417c0)), closes [#423](https://github.com/equationalapplications/curated-thoughts/issues/423)
* CodeRabbit c4139826 — reload pending payloads through the write transaction so a concurrent rename cannot strand a fact in the retired area ([96ffdf2](https://github.com/equationalapplications/curated-thoughts/commit/96ffdf212e78618fb1154359e29339bc7ec5253d))
* Fable T4-r1 folds + owner rulings — discriminating edge-gate test rebuilt (mutation-verified RED), fail-closed sweep guards, ROADMAP narrowed per Option (b) ([8f26302](https://github.com/equationalapplications/curated-thoughts/commit/8f26302d22ad0683b4a887e582a968bc90fbbb73)), closes [#365](https://github.com/equationalapplications/curated-thoughts/issues/365)
* Opus code-r2 folds — swept count in report+audit, V36 gating comment corrected, doc/status drift closed ([7193a73](https://github.com/equationalapplications/curated-thoughts/commit/7193a73f19ea6f98b9cfd559de8d0db6d56f4b99)), closes [#365](https://github.com/equationalapplications/curated-thoughts/issues/365)
* Opus code-r3 folds — fail-closed resolve arm, shared sweep transform + read-only probe, ROADMAP format-rule fixes ([aca7a71](https://github.com/equationalapplications/curated-thoughts/commit/aca7a71d05a2ca83d4d05ddfac7dd57a4f45e503)), closes [#423](https://github.com/equationalapplications/curated-thoughts/issues/423) [#365](https://github.com/equationalapplications/curated-thoughts/issues/365)
* Opus delta nits — edited_payload guard narrowed to a top-level area==old match; plan status line made factual ([b542502](https://github.com/equationalapplications/curated-thoughts/commit/b542502655d9cd0eb722c7566d873a98cdac4202))
* **review:** fold Tier-1.5 r1 findings — harvest skip pairing, fail-closed sweep, duplicate-identity pin ([b684432](https://github.com/equationalapplications/curated-thoughts/commit/b684432657c1e72f33099af814e02f174c164af9))
* T1.5-r2 folds — entity-scope the pending-payload sweep, gate the harvest column, pending-only-area renames ([38a1d40](https://github.com/equationalapplications/curated-thoughts/commit/38a1d40ce6a565b30ed24a78c22c665639e6e39a)), closes [#365](https://github.com/equationalapplications/curated-thoughts/issues/365)
* T1.5-r4 folds — corrupt-payload pre-filter in the sweep + count helper; Rung-1a comment matches the [#390](https://github.com/equationalapplications/curated-thoughts/issues/390) posture ([1cbf2c0](https://github.com/equationalapplications/curated-thoughts/commit/1cbf2c068993f9889fd6f5618ea78193aeba12b1))

## [3.37.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.36.0...v3.37.0) (2026-12-11)

### Features

* [#474](https://github.com/equationalapplications/curated-thoughts/issues/474) typed-ingest refusal lands failed+reason at host exit; [#487](https://github.com/equationalapplications/curated-thoughts/issues/487) shared entry-row outbox payload builder ([790d103](https://github.com/equationalapplications/curated-thoughts/commit/790d10391deb93c1d6b3a190cc3bbc8e4a6bbb97))

### Bug Fixes

* 3-3 cycle-2 folds (mcp cite, plan test credit, LEDGER status, column-count pin) + E0425 collision repair (register_app_kick path from parallel session's 467fc758); full gate chain ALL GREEN 2909/0 ([1bab028](https://github.com/equationalapplications/curated-thoughts/commit/1bab028e5ab49d6c178c62038c6d2d021f4b4ebe))
* 3-3 cycle-3 folds — pending-state assert, offset-name pin asserts, mcp paren, records line-cite drift, spec gate-count pointer; Tier-3 phase CONVERGED (3 cycles APPROVE); gates ALL GREEN 2909/0 ([4f0d4ff](https://github.com/equationalapplications/curated-thoughts/commit/4f0d4ff27fe7d50535fd5b32e5ca936140852942))
* clippy needless_borrow at helper call sites; add entry_outbox_payload to Q10 verb allow-list; LEDGER T5 receipts ([8947f8c](https://github.com/equationalapplications/curated-thoughts/commit/8947f8c084ea1058f2156e6452c3cdf1005f7d24))
* CodeRabbit R3 — pin the downcast wiring over the production slice only ([b34cacc](https://github.com/equationalapplications/curated-thoughts/commit/b34cacca1e377cd9c8f8faf9e3aed21b85df2616)), closes [R2#3](https://github.com/equationalapplications/R2/issues/3)
* fold T3 Opus nits — downcast pin test, refusal-arm description, DDL comment; LEDGER receipts incl. OOM-kill recovery (low-memory rerun ALL GREEN 2908/0) ([fc9d300](https://github.com/equationalapplications/curated-thoughts/commit/fc9d300432b9c06a8046a5017a74af9e5cc6f0e5))
* qualify [#474](https://github.com/equationalapplications/curated-thoughts/issues/474) refusal contract to the no-host arm + add bounded-retry test; correct 26-column count (T1.5 rung-2 folds) ([d2b7661](https://github.com/equationalapplications/curated-thoughts/commit/d2b7661c52bc668e835cbefb06421aac87c7e249))

## [3.36.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.5...v3.36.0) (2026-12-09)

### Features

* **db:** V35 migration — deposit ledger accepts 'skipped' (spec 7.1 tests 1-7) ([1318b75](https://github.com/equationalapplications/curated-thoughts/commit/1318b75ee6aeda3dce8f7fca0374919d5f86f958)), closes [issue-#178](https://github.com/equationalapplications/issue-/issues/178) [#331](https://github.com/equationalapplications/curated-thoughts/issues/331) [#396](https://github.com/equationalapplications/curated-thoughts/issues/396) [#442](https://github.com/equationalapplications/curated-thoughts/issues/442)
* **deposit:** T4 - watcher lane writes skipped, D5.1 guard, untyped errors fail (spec 7.3) ([bf41760](https://github.com/equationalapplications/curated-thoughts/commit/bf41760bed78ebbe443a6911a5311dadb254f749)), closes [issue-#178](https://github.com/equationalapplications/issue-/issues/178) [#442](https://github.com/equationalapplications/curated-thoughts/issues/442) [#396](https://github.com/equationalapplications/curated-thoughts/issues/396) [#325](https://github.com/equationalapplications/curated-thoughts/issues/325)
* **deposit:** T5 - kick-owned lane probe selects skipped (spec 7.3.1) ([e912101](https://github.com/equationalapplications/curated-thoughts/commit/e912101e4436775ac612d041ac691cff0bf690ed)), closes [issue-#178](https://github.com/equationalapplications/issue-/issues/178) [#442](https://github.com/equationalapplications/curated-thoughts/issues/442) [#396](https://github.com/equationalapplications/curated-thoughts/issues/396)
* **librarian:** D6 - all-dropped synthesis output fails (spec 7.2 cases a-d, f, h, i) ([bd79951](https://github.com/equationalapplications/curated-thoughts/commit/bd799513c0f6334dd286e35b77441ec19580579f)), closes [issue-#178](https://github.com/equationalapplications/issue-/issues/178) [#331](https://github.com/equationalapplications/curated-thoughts/issues/331) [#396](https://github.com/equationalapplications/curated-thoughts/issues/396) [#442](https://github.com/equationalapplications/curated-thoughts/issues/442)
* **librarian:** D7 — silent drops become reported drops with cleaned values (spec 7.2) ([f3b8e9d](https://github.com/equationalapplications/curated-thoughts/commit/f3b8e9d367f6880611d59c09de4654fb862e9218)), closes [#396-era](https://github.com/equationalapplications/curated-thoughts/issues/396-era) [issue-#178](https://github.com/equationalapplications/issue-/issues/178) [#331](https://github.com/equationalapplications/curated-thoughts/issues/331) [#396](https://github.com/equationalapplications/curated-thoughts/issues/396) [#442](https://github.com/equationalapplications/curated-thoughts/issues/442)

## [3.35.5](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.4...v3.35.5) (2026-12-09)

### Bug Fixes

* **a11y:** contain focus while disclosure acks are pending (CodeRabbit + PR [#478](https://github.com/equationalapplications/curated-thoughts/issues/478)) ([e4084d1](https://github.com/equationalapplications/curated-thoughts/commit/e4084d170525c720e07e74364d128a9be9a220d5))
* **privacy:** emit privacy-mode-changed on ephemeral ack; harden MigrationDisclosureModal ([8a623fc](https://github.com/equationalapplications/curated-thoughts/commit/8a623fcf646235d1138b173c82c9bf107e0d7114)), closes [post-#461](https://github.com/equationalapplications/post-/issues/461)
* **test:** Event::payload() is &str — from_str not from_slice; drop unused atomic imports ([53e50c7](https://github.com/equationalapplications/curated-thoughts/commit/53e50c79813d7df46a283a496a0afa2f4eb403d4))

## [3.35.4](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.3...v3.35.4) (2026-12-09)

## [3.35.3](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.2...v3.35.3) (2026-12-09)

### Bug Fixes

* **deps:** move schema_guard pin to 9.23.1 with the bump ([318092c](https://github.com/equationalapplications/curated-thoughts/commit/318092c5c2f6ee6925ecfa88d7eda230d0990420))

### Dependencies

* **deps:** bump first-party llm-wiki packages 9.23.0 -> 9.23.1 ([ca2f53c](https://github.com/equationalapplications/curated-thoughts/commit/ca2f53cfca7e417eea107e675401b0810d3b5e60)), closes [#456](https://github.com/equationalapplications/curated-thoughts/issues/456)

## [3.35.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.1...v3.35.2) (2026-12-08)

### Bug Fixes

* **outbox:** carry stored last_accessed_at/access_count through fact snapshots ([#459](https://github.com/equationalapplications/curated-thoughts/issues/459)) ([c10fd95](https://github.com/equationalapplications/curated-thoughts/commit/c10fd955ca6760f39648ac537b3781da5739de36))

## [3.35.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.35.0...v3.35.1) (2026-12-08)

### Bug Fixes

* **privacy:** fold T1.5 rung-1 review findings ([#455](https://github.com/equationalapplications/curated-thoughts/issues/455)) ([16924a4](https://github.com/equationalapplications/curated-thoughts/commit/16924a4ecf3ae8f2b76415e918434f262e170419))
* **privacy:** fold T1.5 rung-2 review findings ([#455](https://github.com/equationalapplications/curated-thoughts/issues/455)) ([c030a5a](https://github.com/equationalapplications/curated-thoughts/commit/c030a5a629dcd1c4bc401f9a2b7c823c5b9b2f5f))
* **privacy:** gate every interactive path into Ephemeral behind the disclosure modal ([#455](https://github.com/equationalapplications/curated-thoughts/issues/455)) ([f36428b](https://github.com/equationalapplications/curated-thoughts/commit/f36428bf04a3fa3257953c9252dccbc1cbb03c02))

## [3.35.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.34.0...v3.35.0) (2026-12-08)

### Features

* **db:** carry okf v0.3 stale_after_raw/okf_extra through Rust row writers and outbox payloads (spec rev 5, [#458](https://github.com/equationalapplications/curated-thoughts/issues/458)) ([ffc7e32](https://github.com/equationalapplications/curated-thoughts/commit/ffc7e321778bff3f1fe09832997c5af5be516461))

### Bug Fixes

* **ci:** restore #[allow(clippy::too_many_arguments)] on wiki_fact_outbox_payload — dropped accidentally in ffc7e321; rust-ubuntu clippy -D warnings failed 24/7 ([#458](https://github.com/equationalapplications/curated-thoughts/issues/458)) ([4648790](https://github.com/equationalapplications/curated-thoughts/commit/4648790eb64f4b0176a93f93b700bfc45fd7d66b))

## [3.34.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.33.2...v3.34.0) (2026-12-08)

### Features

* **db:** mirror engine migration v20 (OKF v0.3 columns) ([c0f03ef](https://github.com/equationalapplications/curated-thoughts/commit/c0f03efddb910e4dc2e6c34039121bca7437ea0c))

### Bug Fixes

* **db:** align V34 stamp with ladder convention (INSERT OR IGNORE) ([61faea4](https://github.com/equationalapplications/curated-thoughts/commit/61faea48e0cfe5726142c7876764947a1de305c3))

### Dependencies

* **deps:** adopt expo-llm-wiki 9.23.0 ([ee3aee2](https://github.com/equationalapplications/curated-thoughts/commit/ee3aee2543556ef3e3a1ae89544f4d059223cb79))

## [3.33.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.33.1...v3.33.2) (2026-12-07)

### Bug Fixes

* **mcp:** curated read refusals surface as invalid_params (-32602), not internal_error ([9946527](https://github.com/equationalapplications/curated-thoughts/commit/9946527db9a5a508635a930143073a255356c3e2))

## [3.33.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.33.0...v3.33.1) (2026-12-07)

### Bug Fixes

* **areas:** keep the outbox enqueue timestamp on wall-clock, not the skew-safe bump ([#452](https://github.com/equationalapplications/curated-thoughts/issues/452)) ([e757d59](https://github.com/equationalapplications/curated-thoughts/commit/e757d59114e303c24cf4dc7a37677d3e8d4dfe4a)), closes [#450](https://github.com/equationalapplications/curated-thoughts/issues/450)
* **privacy:** make UI privacy copy honestly describe enforced behavior ([#447](https://github.com/equationalapplications/curated-thoughts/issues/447)) ([202b1e4](https://github.com/equationalapplications/curated-thoughts/commit/202b1e44ce50df7211b988bc8e791c37de4bd22d))
* **privacy:** retention sentence keeps INTENT 11.3's service qualifier ([#447](https://github.com/equationalapplications/curated-thoughts/issues/447)) ([5c29c91](https://github.com/equationalapplications/curated-thoughts/commit/5c29c91e27b1504bed2b34c7e64f6629538b6620))

## [3.33.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.32.0...v3.33.0) (2026-12-07)

### Features

* **cli:** ct wisdom kind set verb (Lane 5 T2) ([4ebe712](https://github.com/equationalapplications/curated-thoughts/commit/4ebe7124abf75638e303f7865b6495469d700532))
* **db:** kind_retag commit path (Lane 5 T3) ([6fa77e1](https://github.com/equationalapplications/curated-thoughts/commit/6fa77e1d7cea382b9a8c6dbabf52c86a803c4411))
* **wisdom:** kind-tagging eligibility core (T1) ([65f5567](https://github.com/equationalapplications/curated-thoughts/commit/65f5567b4a0082b52861512460902bbcee5d08de))

### Bug Fixes

* **frontend:** keep librarian kind tags through ontology switches (T4) ([7d76b20](https://github.com/equationalapplications/curated-thoughts/commit/7d76b20f9f52fa506b5581a880f51089dd99b5af))
* **kind-set:** fold Fable T4 whole-PR findings — item-15 rollback test, typed refusal error, non-TEXT okf_type refusal, record fixes (review fable-t4) ([05f73d2](https://github.com/equationalapplications/curated-thoughts/commit/05f73d24e4d6d396d5b6bac8132bc59799e61764))
* **kind-set:** fold ladder cycle-2 findings 1-7 into kind tagging ([8443162](https://github.com/equationalapplications/curated-thoughts/commit/8443162df7c64f2711c51f4a15e7237c11974e30))
* **kind-set:** fold ladder cycle-3 findings — vocab drift test, json error masking, test honesty (review c3) ([0582c7d](https://github.com/equationalapplications/curated-thoughts/commit/0582c7d0179bcee88b4a11db8b990c1fee895a22))
* **kind-set:** outbox enqueue timestamp on wall-clock, separate from the updated_at bump (CodeRabbit ready-review major) ([2c22f22](https://github.com/equationalapplications/curated-thoughts/commit/2c22f227a302e1ca165fdd2c2b153d176ee2498d))
* **wisdom:** fold T1 review r1 — shared valid_to + forgotten-event constants, shape-graceful select, comment/test hygiene (review r1) ([ee6b377](https://github.com/equationalapplications/curated-thoughts/commit/ee6b3772c9a9129ea72aad1ec7c4c24ceba0aa4e))

## [3.32.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.31.0...v3.32.0) (2026-12-06)

### Features

* **440:** T1-T4 — routed-branch not-live exclusion, read library functions (validation/probe/cursor-existence), curated_contradictions + curated_signature_list MCP tools, registry pin to 19 names ([803703b](https://github.com/equationalapplications/curated-thoughts/commit/803703b08ca47682bfa67fdc8020deac192e96bb))
* **440:** T5-T7 — CLI ct wisdom contradictions/signatures with validation contract, queue_api/queue comment amendments, [#346](https://github.com/equationalapplications/curated-thoughts/issues/346) errata (listing amendment + not-live exclusion), docs + README MCP tables at 19 tools ([c9e47d7](https://github.com/equationalapplications/curated-thoughts/commit/c9e47d7125ad9c2b986339b6aad27c2c2b1f6b3d))

### Bug Fixes

* **440:** fold code opus r1 — parenthesize supersession arm (B1 regression test), restore ORDER BY, shape-gate the arm (m1) ([df0c28d](https://github.com/equationalapplications/curated-thoughts/commit/df0c28d272ffb6e434e625e8b34ed263ce44c314))
* **440:** fold code T1.5 r1 — paging-rule docs name min(limit,1000) + cap test; test renamed to 19 tools; internal_error adjudicated (sibling precedent, follow-up candidate) ([0155dbf](https://github.com/equationalapplications/curated-thoughts/commit/0155dbf52dd102dc6f96ed4b5ad36d3054a86562))
* **440:** fold code T1.5 r2 — exclude superseded-in-effect routed targets (ruling ② extension, owner-flagged); spec DD3/§5 updated ([f2ff58c](https://github.com/equationalapplications/curated-thoughts/commit/f2ff58c42bbfc9b11f9e93e60da84f5b176dedf8))
* **440:** fold PR [#443](https://github.com/equationalapplications/curated-thoughts/issues/443) bot review — single-read config contract, test hermeticity, spec-sync docs ([7068db3](https://github.com/equationalapplications/curated-thoughts/commit/7068db3dfc5cc9b1f95d046a11f28cf26fc6241b)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346) [#407](https://github.com/equationalapplications/curated-thoughts/issues/407)
* **440:** fold T4 delta r2 — hint layer passes structured errors untouched, report clamps negative limit, cursor args parse negatives, doc/status sync ([f0ae8a6](https://github.com/equationalapplications/curated-thoughts/commit/f0ae8a641dc9fdbb749be19268b97909152d51be))
* **440:** fold T4 delta r3 — hint guidance folds into structured errors, contract pins, spec-body sync (T4 3/3 CONVERGED) ([fbd2b0f](https://github.com/equationalapplications/curated-thoughts/commit/fbd2b0f557ea979725ee558b5c34428f81b72b7f))
* **440:** fold T4 Fable r1 — one gate/config resolver, i64 limit at both surfaces, MCP failure wire shape, owner ack recorded ([ac93209](https://github.com/equationalapplications/curated-thoughts/commit/ac93209c9c286d0b0da4ca0278a539617df2efca)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)

## [3.31.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.30.0...v3.31.0) (2026-12-05)

### Features

* **wisdom:** watermark-governed watcher-lane success flip ([#396](https://github.com/equationalapplications/curated-thoughts/issues/396)) ([58eef4d](https://github.com/equationalapplications/curated-thoughts/commit/58eef4d4e0b0b55215a808c5a8ada48e232ca18b))

### Bug Fixes

* **pipeline:** advance the deposit ledger on watcher-lane success ([#396](https://github.com/equationalapplications/curated-thoughts/issues/396)) ([d69e42a](https://github.com/equationalapplications/curated-thoughts/commit/d69e42af64ec281a13c32a56ffe338453a90f0ef))
* **wisdom:** description accuracy + status-precedence pin ([#396](https://github.com/equationalapplications/curated-thoughts/issues/396) review round 2) ([38d059a](https://github.com/equationalapplications/curated-thoughts/commit/38d059a34787c34f5529cc95a885a3b49cb0810c))
* **wisdom:** log swallowed watermark-probe errors in the D5 path (run-3 MINOR) ([2e75b34](https://github.com/equationalapplications/curated-thoughts/commit/2e75b34f5fc73b2f437c521c01e47a4a5bb0d827))
* **wisdom:** record ingested when the watcher beats a lock-contended kick ([#396](https://github.com/equationalapplications/curated-thoughts/issues/396) D5) ([bda029c](https://github.com/equationalapplications/curated-thoughts/commit/bda029c9f583337a3c96696cc06479f4af8db421))
* **wisdom:** stderr note on derivation-failure; spec D5 cleanup + T3 review nits folded ([#396](https://github.com/equationalapplications/curated-thoughts/issues/396)) ([bbd1e31](https://github.com/equationalapplications/curated-thoughts/commit/bbd1e31240056523ef6e745ffaa4ed43c7b302ee))

## [3.30.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.29.0...v3.30.0) (2026-12-05)

### Features

* **gate:** D12 closeout — decouple signature_list from CLI review, log refusals + resolutions ([e1ac8de](https://github.com/equationalapplications/curated-thoughts/commit/e1ac8dea618ae13acc93e49859577de5db959222)), closes [#327](https://github.com/equationalapplications/curated-thoughts/issues/327) [#441](https://github.com/equationalapplications/curated-thoughts/issues/441) [#201](https://github.com/equationalapplications/curated-thoughts/issues/201)

### Bug Fixes

* **gate:** refusal message byte-identical on audit-insert failure paths (T1.5 rung-1 fold) ([d97c6e9](https://github.com/equationalapplications/curated-thoughts/commit/d97c6e9a160df6d6122fa2b77c33a045c21b5351)), closes [#201](https://github.com/equationalapplications/curated-thoughts/issues/201)
* **gate:** routed corrections undecidable off-app + reserved-label guard (T1.5 rung-2 + CodeRabbit folds) ([8282dd7](https://github.com/equationalapplications/curated-thoughts/commit/8282dd7f3a447ab41e1029f4f9bcad5eb9947c44))
* **gate:** T1.5 rung-3 nits — TempDir brain dir in routed-reject test, routed-refusal audit exclusion documented (§7.6 item 5); review ledger + rung verdicts archived in-repo ([9acc383](https://github.com/equationalapplications/curated-thoughts/commit/9acc383463b19d3ab1c4f965b7e01781f36e4788))
* **gate:** T3 folds — routed predicate de-duplicated (is_routed_correction + ROUTED_REFUSAL), ResolveOptions/audit docs de-staled, review_approve_with_profile docs re-pointed, item-less routed guard pinned + §7.6 item 6, stderr-disclosure assertion (§9.1), spec §7.4/§8 truthed; T3 verdict + ledger archived in-repo ([a564cc6](https://github.com/equationalapplications/curated-thoughts/commit/a564cc6ab3036023f740a2f29b2813f7d868ea3c))
* **gate:** T3-tail folds — rustdoc re-attached to is_routed_correction, routed-flag queue assertion (mis-index guard), MCP shape documented (spec §8 + dispatch comment), README wording, ledger row order (tail review folds) ([a90a64f](https://github.com/equationalapplications/curated-thoughts/commit/a90a64fce63cae740e669cfbae5296a610ca94a4))
* **gate:** T4 folds — CLI review card marks routed rows app-only (shared is_routed_verdict), audit-log help text de-overclaimed, spec self-contradictions resolved (C3/§10/§12), reserved-label carriage residual named (§7.6 item 7), os_account find_map filter, citation fixes, audit-row COUNT pin (T4 review folds) ([46ef030](https://github.com/equationalapplications/curated-thoughts/commit/46ef0304dfb13116c8bae0af8acc0ccccce019c8))

## [3.29.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.28.2...v3.29.0) (2026-12-05)

### Features

* **#346:** owner-rulings fold — D1 terminal-row retries, D2 same-source suppression, D3 scheduled-state capture ([ebdb01e](https://github.com/equationalapplications/curated-thoughts/commit/ebdb01ebd3bf4aa933daef98c50c0dc0c3f69fef)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** P1 precedence core — W1 judge, W5 dates, W2 keep-and-link, W3 applier ([1e415da](https://github.com/equationalapplications/curated-thoughts/commit/1e415da7c507c4b123559c187bd0801b7a680af7)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** P2 — W4 synthesis conflicts through the judge; W7 signature-flag mode ([a665a21](https://github.com/equationalapplications/curated-thoughts/commit/a665a21272e3afceee4af55940826421ce823b4c)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** P3 — W6 correction notes + signature list; W8 contradiction log, report, reversal ([09f4880](https://github.com/equationalapplications/curated-thoughts/commit/09f4880668804d4cc36dc3390ff881adce9e5c94)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)

### Bug Fixes

* **#346:** CodeRabbit round-2 fold — 22 findings adjudicated and landed ([17e055b](https://github.com/equationalapplications/curated-thoughts/commit/17e055b5d4ef6027146047a84b6d54430bf7d09b)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** CodeRabbit round-3 fold — in-place retirement reporting, error masking, outbox fidelity, frontend edges ([4342fff](https://github.com/equationalapplications/curated-thoughts/commit/4342fff58b5bd22d916b952565749d7b49f95470)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** CR-4 + identity folds + T3 delta fix — read-time identity everywhere ([361758a](https://github.com/equationalapplications/curated-thoughts/commit/361758a752ca8b730e99d69251cd6c68ee24d2d7))
* **#346:** CR-6 retry-refusal fix + T3 round-4 fold — typed refusal, honest terminal rows ([914f662](https://github.com/equationalapplications/curated-thoughts/commit/914f662876ab2550cffe33aebf0b91139aace093))
* **#346:** delta-review mechanical fold — m2-m8 ([6c0438b](https://github.com/equationalapplications/curated-thoughts/commit/6c0438ba2eeb72f091baa3e0cc31a7261e7ddfb2)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** deposit-path identical-body no-op — twin of the synthesis fix ([9fa687c](https://github.com/equationalapplications/curated-thoughts/commit/9fa687ce4afc8cb42c87714efd599aa3d479592c)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#346:** T3 delta fixes — write-clock eligibility, test hardening, errata trims ([71f1f60](https://github.com/equationalapplications/curated-thoughts/commit/71f1f604978244ead866b224febff3c625debbe2))
* **#346:** T4 review fold — M1 archive backstop, M2 terminal-outcome fallback, 9 minors ([5190a74](https://github.com/equationalapplications/curated-thoughts/commit/5190a74362f025466d453edc432fec9008396354)), closes [#346](https://github.com/equationalapplications/curated-thoughts/issues/346)
* **#413:** W9 temporal-arm hardening — typeof guards on superseded_at/valid_to ([6a74121](https://github.com/equationalapplications/curated-thoughts/commit/6a74121a26f684388de84f73e6b1e7f54a6c4ba6)), closes [#413](https://github.com/equationalapplications/curated-thoughts/issues/413)

## [3.28.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.28.1...v3.28.2) (2026-12-04)

### Bug Fixes

* **scheme:** fail-closed open-time activation check activate_instr1_on_open (issue [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([830a55f](https://github.com/equationalapplications/curated-thoughts/commit/830a55f95ba90283467429b71cc83cc1cf72f2ec))
* **scheme:** fold 2 CodeRabbit minors — spec gate-value literal + unix-only test guard ([#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([0455c46](https://github.com/equationalapplications/curated-thoughts/commit/0455c462dd4300549b0efeef4890229cdd07a259))
* **scheme:** H2 — sidecar startup and wisdom_ctx activate on open (issue [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([60d78dc](https://github.com/equationalapplications/curated-thoughts/commit/60d78dcb72566138deb02bcfa2b858c67cdaa345))
* **scheme:** H3 — ct watch startup activates on open (issue [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([c6c4ea6](https://github.com/equationalapplications/curated-thoughts/commit/c6c4ea62acdd4bffcd138ed79b47b8564f391757))
* **scheme:** open-time activation hooks — H1 split + non-host reroutes (issue [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([70c0919](https://github.com/equationalapplications/curated-thoughts/commit/70c091944663af3c02214d6c0a4796367dd14b5b))
* **scheme:** stamp mcp_integration wiki fixture rows instr1 ([#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([f5404d5](https://github.com/equationalapplications/curated-thoughts/commit/f5404d5154ea3a6c59f0ffd7e6b0350c98b807e8))
* **scheme:** unstamped-row EXISTS probe beside count_unstamped_entries (issue [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)) ([b7d322d](https://github.com/equationalapplications/curated-thoughts/commit/b7d322dde55a0c22f858947b62b11fbda9ad616d))

## [3.28.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.28.0...v3.28.1) (2026-12-04)

### Bug Fixes

* **#393:** align the hint pin with the reworded mcp hint text + skip FastEmbed migration under HF_HOME ([64e71df](https://github.com/equationalapplications/curated-thoughts/commit/64e71dfebc11c8b652040b05de0ef0b979b3a7d0)), closes [#393](https://github.com/equationalapplications/curated-thoughts/issues/393)
* **#393:** CodeRabbit round-3 folds + guard-free resolver for the per-attempt gate ([597b9ca](https://github.com/equationalapplications/curated-thoughts/commit/597b9caf7b10d9e415bb6bc19dacd29d278c6f4b)), closes [#393](https://github.com/equationalapplications/curated-thoughts/issues/393)
* **#393:** T4 cycle-1 fixes (Fable) + CodeRabbit majors ([8a9c0f3](https://github.com/equationalapplications/curated-thoughts/commit/8a9c0f35a6867989a41dfb647f9b5161b5e355ce))
* **#393:** T4 cycles 2-3 fixes (Fable) + CodeRabbit rounds 1-2 ([bb252fc](https://github.com/equationalapplications/curated-thoughts/commit/bb252fcf11c71206a1f013473922bf944a29225e))
* **#393:** use the pinned OLD_SENTENCE constant in the W7 absence assertion ([bb37a72](https://github.com/equationalapplications/curated-thoughts/commit/bb37a72114d5e2f3a4fb2ed9995b0ba43921df47)), closes [#393](https://github.com/equationalapplications/curated-thoughts/issues/393)

## [3.28.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.27.0...v3.28.0) (2026-12-03)

### Features

* **synthesis-tests:** [#422](https://github.com/equationalapplications/curated-thoughts/issues/422) enforce truncation-aligned key-phrase validation in both leave-out loaders ([1cc6ad3](https://github.com/equationalapplications/curated-thoughts/commit/1cc6ad3c91de31a359d25b1ddfd6de18b5db286d))

### Bug Fixes

* **synthesis-tests:** [#422](https://github.com/equationalapplications/curated-thoughts/issues/422) §3.4 cost fallback — shared connection per load_fixtures window check + parity pin ([c6842f7](https://github.com/equationalapplications/curated-thoughts/commit/c6842f7b14c6322bf0f627b353fd665e26f50de9))

## [3.27.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.26.1...v3.27.0) (2026-12-03)

### Features

* **#363:** per-call privacy gate on generate_text (external-only, raw-config fail-closed) ([8d7dee2](https://github.com/equationalapplications/curated-thoughts/commit/8d7dee26457cdacfe7b4876c05ceece1d122d869)), closes [#363](https://github.com/equationalapplications/curated-thoughts/issues/363)
* **#363:** refuse External provider build under strict privacy (fail-closed, headless seam) ([0940c5f](https://github.com/equationalapplications/curated-thoughts/commit/0940c5f24dab9ddc51a8baa7a7dcb7f8c096d1e7)), closes [#363](https://github.com/equationalapplications/curated-thoughts/issues/363)
* **#363:** set_privacy_mode transitions InferenceState (sidecar-safe, silent eviction) ([2f32647](https://github.com/equationalapplications/curated-thoughts/commit/2f326477bb8ff07f6bc61cd397260a019a9cf5a4)), closes [#363](https://github.com/equationalapplications/curated-thoughts/issues/363)

### Bug Fixes

* **#363:** gate calls call_refused on the same lock snapshot (clippy dead-code; plan interface) ([b55dd84](https://github.com/equationalapplications/curated-thoughts/commit/b55dd84168bb3b52c948333022f5a4960494e412)), closes [#363](https://github.com/equationalapplications/curated-thoughts/issues/363)

## [3.26.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.26.0...v3.26.1) (2026-12-02)

### Bug Fixes

* **harvest:** env vault-root refusals name CURATED_VAULT_ROOT; doc sync ([6cb4bf0](https://github.com/equationalapplications/curated-thoughts/commit/6cb4bf03ead52bce012ead4533600f3d30b1834e)), closes [#420](https://github.com/equationalapplications/curated-thoughts/issues/420)
* **harvest:** guard step 5 also refuses --out inside CURATED_VAULT_ROOT ([56f937d](https://github.com/equationalapplications/curated-thoughts/commit/56f937df0ac1679ba8960c843f9a3247403ad73f)), closes [#420](https://github.com/equationalapplications/curated-thoughts/issues/420)
* **harvest:** refuse relative env vault roots; correct stale watch error string ([02738e8](https://github.com/equationalapplications/curated-thoughts/commit/02738e8ba0bed75d9338b237dcc9137a44b3811e)), closes [#420](https://github.com/equationalapplications/curated-thoughts/issues/420) [#9](https://github.com/equationalapplications/curated-thoughts/issues/9)
* **harvest:** T4 Fable cycle-1 fold — all six minors from the Tier-4 full pass ([c0934f5](https://github.com/equationalapplications/curated-thoughts/commit/c0934f5198197f0ce5c56b125ddbccb93a93884a)), closes [#414](https://github.com/equationalapplications/curated-thoughts/issues/414)
* **synthesis:** read CT_GATE_GENERATION_JSON under the temp_env lock ([#425](https://github.com/equationalapplications/curated-thoughts/issues/425)) ([28bc82c](https://github.com/equationalapplications/curated-thoughts/commit/28bc82ca1c6686ac1118b034ce4ad07387e9dc7a)), closes [#418](https://github.com/equationalapplications/curated-thoughts/issues/418)
* **synthesis:** reject unknown keys in harvested labels.json ([9405c24](https://github.com/equationalapplications/curated-thoughts/commit/9405c24eeb609fcd5c6c69d1a12358d7cb996fa8)), closes [#420](https://github.com/equationalapplications/curated-thoughts/issues/420)

## [3.26.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.25.0...v3.26.0) (2026-12-02)

### Features

* **harvest:** task 0 — baseline recorded in LEDGER ([0c6d22a](https://github.com/equationalapplications/curated-thoughts/commit/0c6d22a97ea51dec8eaa9c97669769a66c20bb9c))
* **harvest:** task 1 — harvest module, read-only open, schema gate ([d76a2dc](https://github.com/equationalapplications/curated-thoughts/commit/d76a2dc6426eeeba3e973337004ce799c379f723))
* **harvest:** task 10 — CLI plumbing in ct ([f7d7ccb](https://github.com/equationalapplications/curated-thoughts/commit/f7d7ccbe53c2088414147ddcd3e86425a7c47798))
* **harvest:** task 11 — harvested loader, validation, corpus directory, README ([ab07352](https://github.com/equationalapplications/curated-thoughts/commit/ab073526df5cf951b8c929cce336f730b1d9714f))
* **harvest:** task 12 — privacy lint ([84a8398](https://github.com/equationalapplications/curated-thoughts/commit/84a8398405bfe32e6819a91ca7d99f06d860defa))
* **harvest:** task 13 — replay core and harvest journal ([b81fbf3](https://github.com/equationalapplications/curated-thoughts/commit/b81fbf3f62716e399ac77b5f4193b1b0752f357a))
* **harvest:** task 14 — scratch-brain replay entry and the live test ([5214319](https://github.com/equationalapplications/curated-thoughts/commit/52143195c854421277e365af76c9cb3b46da2bf6))
* **harvest:** task 15 — end-to-end loop on temp-dir corpora ([a94a081](https://github.com/equationalapplications/curated-thoughts/commit/a94a0816b15725850edd6d15ec1d11a9c9fbbf1f))
* **harvest:** task 2 — --out path guard ([5d2ed7b](https://github.com/equationalapplications/curated-thoughts/commit/5d2ed7b1eb993ca8cb181b734583c163e3478984))
* **harvest:** task 3 — scope query, filters and seed helpers ([477b4f4](https://github.com/equationalapplications/curated-thoughts/commit/477b4f4f1de7076acc3b0303ce85ef3170749741))
* **harvest:** task 4 — sources, chunks, doc_hashes (gates verified by controller after run-1 external kill) ([f1de609](https://github.com/equationalapplications/curated-thoughts/commit/f1de609b0977a9ce7ded77b879c7ebaaecb90c4f))
* **harvest:** task 5 — items, evidence resolution, evidence_current ([9172bfd](https://github.com/equationalapplications/curated-thoughts/commit/9172bfd7ecc4eb2b792a17df0df8b310a0cc3f15))
* **harvest:** task 6 — system_flag and label_class ([4c2a8e8](https://github.com/equationalapplications/curated-thoughts/commit/4c2a8e8307cbd544afa4ca91f6fb81f4e4366576))
* **harvest:** task 7 — reconciliation against the resolution event ([1119d1a](https://github.com/equationalapplications/curated-thoughts/commit/1119d1a4e2f8e18abe3d20d89ce1244027717ae7))
* **harvest:** task 8 — Pack, promotable and not_promotable_reason ([877b292](https://github.com/equationalapplications/curated-thoughts/commit/877b29270ef1b55afaa1162ae3213113d23aa101))
* **harvest:** task 9 — --list and --out output, orchestrator ([7ac7122](https://github.com/equationalapplications/curated-thoughts/commit/7ac7122b42ce6f174fc3e854e92bd1c2f9fb56b6))

### Bug Fixes

* **harvest:** CR gauntlet follow-ups — refuse dangling journal symlinks; README export + rerun guidance ([92170c4](https://github.com/equationalapplications/curated-thoughts/commit/92170c45df7cbb798cb3187577f955112d23f27d))
* **harvest:** CR3 — journal collision check anchors relative paths at cwd ([1cc4ee5](https://github.com/equationalapplications/curated-thoughts/commit/1cc4ee56c60af3b52f01b98a00322655ebf41e5d))
* **harvest:** CR5 — --since must be exactly YYYY-MM-DD ([dcefc41](https://github.com/equationalapplications/curated-thoughts/commit/dcefc411cb7bf532b7eda18983da4eca55b51681))
* **harvest:** CR6 — per-process pack temp names ([1171f46](https://github.com/equationalapplications/curated-thoughts/commit/1171f461aad121e0b88ec31785422468089479da))
* **harvest:** R1 — --out guard fails closed on an unreadable vault config ([b144ed2](https://github.com/equationalapplications/curated-thoughts/commit/b144ed26737f59ce2c4a9f8664249a61f0b57ca3))
* **harvest:** R10 — schema gate separates a failed lookup from a missing object ([1c93a21](https://github.com/equationalapplications/curated-thoughts/commit/1c93a2180c534fd295a1c081be19eb617f375c3a))
* **harvest:** R11 — drift guard for the desktop reviewer constant ([9c95d6e](https://github.com/equationalapplications/curated-thoughts/commit/9c95d6efaf3019cbe36ba1f5de133586f667a2d6))
* **harvest:** R12 — corpus loader refuses unexpected entries ([a582093](https://github.com/equationalapplications/curated-thoughts/commit/a582093a1801cf51573a0feebc3126c8987d1a19))
* **harvest:** R12 test — use a mis-named dir that cannot collide on case-insensitive filesystems (macOS CI) ([3f7e5d4](https://github.com/equationalapplications/curated-thoughts/commit/3f7e5d458e61abb686c2cd8a6beb666226ce2e12))
* **harvest:** R13 — validate HARVESTED.json name and decision ([07a8f7e](https://github.com/equationalapplications/curated-thoughts/commit/07a8f7e1d064ade6a81084d513f837ac52167f39))
* **harvest:** R14 — write packs through a sibling temp file and rename ([c5caac8](https://github.com/equationalapplications/curated-thoughts/commit/c5caac834f1e70d746d7ff54672b1c348a5a76e1))
* **harvest:** R15 — cfg(unix)-gate the e2e test and its helpers ([f3802eb](https://github.com/equationalapplications/curated-thoughts/commit/f3802eb64e973da10402e5e9d2e4b00d1f204d39))
* **harvest:** R16 — agent-tier review packs are never promotable ([5f668c7](https://github.com/equationalapplications/curated-thoughts/commit/5f668c75ac13fe388305bdc2b47ffa23e11a23b1))
* **harvest:** R17 — publish packs with hard_link so an existing pack is never replaced ([7a1e41c](https://github.com/equationalapplications/curated-thoughts/commit/7a1e41c76f47ef2f8d04c51d5469b874a3074310))
* **harvest:** R18 — a failed --out run removes the packs it wrote ([418bd2c](https://github.com/equationalapplications/curated-thoughts/commit/418bd2c4051ef822037ec10c47a214ae706b87bb))
* **harvest:** R19 — path guard refuses when the ancestor does not canonicalize ([edad5c2](https://github.com/equationalapplications/curated-thoughts/commit/edad5c2bc5fc15566f6c662c109ca55ff47060da))
* **harvest:** R2 — loader rejects an empty or whitespace-only key phrase ([5c1f9f4](https://github.com/equationalapplications/curated-thoughts/commit/5c1f9f4d5e15c9071f333eaeb011899e25d4b2d2))
* **harvest:** R20 — lint banned committed keys; validate harvested_at and doc_hashes ([085b86e](https://github.com/equationalapplications/curated-thoughts/commit/085b86e6e5bcf445a1fe07e5ebf3b8173a2e3c97))
* **harvest:** R21 — refuse a relative CT_HARVEST_JOURNAL ([23fb512](https://github.com/equationalapplications/curated-thoughts/commit/23fb512b0a86a383dae40cf7f761d1a71fe71c9b))
* **harvest:** R23 — name the cause when a hard-link publish fails ([65f8877](https://github.com/equationalapplications/curated-thoughts/commit/65f8877ca8c5b2ebb813a306fabf3e85608ba586))
* **harvest:** R24 — vault side of guard step 5 fails closed on canonicalize ([9519ea8](https://github.com/equationalapplications/curated-thoughts/commit/9519ea8a48f89255b1643c157c052523d67ac890))
* **harvest:** R25 — T4 nits: gate-journal collision, vault read errors, scaffolding cites ([65a4230](https://github.com/equationalapplications/curated-thoughts/commit/65a4230d56605a7796b57a167ca4c3271b0094a0))
* **harvest:** R3 — restore the proposals_list doc comment in ct ([4b23ecb](https://github.com/equationalapplications/curated-thoughts/commit/4b23ecbc8704dfdd09987b1b732015090c92dc44))
* **harvest:** R4 — loader rejects duplicate label ids within a fixture ([222cb36](https://github.com/equationalapplications/curated-thoughts/commit/222cb36b2553d8db5c91e37975720e15d306295b))
* **harvest:** R5 — load wiki bodies once per run, not per pack ([f84ec3e](https://github.com/equationalapplications/curated-thoughts/commit/f84ec3e786b5edac28c63fe18228047c9671fd5b))
* **harvest:** R6 — reconcile pairs events across the entity redirect chain ([3e34367](https://github.com/equationalapplications/curated-thoughts/commit/3e343676e89eafb0d8ba62f27489bcb0a2719c81))
* **harvest:** R7 — UTF-8-safe count parsing in reconciliation ([cece145](https://github.com/equationalapplications/curated-thoughts/commit/cece14515370d4814e33e328e66deca013c577a3))
* **harvest:** R8 — truncate the harvest journal before building the completer ([96b4144](https://github.com/equationalapplications/curated-thoughts/commit/96b41448b2a4c328ddd8ca1ab4115f50ad371486))
* **harvest:** R9 — status-aware null-reviewer message for --id ([078dc71](https://github.com/equationalapplications/curated-thoughts/commit/078dc7124601258e67bf261343322d701b917928))
* **harvest:** T3 nits — case-fold the home-path lint; drop a redundant id check ([afebde2](https://github.com/equationalapplications/curated-thoughts/commit/afebde2e29077959326f8573550149d2e29ade71))
* **harvest:** T3-delta — truthful temp-file claims, same-pid/different-pid test split, drop a redundant comparison ([e2a69d8](https://github.com/equationalapplications/curated-thoughts/commit/e2a69d8224bcd09a4dc833392f63719979a9f00e))

## [3.25.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.24.1...v3.25.0) (2026-12-02)

### Features

* **areas:** areas_check finding (c) — stored-area exact compare, report structs, exit-code mapping (lane 4 task 6) ([9b77b61](https://github.com/equationalapplications/curated-thoughts/commit/9b77b61a73a925695a7d493a869e79b800cedd91))
* **areas:** areas_check walk — uncovered files, dead patterns, capped + gitignore-aware (lane 4 task 5) ([04b95c4](https://github.com/equationalapplications/curated-thoughts/commit/04b95c44a9d9604a333382ff09feb839a82e8ea6))
* **areas:** areas_set preview, atomic write, force, decision-5 registration (lane 4 task 3) ([1c47ce7](https://github.com/equationalapplications/curated-thoughts/commit/1c47ce7299b2b10ccb15ca7eea1954c1fb4cd528))
* **areas:** areas_set validation + refusals (lane 4 task 2) ([0146eb4](https://github.com/equationalapplications/curated-thoughts/commit/0146eb40f297ef507194b644e42a06b659e03bdd))
* **areas:** ct wisdom areas check — clap variant, thin shell, contract tests (lane 4 task 7) ([b20fd61](https://github.com/equationalapplications/curated-thoughts/commit/b20fd611b1d64e0a477e848f79a3eb52138e6de7))
* **areas:** ct wisdom areas set — clap variant, dispatch, thin shell, contract tests (lane 4 task 4) ([4fcfd10](https://github.com/equationalapplications/curated-thoughts/commit/4fcfd1069166295368fbf128e17040b605501a16))

### Bug Fixes

* **areas): T5 pre-review fold — owner spec-intent rulings (delegated, vetoable:** dot-entries invisible (Q1), hard-skip any-depth confirmed (Q2) ([322a2c5](https://github.com/equationalapplications/curated-thoughts/commit/322a2c58625250c42af9a3490b1ed9552b9b8368))
* **areas:** atomic_write preserves the target's permissions; spec §13 erratum 4 records symlink replacement (T3 cycle-1 fold 3#) ([5e0bfb2](https://github.com/equationalapplications/curated-thoughts/commit/5e0bfb2d8a6522231fe1b445e123209bc950e964))
* **areas:** cfg(unix)-gate the atomic-write failure test (CodeRabbit fold CR[#11](https://github.com/equationalapplications/curated-thoughts/issues/11)) ([a71c099](https://github.com/equationalapplications/curated-thoughts/commit/a71c099193cb97a903787b8533d85a20667c3f1d))
* **areas:** cfg(unix)-gate the symlink walk test (CodeRabbit fold CR[#6](https://github.com/equationalapplications/curated-thoughts/issues/6)) ([30431d8](https://github.com/equationalapplications/curated-thoughts/commit/30431d85eb3f20df96158093b5c83a8408b7969d))
* **areas:** check refuses an empty areas_paths map as UNCONFIGURED (CodeRabbit fold CR[#12](https://github.com/equationalapplications/curated-thoughts/issues/12)) ([67a17e1](https://github.com/equationalapplications/curated-thoughts/commit/67a17e11cd429b02548a0e14ae7f42966734c02b))
* **areas:** check walk disables .ignore handling — git's view only (CodeRabbit fold CR[#5](https://github.com/equationalapplications/curated-thoughts/issues/5)) ([2ec4412](https://github.com/equationalapplications/curated-thoughts/commit/2ec4412c7b8c3b2b1cd07482d1028708bb2b031e))
* **areas:** CodeRabbit CR[#7](https://github.com/equationalapplications/curated-thoughts/issues/7) fold — staging closure owns the atomic-write temp sibling; any create/write/sync failure removes it (doc comment honesty updated) ([1c80bf2](https://github.com/equationalapplications/curated-thoughts/commit/1c80bf28592cc1298363a41b2da4cf5409cd63b5))
* **areas:** dedupe the test-only set validator; tests pin the shipped areas_set path (T3 cycle-1 fold 1#) ([c39d7c9](https://github.com/equationalapplications/curated-thoughts/commit/c39d7c94d731edd6b6ea24e806495e08618fed50))
* **areas:** delta-review minor folds — cap guard moved into the shared walk (m1), overlap warning names a's pattern without claiming b matches it (m2), truncation note instead of silent drop (m3), third-compile comment honesty (m4) ([12193fb](https://github.com/equationalapplications/curated-thoughts/commit/12193fbe2f77aa217589fe243d7c7f6b26bce376))
* **areas:** drop hand-written release metadata — releases are bot-managed (T4 cycle-1 fold M2) ([35c25bd](https://github.com/equationalapplications/curated-thoughts/commit/35c25bd9ff6726ee11d2f08eca22eafcba9f2a74))
* **areas:** dropped-wisdom diagnostic reports the actual parse error (CodeRabbit fold CR[#14](https://github.com/equationalapplications/curated-thoughts/issues/14)) ([6d96a39](https://github.com/equationalapplications/curated-thoughts/commit/6d96a39a5e82e14db71a566d816a62e9b478647a))
* **areas:** e2e empty-list pin follows the areas_set refusal wording (T4 cycle-1 fold M1) ([665fe26](https://github.com/equationalapplications/curated-thoughts/commit/665fe26c8f56048656a146cf4c578a88d51ac84d))
* **areas:** fail the checkout walk loudly on unreadable ignore rules (CodeRabbit re-review N1) — a dropped nested .gitignore must not surface false uncovered/dead/overlap results ([c8c5b5b](https://github.com/equationalapplications/curated-thoughts/commit/c8c5b5b5e54c797c7837d1e6a2c82ed8375fcca8))
* **areas:** fold task-2 review minors — ASCII case fold, collision+dead-hub refusal tests, set-13 wrapper assertion ([0bbfb40](https://github.com/equationalapplications/curated-thoughts/commit/0bbfb40b053113d8257798ad0aefe30a710d629f))
* **areas:** fold task-3 delta — merge skips modeled wisdom keys (org_entity_id clear respected), single candidate build, degraded-guard unification ([7fabdb9](https://github.com/equationalapplications/curated-thoughts/commit/7fabdb94be6a10b68e8f2f918ff5246f18dc9e4e))
* **areas:** fold task-3 review — degraded-wisdom registration refusal, round-trip validation, wisdom unknown-key merge (+ minors) ([0316c82](https://github.com/equationalapplications/curated-thoughts/commit/0316c8225b98d28745be4e25b3447feb1a6ba633))
* **areas:** fold-3 controller compile fix — re-wrap registration candidate in Some (gate caught E0308) ([0c5d069](https://github.com/equationalapplications/curated-thoughts/commit/0c5d0698bed597a4c78cfe3ece363c623e2a83f5))
* **areas:** move empty-pattern refusal out of the shared parser into areas_set (T4 cycle-1 fold M1) ([3e5d7ba](https://github.com/equationalapplications/curated-thoughts/commit/3e5d7ba84d38c3f770b30d2fa5aff289016adc81))
* **areas:** parent help text names set/check/rename and both specs (CodeRabbit fold CR[#17](https://github.com/equationalapplications/curated-thoughts/issues/17)) ([69fd8de](https://github.com/equationalapplications/curated-thoughts/commit/69fd8de0ac59a0568e55449ee87f7090f248f916))
* **areas:** re-point refusal reaches the engine — parent-dir pre-check gated to paths the engine would write (T3 cycle-1 fold 2#) ([996703e](https://github.com/equationalapplications/curated-thoughts/commit/996703e2d7e9742fd73666648738a8fdd440161f))
* **areas:** registration-failure refusal names the recovery step (T3 cycle-1 fold 4#) ([ad0184c](https://github.com/equationalapplications/curated-thoughts/commit/ad0184caa8ccd39520b91e0f75532665c637818d))
* **areas:** seeded-brain fixture clears CURATED_BRAIN_CONFIG/DB (CodeRabbit fold CR[#16](https://github.com/equationalapplications/curated-thoughts/issues/16)) ([0c3279c](https://github.com/equationalapplications/curated-thoughts/commit/0c3279c4003b5015f2d3c0005a5e39f2d2eeb8ed))
* **areas:** set overlap warnings are walk-based per spec §4.3.2 (CodeRabbit fold CR[#8](https://github.com/equationalapplications/curated-thoughts/issues/8)) ([ae471a7](https://github.com/equationalapplications/curated-thoughts/commit/ae471a799c9b9f43d0d8beaef2fe928fbb4dacd4))
* **areas:** set refuses a registration that creates a same-survivor collision (CodeRabbit fold CR[#9](https://github.com/equationalapplications/curated-thoughts/issues/9)) ([db606b0](https://github.com/equationalapplications/curated-thoughts/commit/db606b03341430ef284400d575364b13fdb95c09))
* **areas:** set shell normalizes --file before comparing to the configured path (T4 cycle-1 fold m3) ([67f9398](https://github.com/equationalapplications/curated-thoughts/commit/67f9398143c86b9a680cf01e06ae04ed4172b77e))
* **areas:** sort the check walk so the capped sample is deterministic (CodeRabbit fold CR[#19](https://github.com/equationalapplications/curated-thoughts/issues/19)) ([0255254](https://github.com/equationalapplications/curated-thoughts/commit/0255254e76178cb14db57e7043eb7621f9e6a280))
* **areas:** spec ratifies Decision-5 --file language (CodeRabbit fold CR[#1](https://github.com/equationalapplications/curated-thoughts/issues/1)) ([3b08e10](https://github.com/equationalapplications/curated-thoughts/commit/3b08e10f87dbe566c9c753aed9a1f8eeadc5b4c5))
* **areas:** stale LEDGER.md comment cites point at spec §13 errata (T3 cycle-1 fold 5#) ([bbeca42](https://github.com/equationalapplications/curated-thoughts/commit/bbeca4225289eadebea8ce338544a678d76cdf49))
* **areas:** T4 controller fixup — orchestrator §4.3.1 guard order: unconfigured/unknown-key refusals before liveness (gate caught spec §9 set-2/set-3 refusal texts unreachable: live_survivor pre-empted with 'survivor not live') ([2bca9b2](https://github.com/equationalapplications/curated-thoughts/commit/2bca9b21f4b5639749303d8fccee7293d1580cfe))
* **areas:** T4 controller fixup — run_ct_stdin pipes stdout/stderr (spawn inherits by default; 12 empty-buffer failures) ([a777bff](https://github.com/equationalapplications/curated-thoughts/commit/a777bffbd3d18150160da2aca0d95d70af1615ed))
* **areas:** T4 controller fixups — AreasSetCli params struct (clippy too_many_arguments), E0382 clone in fixture_target ([e347243](https://github.com/equationalapplications/curated-thoughts/commit/e3472435aa1101a248676bb1f885856cd5afc9af))
* **areas:** T4 delta fold — refuse area with no --pattern (M1), pin pattern-before-area refusal (m1), guard index-pairing assumption (m2) ([27b1a9f](https://github.com/equationalapplications/curated-thoughts/commit/27b1a9fc43aec465a2527e87b1b074fb2f6ef806))
* **areas:** T4 review fold — M1 inline multi-pattern pairing via ArgMatches indices, M2 cap check after filters, m1 serde_yaml render, m4 fixture_target, m5 relative --file test ([ca75e36](https://github.com/equationalapplications/curated-thoughts/commit/ca75e3646d0fba5e7c32a4dfee1d203cd303139a))
* **areas:** T5 controller compile fixup — 2-tuple destructure in dead-pattern scan (gate caught E0308) ([83f5ae2](https://github.com/equationalapplications/curated-thoughts/commit/83f5ae20e24c9fd18f81806bb366980ecbb07f75))
* **areas:** T5 delta fold — REVERT dot-file-invisibility ruling (M1 walk/matcher disagreement closed), follow_links explicit (m1), stdin empty-list e2e test (m4) ([d8ed0e6](https://github.com/equationalapplications/curated-thoughts/commit/d8ed0e6ffe6a62d2357c92f75b43ef018797ab32))
* **areas:** T5 review fold — dot-FILES only skipped (M1 walk/matcher agreement), engine-level empty-list refusal (m1), coverage seams (m2/m3) ([29d4c23](https://github.com/equationalapplications/curated-thoughts/commit/29d4c2384df3ca353e5810b5829f5176e7d16037))
* **areas:** T6 review fold — truncated walk is never clean (M1, §5.1a marker restored), deterministic stored-area order (m1), single-parse check (m2), cause-survival pin (m3), task-7 CLI test plan recorded (m4) ([0b7233d](https://github.com/equationalapplications/curated-thoughts/commit/0b7233da6c9989eea2bbcf97cf4608541cf2c703))
* **areas:** T7 review fold — text mode carries truncation (M1: render_check_text factored + unit pin, summary suffix), exit-3 doc honesty (m2), vacuous false-clean assert replaced (m3), dead-pattern block+total pinned (m4), finding-line anchors (m5), refused comment accuracy (m6) ([a93ac07](https://github.com/equationalapplications/curated-thoughts/commit/a93ac07311e010b937ea0e233658e64a6795f038))
* **areas:** walk error message covers unparseable ignore rules too (T4 cycle-1 fold m2) ([cb3f90b](https://github.com/equationalapplications/curated-thoughts/commit/cb3f90b0d6ee0ca258b4ff573c7511752f0984b3))

## [3.24.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.24.0...v3.24.1) (2026-12-01)

### Bug Fixes

* fold T4 Fable — M1 operator-facing activate_instr1 notes (config-reference + 8b/voyage bench docs), m1 OD-4 fact fix, m2 spec bookkeeping, m3 verbatim->recipe wording, m4 header tripwire wording, m5 voyage-None + 8b value pins in gate_keys, m6 canary explicit key pin, m8 spec paths + sweep headers ([5bd64f6](https://github.com/equationalapplications/curated-thoughts/commit/5bd64f6dea84451f892e7dee55025c65991832a8))

## [3.24.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.23.0...v3.24.0) (2026-12-01)

### Features

* **config:** librarian_guidance setting, resolution, cap, watermark exclusion (task 5) ([4b800c3](https://github.com/equationalapplications/curated-thoughts/commit/4b800c3e76065a3f1c24c95e78e2db90399ea035))
* **db,synthesis:** deposit kind binds okf_type, outbox parity, recall/brief surface (task 3) ([3280404](https://github.com/equationalapplications/curated-thoughts/commit/3280404ee78ec6d373f34863b870913199058e7c))
* **librarian:** deposit_kind_from_content, deposit-path gated (task 2) ([8d35742](https://github.com/equationalapplications/curated-thoughts/commit/8d357429162f8be465a7e2a785f846aace16c4e8))
* **synthesis:** brain-guidance prompt section, Synthesize only (task 6) ([6ce6347](https://github.com/equationalapplications/curated-thoughts/commit/6ce634718aed4a4d58f2b62a93adc39084092cef))
* **synthesis:** built-in leave-out rule in both prompt bases (task 4) ([ec3128b](https://github.com/equationalapplications/curated-thoughts/commit/ec3128b0b03bfa93bdecdb796d7d37a6925caa35))
* **tools:** ct librarian set — guidance, tiers, schema, json surface (task 7) ([552db68](https://github.com/equationalapplications/curated-thoughts/commit/552db6850f336836a0fb2bb1034470403524b18a))
* **wisdom-deposit:** deposit kind param, vocab door, frontmatter render (task 1) ([683cb67](https://github.com/equationalapplications/curated-thoughts/commit/683cb676c00bd4d0d7b5032798e66fe5eb24d808))

### Bug Fixes

* **config:** fold T3-1b — spec tests 2/14/16 end-to-end (kind-to-row, cross-machine parity, brief tier order), Q3 guidance_malformed + guidance_unknown_key diagnostics, docs arm-c caution, spec status Implemented (M5, m1, m2, m3, m4, m6) ([2bb6c1a](https://github.com/equationalapplications/curated-thoughts/commit/2bb6c1a6e564116149de39af74e0d9f42c19da07))
* **config:** fold T3-1c — cycle-2 minors (m-A malformed_keys serde-skip, m-B --schema conditional watermark wording, m-C generate_summary_with kind-derivation test, n-1 plan warning parity) ([9ca751f](https://github.com/equationalapplications/curated-thoughts/commit/9ca751f2873064e22d1654680b3e9995d0494008))
* **config:** real watermark-invariance test + deduped over-cap load diagnostic (task 5 fold) ([9dcbb26](https://github.com/equationalapplications/curated-thoughts/commit/9dcbb26a5317bb91370852a1703cb428aa4a2404))
* **gate:** fold T3-1d — Fable c1 fixes (M1 shared c3_pass predicate, M2 skip-never-fail, m2 null-guidance loader, m3 glob seam narrowed, m4 print-once diagnostics, m5 kind vocab discovery, m6 schedule wording, m7 stale labels) ([3b72f9b](https://github.com/equationalapplications/curated-thoughts/commit/3b72f9b9450ea0d3735748586626b96157a19ddd))
* **synthesis:** lost-kind diagnostic names the deposit (task 3 fold m-1) ([761b6da](https://github.com/equationalapplications/curated-thoughts/commit/761b6da542f89d41dd3853dc9b6eaacb44cc1187))
* **tools:** ct librarian set fold — atomic single write, clean --json stdout, clear-scope ruling ([5acb5e3](https://github.com/equationalapplications/curated-thoughts/commit/5acb5e3b7509ae3813dfb911e09168054e54723a))
* **tools:** fold T3-1a — ct librarian set review fixes (M1 degraded-ingest refusal, M2 glob refusal, M3 --schema writes ontology.schema per spec D intent, m5 flag-name) + errata adjudication ([3e8b632](https://github.com/equationalapplications/curated-thoughts/commit/3e8b63230dff90a521b8f8428a685d8291a85580))
* **tools:** fold T3-1e — Fable delta-c2 fixes (M1 plan-path read-only schema open, dm1 docs seam wording, dm2 empty-kind degrade, dm3 non-string-kind log, dm4 keyed print-once latch, dm5 null folders, dm6 removal wording, dm7 per-run gate wording, errata UTC) + controller fixups (LazyLock latch static, sidecar-parity assertion corrected to WAL-reader semantics) ([64fa2b6](https://github.com/equationalapplications/curated-thoughts/commit/64fa2b6b23736eeb27e4f670b81f1b5f23aeaf98))

## [3.23.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.22.0...v3.23.0) (2026-11-30)

### Features

* **doctor:** uncalibrated wisdom-floor warning with scheme-suffixed key (task 2) ([2574bcd](https://github.com/equationalapplications/curated-thoughts/commit/2574bcddab1edbfba2fe80c5f6f886cf951aaf65))
* **tools:** ct status wisdom_floor state in text + JSON (task 3) ([964a68a](https://github.com/equationalapplications/curated-thoughts/commit/964a68a335f04ba623ea7b6e523c01258c1ac7ab))
* **wisdom-match:** shared wisdom floor-state helper for doctor + status (task 1) ([efdb928](https://github.com/equationalapplications/curated-thoughts/commit/efdb928569723602800f7eafce2bf418353d4078))

### Bug Fixes

* T3 delta folds — honest raw-fallback pin comment + Task 6 mutation-pin obligation, doctor silent-skip warning on unopenable brain.db, spec status flip to Implemented (code tasks 1-5) ([882c2c9](https://github.com/equationalapplications/curated-thoughts/commit/882c2c93e73fa8bd7c5bfbb0a57dd18de8d4e297))
* T4 Fable folds — Errata E6 durable Task 6 home + E7 OD-4 owner question, doctor stub passthrough (E4), distinct brain.db text, m5/m6/m8 tests ([779383e](https://github.com/equationalapplications/curated-thoughts/commit/779383e4080a79be3e7b8de83c7effdc5b90edf3))
* tasks 1-3 T1.5 delta folds (SchemeUnreadable fail-closed arm, distinct doctor text, coverage tests) ([5263f25](https://github.com/equationalapplications/curated-thoughts/commit/5263f25d9fdc20a2644f5da780984be41595d5d9))
* tasks 1-3 T1.5 r1 review folds (fail-closed floor-state arm, doctor db-open scope, status malformed-config degrade) ([cac60ba](https://github.com/equationalapplications/curated-thoughts/commit/cac60bac086c674beef57f3f6f9f2627bcd1e449))

## [3.22.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.21.1...v3.22.0) (2026-11-29)

### Features

* **cli:** wiki_rows Live/History modes + ct wiki get state labels (task 6) ([178d503](https://github.com/equationalapplications/curated-thoughts/commit/178d5036bb49c267bccfbc0d863bd2ffd7d5eac5))
* **tools:** calibration driver adopts shared eligibility arms (task 4) ([7bb9926](https://github.com/equationalapplications/curated-thoughts/commit/7bb9926f2a2606aa485c80d0a4ce94ae3309acb6))
* **tools:** semantic_search p95 bench harness (task 9) ([4bf242a](https://github.com/equationalapplications/curated-thoughts/commit/4bf242a517381b28ad77fe2bd0691f07887251bc))
* **wisdom-match:** corrections chain drops forgotten facts (task 2) ([c1c4cec](https://github.com/equationalapplications/curated-thoughts/commit/c1c4cec266c3c56d7361e9949633d7d308f4ee56))
* **wisdom-match:** temporal arms alias variant + shape guard (task 1) ([6972a45](https://github.com/equationalapplications/curated-thoughts/commit/6972a45e305790314719d544673e4a532368e055))

### Bug Fixes

* **cli:** task 6 review folds (superseded guard mirrors the core probe, in-effect label) ([66a9ab9](https://github.com/equationalapplications/curated-thoughts/commit/66a9ab9dda516600421d85af18314ba7f384ce4e))
* coderabbit round-1 folds — shape-adaptive deposit gate, case-sensitive path match, forgotten-only alias arm, bench profile validation (tier-3 loop 1) ([1875a78](https://github.com/equationalapplications/curated-thoughts/commit/1875a78cf3e11e4c27b7a1a70a22e8555c720b35))
* **graph:** task 7 review folds (word-boundary :now literal replace, wrapper comment truth) ([bacf11b](https://github.com/equationalapplications/curated-thoughts/commit/bacf11bd945a8ff4bab7ec41bb3f209b5679c18c))
* **graph:** wiki graph + search gate temporal arms (task 7) ([f3ae963](https://github.com/equationalapplications/curated-thoughts/commit/f3ae963382b0e338f9c34da899ff6287f4fe1495))
* **guard:** same-ident push_str continuations + needle-uniqueness assertion (task 11 fold n1) ([07b1ba8](https://github.com/equationalapplications/curated-thoughts/commit/07b1ba891c13196c80360854fcee1101d46daae4))
* **guard:** scope allowlist arm + surface checks to the pinned statement (task 11 review M1) ([3d7c17e](https://github.com/equationalapplications/curated-thoughts/commit/3d7c17e78bca6d6b9674e56e1d2188e3cfe4af07))
* **librarian:** synthesis candidates gate temporal arms (task 10) ([846d42e](https://github.com/equationalapplications/curated-thoughts/commit/846d42eff31ecd70b46d57b494592481e925c81c))
* **librarian:** task 10 review fold (clock-source comment truth) + LEDGER row ([7b209d2](https://github.com/equationalapplications/curated-thoughts/commit/7b209d24dbacf8bc0a967cdd30be0bac91a1a070))
* **mcp:** curated_get_wiki_entry hides superseded/expired, confidence ordering (task 5) ([7809494](https://github.com/equationalapplications/curated-thoughts/commit/780949420374d1d3a0e6e077ae3effb45ec06b68))
* **queue:** confirmation queue drops forgotten facts (task 3) ([72ebf87](https://github.com/equationalapplications/curated-thoughts/commit/72ebf870ed1f6e8712dc60ac1043d84196d23bba))
* **queue:** task 3 review folds (comment truth, conditional :now bind, re-learned fact pin) ([05e746b](https://github.com/equationalapplications/curated-thoughts/commit/05e746b5cb1d4b3294735dc08c7c966181acd106))
* **search:** chunk surfaces gate factless deposits (task 8) ([d714319](https://github.com/equationalapplications/curated-thoughts/commit/d7143191154bd7768fd2329732b88b7667a65dc5))
* **search:** task 8 fold (spec §6.1 live-row assertions on archived-state hidden tests) ([a6b50e1](https://github.com/equationalapplications/curated-thoughts/commit/a6b50e16a7ee1a04d616ab9558cddc3da4ec4b2f))
* tier-4 fable folds — fail-closed gate probe, derived label split, segment rule tightened (loop 1) ([7fb7236](https://github.com/equationalapplications/curated-thoughts/commit/7fb7236007b5332c553b30b98f5b7414aa3d5168))
* whole-branch review folds m1-m4 + n1-n2, edition-2021 fmt (lane 1 closeout) ([8bbbddb](https://github.com/equationalapplications/curated-thoughts/commit/8bbbddb4d0724944c690df9cbd249d3be539d2e4))
* wiki_rows probes + query in one read transaction (coderabbit round-2) ([e88a5af](https://github.com/equationalapplications/curated-thoughts/commit/e88a5af06b6154b64830ffc0c5210f3ed5cf8ed7))

## [3.21.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.21.0...v3.21.1) (2026-11-29)

### Bug Fixes

* **prune:** COALESCE the warn-branch attempts aggregate (CodeRabbit Minor) ([2003921](https://github.com/equationalapplications/curated-thoughts/commit/200392187a5d97ec296492da2856af470bccc208))
* **prune:** trim pending vector_removals backlog at prune time (port of engine 9.19.0 valve) ([69aa4a5](https://github.com/equationalapplications/curated-thoughts/commit/69aa4a5614f23e4344d89dc3dfe837dc276f1b70))

### Dependencies

* **deps:** adopt expo-llm-wiki 9.20.1 (pins, overrides, lockfile) ([bed8bfa](https://github.com/equationalapplications/curated-thoughts/commit/bed8bfa4e3236f2edee3a64a9764320267ba1015))

## [3.21.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.20.0...v3.21.0) (2026-11-28)

### Features

* **app:** keep delivery audit rows off the activity timeline ([9ee2250](https://github.com/equationalapplications/curated-thoughts/commit/9ee2250cdecf72cd659661127eb5351155823df4))
* **brief:** build_brief_at over the shared recall arms ([0c7b474](https://github.com/equationalapplications/curated-thoughts/commit/0c7b474f543e5041788f11e962e71969e258c425))
* **brief:** covered-topics index with shed ladder ([71f0abd](https://github.com/equationalapplications/curated-thoughts/commit/71f0abdcf233523881d4750a5b991916fac2171d))
* **brief:** pure ordering and fitting ([592f631](https://github.com/equationalapplications/curated-thoughts/commit/592f6315ff6ddc533314a622490563c9df0503d4))
* **config:** resolve_brief_scope with shared repo and org helpers ([474cad8](https://github.com/equationalapplications/curated-thoughts/commit/474cad82efe1ff1d9e702e8c2fe7e4be50ce8902))
* **ct:** ct wisdom brief command ([03d7922](https://github.com/equationalapplications/curated-thoughts/commit/03d792259ac4e23ecbdeb8e1e4cfc3225738ab4d))
* **ct:** fail-open delivery log module ([69b6a32](https://github.com/equationalapplications/curated-thoughts/commit/69b6a327f791aec5c2858ec5b4613b2284f9bce0))
* **ct:** log brief deliveries ([dc25256](https://github.com/equationalapplications/curated-thoughts/commit/dc25256f9b983f53480440de9422ba15055792cb))
* **ct:** log ct wisdom match deliveries ([a69b4cf](https://github.com/equationalapplications/curated-thoughts/commit/a69b4cfc5f2d542d99763ccec4c871c9b587df47))
* **recall:** RecallArms.has_area ([6ce3fe6](https://github.com/equationalapplications/curated-thoughts/commit/6ce3fe695030c96b88924d8bcd7ae779fd03f12a))

### Bug Fixes

* **brief:** address CodeRabbit review on [#405](https://github.com/equationalapplications/curated-thoughts/issues/405) ([10a3708](https://github.com/equationalapplications/curated-thoughts/commit/10a3708b6c47e80a92c7fb01f1d20fc59eda5b02))
* **brief:** no_prefix wins over unresolved in scope_reason ([9c3037f](https://github.com/equationalapplications/curated-thoughts/commit/9c3037f06fa636844ad4721bfb5ac45c314f0ca8))
* **brief:** tolerate malformed rows, one read snapshot, consistent area counts ([8e8d367](https://github.com/equationalapplications/curated-thoughts/commit/8e8d367437c5cdcf85262bc39269824eed8fc8cb))

## [3.20.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.19.0...v3.20.0) (2026-11-28)

### Features

* **wisdom:** additive kind field on items and corrections ([78127ce](https://github.com/equationalapplications/curated-thoughts/commit/78127ce0c6169eb270dc0b6249e42cd31d6b4ad1))
* **wisdom:** entry_recall_arms shared recall eligibility ([e8995e5](https://github.com/equationalapplications/curated-thoughts/commit/e8995e5c802eae5558cab1f5d751d48638b65191))
* **wisdom:** kind vocabulary and shared recall item builder ([ef77929](https://github.com/equationalapplications/curated-thoughts/commit/ef77929c5c834ff9f87252c479e73e409205455a))

### Bug Fixes

* **recall:** app recall skips superseded/expired facts, adds kind ([dfe2442](https://github.com/equationalapplications/curated-thoughts/commit/dfe244230db7bf21c20bf585bce450447432f0e8))
* **recall:** ct/sidecar recall skips superseded/expired facts, adds provenance, kind, ordinal ([1460c9b](https://github.com/equationalapplications/curated-thoughts/commit/1460c9b3a484f81d6a154cc7d80d7b06b368fbb4))
* **recall:** half-migrated supersession shape, strict probes, okf_type robustness, tests, cleanups ([57797a5](https://github.com/equationalapplications/curated-thoughts/commit/57797a58d663a7b9a095a123be86316ed135777c))
* **recall:** wiki leg runs when the chunk leg is empty ([e26eb3e](https://github.com/equationalapplications/curated-thoughts/commit/e26eb3e84f69e38758511bcbcf9dbde6fae03426))

## [3.19.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.18.0...v3.19.0) (2026-11-28)

### Features

* **bundle:** export carries forgotten_at in ExportEvent + log-line grammar ([#398](https://github.com/equationalapplications/curated-thoughts/issues/398)) ([d756e37](https://github.com/equationalapplications/curated-thoughts/commit/d756e37d4b0d8c0cd2de3d802a247a6062b223f4))
* **bundle:** import applies forgotten_at verbatim, reconciles dups ([#398](https://github.com/equationalapplications/curated-thoughts/issues/398)) ([61decb9](https://github.com/equationalapplications/curated-thoughts/commit/61decb9147a96f18824cc45581520e2a8546ef5e))
* **bundle:** ParsedEvent carries forgotten_at from the id comment ([#398](https://github.com/equationalapplications/curated-thoughts/issues/398)) ([ef0b457](https://github.com/equationalapplications/curated-thoughts/commit/ef0b457e27d1404a1e23f41bc3e1690d34e09024))
* **okf:** forgotten: key in the event-line id comment grammar ([#398](https://github.com/equationalapplications/curated-thoughts/issues/398)) ([b6a9972](https://github.com/equationalapplications/curated-thoughts/commit/b6a99725229348b61a6c1c284cd6a7ecb2f621e5))

### Bug Fixes

* **bundle:** drop unused mut in round-trip test — CI clippy (test profile) finding ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([acddb9f](https://github.com/equationalapplications/curated-thoughts/commit/acddb9f253eeb4e905ab3421b52f7cb66cae6896))
* **bundle:** dup tombstone polarity is refuse-foreign-only — task/dangling ids pass (T4 r5 M1); r5 minor folds ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([1cf2ff1](https://github.com/equationalapplications/curated-thoughts/commit/1cf2ff1268e3a97567a485dbace419ff70416984)), closes [#398](https://github.com/equationalapplications/curated-thoughts/issues/398)
* **bundle:** dup tombstone refuses foreign-linked rows; gate unconditional on all shapes (T4 r4 M1); r4 minor folds ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([561c4ec](https://github.com/equationalapplications/curated-thoughts/commit/561c4ecedb75d009590b63b976680878304b5477))
* **bundle:** dup tombstone scoped to the import's entity CLUSTER — merged-loser rows reconcile (CodeRabbit CR-1); fix spec cargo command order (CR-2) ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([7012351](https://github.com/equationalapplications/curated-thoughts/commit/701235158fc77523d94686eae5f5ba795f99dace))
* **bundle:** forgotten fresh-INSERT tombstone cluster-gated (T4 r1 M1); folds m2/m4/m5/m6/m1-spec-errata ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([33ff08e](https://github.com/equationalapplications/curated-thoughts/commit/33ff08eff54f89b209d54eeb8637a7dc7c5b0a07))
* **bundle:** forgotten-event linkage kept only within the import cluster — tombstone kept verbatim, linkage dropped when unprovable (T4 r2 M1/M2); folds m2/m3/m4 ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([8b454ec](https://github.com/equationalapplications/curated-thoughts/commit/8b454ecfda155674f5b8c20138c2a5c88d9511d3))
* **bundle:** linkage gate covers EVERY fresh insert — live inserts can no longer flip foreign entry visibility either direction (T4 r3 M1/M2); folds m1-m4, m6 ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([8257a3a](https://github.com/equationalapplications/curated-thoughts/commit/8257a3a45cfa9f3aacabaec7ac673961e64093c8))
* **bundle:** refusal warning names the right cause; refusal observable + residual wording corrected (T4 r6 m1-m4) ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([aef24c1](https://github.com/equationalapplications/curated-thoughts/commit/aef24c183d670eaa8ad673a3a0075e2960986887))
* **bundle:** scope dup tombstone to the importing entity — T1.5 r1 MAJOR; cross-entity id collision test ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([db3c935](https://github.com/equationalapplications/curated-thoughts/commit/db3c935e8c5894fb41ce535c3630c52863a919cc))
* **bundle:** T1.5 r2 minors — legacy append empty-id guard, parametrized test SQL, Replace-mode forgotten_at coverage test ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([766bfa2](https://github.com/equationalapplications/curated-thoughts/commit/766bfa2f8c5482f7817a2cf1c44f1f9a38608c9d))
* **traversal:** allow clippy::too_many_arguments on fetch_neighbors — gate param pushed it to 8 ([#402](https://github.com/equationalapplications/curated-thoughts/issues/402)) ([d5d43c4](https://github.com/equationalapplications/curated-thoughts/commit/d5d43c49d7d70e0654d53014e91fea77056ab77e))

### Performance Improvements

* **gate:** live-half partial index llm_wiki_events_related_live_idx + parity allowlist ([#401](https://github.com/equationalapplications/curated-thoughts/issues/401)) ([55ad9af](https://github.com/equationalapplications/curated-thoughts/commit/55ad9afc41c0e7f57fc0227a5ea25e7db9ae553d))
* **traversal:** gate arms resolved once per walk in both public entries ([#400](https://github.com/equationalapplications/curated-thoughts/issues/400), closes [#399](https://github.com/equationalapplications/curated-thoughts/issues/399)) ([d020f15](https://github.com/equationalapplications/curated-thoughts/commit/d020f15c911cb589c55df29ad372c6328a3fc201))

## [3.18.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.17.2...v3.18.0) (2026-11-27)

### Features

* **db:** forgotten-event anti-join index mirror + shape probe (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([63b50d6](https://github.com/equationalapplications/curated-thoughts/commit/63b50d6023c15e752ff2a05d0aa7b47971742004))
* **events:** event readers honor forgotten_at (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([e4409a8](https://github.com/equationalapplications/curated-thoughts/commit/e4409a846b34568b7781da351c8d286d9bedbef3))
* **read-paths:** route all entry read paths through the forgotten gate (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([465f1b1](https://github.com/equationalapplications/curated-thoughts/commit/465f1b1d8412da25cae4c39a25c7ba2298fcd71e))
* **wisdom_match:** forgotten-facts survival guard in the shared entry predicate (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([9e94deb](https://github.com/equationalapplications/curated-thoughts/commit/9e94debb3c2f6a9749cd6aee3928a07cdbf26b86))

### Bug Fixes

* **connections:** drop edges to forgotten endpoints; validate arm alias (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([ef5b512](https://github.com/equationalapplications/curated-thoughts/commit/ef5b512d2ae2be8d23289f08c4a411265027e97d))
* **connections:** gate entity endpoint labels and backlinks against forgotten facts (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([68eb0ee](https://github.com/equationalapplications/curated-thoughts/commit/68eb0ee19c6d195d9f52420a0128599d91c66f97))
* **forgotten-gate:** arm probe is column-shape-only, independent of the scheme resolver (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([4ac2ca1](https://github.com/equationalapplications/curated-thoughts/commit/4ac2ca12e16514117a26a9b6c9067cf16d6b25b7)), closes [#400](https://github.com/equationalapplications/curated-thoughts/issues/400)
* **forgotten-gate:** gate librarian synthesis candidate facts; fold T3 re-review r3 (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([92af714](https://github.com/equationalapplications/curated-thoughts/commit/92af714564b9cd2ee33f06dfa362007752409732)), closes [#398](https://github.com/equationalapplications/curated-thoughts/issues/398)
* **read-paths:** gate MCP sidecar, ct CLI, and entity-facts surfaces with the shared forgotten arm (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([4510d7e](https://github.com/equationalapplications/curated-thoughts/commit/4510d7ee6b8240ed8f7d97ca47bfa3263ea1d65a))
* **wiki_graph:** gate traversal edge joins against forgotten facts (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([5db32c4](https://github.com/equationalapplications/curated-thoughts/commit/5db32c445eecccd3a7a7971146f9dd2366fba8d8))
* **wisdom_match:** case-insensitive arm alias guard; connections test coverage (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([a725f5a](https://github.com/equationalapplications/curated-thoughts/commit/a725f5a9738159183458140bd627dc8c6369b003))
* **wisdom_match:** probe requires related_entry_id with forgotten_at; arm-shape tripwire returns Err (issue [#378](https://github.com/equationalapplications/curated-thoughts/issues/378)) ([46bf4c7](https://github.com/equationalapplications/curated-thoughts/commit/46bf4c725229a3711e9a40746b343842c0ff31aa))

## [3.17.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.17.1...v3.17.2) (2026-11-27)

### Bug Fixes

* **confirmations:** consume the dual-gate dirty flag before the apply — closes the superseded-worker set-then-clear race (rung-3 major) ([#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([7b3bf0e](https://github.com/equationalapplications/curated-thoughts/commit/7b3bf0e0f4a3e54dbee1f191ca1f354d59681ab1))
* **confirmations:** memo pre-read stat in the dual gate; rung-1 folds — ledger path text, race-rule wording ([#382](https://github.com/equationalapplications/curated-thoughts/issues/382), [#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([4f9e1ac](https://github.com/equationalapplications/curated-thoughts/commit/4f9e1ac8f65a4c6bee4e2601b6929a5f06fa1b80))
* **confirmations:** recover the confirmations slot from a poisoned mutex — a panicking hook no longer disables the drain leg (rung-4 major) ([#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([8007446](https://github.com/equationalapplications/curated-thoughts/commit/80074468d2f13b8377a9bab5b7be9a19cf0e7453))
* **restore_sync:** marker read failures propagate, destinations preserved byte-exact, rollback removes the marker first (CodeRabbit round 3 — 3 majors) ([584de6d](https://github.com/equationalapplications/curated-thoughts/commit/584de6da1b69e3fc66d9453c3c8aa5fbdb8d6c95))
* **restore_sync:** marker retained until the config is persisted; failed startup alignment is fail-closed (CodeRabbit T4-follow-up round 2) ([220d25b](https://github.com/equationalapplications/curated-thoughts/commit/220d25b059a615212981e6147b46cbcfe8c2f9b6))
* **restore_sync:** recovery aligns the config to the marker's destination root — closes the crash-window wrong-root rederive (CodeRabbit T4-follow-up Major) ([189be4a](https://github.com/equationalapplications/curated-thoughts/commit/189be4a6c7c71b3a06afa759b77c3b5114ffefbf))
* **switch:** rederive stated-ledger keys after restore, unstamp on failure (spec §2-A, [#382](https://github.com/equationalapplications/curated-thoughts/issues/382)) ([2e64dba](https://github.com/equationalapplications/curated-thoughts/commit/2e64dba3c2f42cc73f983bf59cd5c7582e935223))
* **switch:** T4 fold — structural rederive retry via staged-stamp clear; unstamp error propagated; test + spec hygiene ([#382](https://github.com/equationalapplications/curated-thoughts/issues/382), [#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([a7bb80e](https://github.com/equationalapplications/curated-thoughts/commit/a7bb80eecff10bdea341c0c63308204274dc66d4))

### Performance Improvements

* **confirmations:** replace the per-job dirty flag with an entries-table watermark — the §2-B skip branch becomes reachable ([#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([89cac2d](https://github.com/equationalapplications/curated-thoughts/commit/89cac2d6b8f51e4b0e9463fee9a88019b1be2413))
* **confirmations:** skip idle-crossing scan unless ledger changed or entries written (spec §2-B, [#385](https://github.com/equationalapplications/curated-thoughts/issues/385)) ([f9e690b](https://github.com/equationalapplications/curated-thoughts/commit/f9e690b2e633ec8ee27dfaf09983c83feaeadefe))

## [3.17.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.17.0...v3.17.1) (2026-11-26)

### Bug Fixes

* **ci:** exclude scripts/ from vitest — node:test files broke the frontend job ([c3f830a](https://github.com/equationalapplications/curated-thoughts/commit/c3f830a9d7a4b69f63c3a0fa11c8e6963c1022e5))
* **ci:** harden release-age gate per review r1 ([2d2b5ab](https://github.com/equationalapplications/curated-thoughts/commit/2d2b5ab59320ef584c0038559c9f134be73013c0)), closes [#revision](https://github.com/equationalapplications/curated-thoughts/issues/revision)
* **ci:** pin gate actions by SHA, clamp Retry-After, retry transient 5xx, youngest-file PyPI timestamps ([a9b3da9](https://github.com/equationalapplications/curated-thoughts/commit/a9b3da9028efa693e021f1b14bdf9033aa411dcf))
* **ci:** report the gate on every PR so it can be a required check ([9862bc0](https://github.com/equationalapplications/curated-thoughts/commit/9862bc06c744b9ba355bb0b39f9d142915d46340))
* **ci:** wire Python lockfiles into the release-age trigger and check loop ([f6f1ad1](https://github.com/equationalapplications/curated-thoughts/commit/f6f1ad159c2642fb183cfd14b9de370e116710b3))
* **gate:** delta keys include source; same-version source swaps fail closed ([972cef8](https://github.com/equationalapplications/curated-thoughts/commit/972cef88d8d9528942c95e15772111187251e3f0)), closes [lands-via-#388](https://github.com/equationalapplications/lands-via-/issues/388)
* **gate:** delta-nit folds — drop duplicate 503 retry branch, cite PR [#391](https://github.com/equationalapplications/curated-thoughts/issues/391) in policy doc, pin pip comment semantics ([8a2cdb9](https://github.com/equationalapplications/curated-thoughts/commit/8a2cdb90b78d385a84b6c6cb4c3f156fe489b948))
* **gate:** fail closed on poetry [package.source]; uv local members skip; test hygiene ([6e0f3af](https://github.com/equationalapplications/curated-thoughts/commit/6e0f3afb2dae92a569efb91f96542c306a4c3c9f))
* **gate:** fold CodeRabbit threads — fail-closed requirements includes, stable problem identities, poetry source retention, comment-aware continuations, attached short options, inherited index carry, network-free test ([81cf1cb](https://github.com/equationalapplications/curated-thoughts/commit/81cf1cbf5cf5d06c4432daa888f2cf615c54be71))
* **gate:** pip-exact continuations, optparse abbreviation canonicalization, include-graph delta auditing (CodeRabbit round 2) ([4245e7a](https://github.com/equationalapplications/curated-thoughts/commit/4245e7a4cb2964ea2766293f789134e2274625d3))
* **gate:** Python parsers now honor the delta fail-closed source rule ([4482304](https://github.com/equationalapplications/curated-thoughts/commit/4482304097ee0d138c4e7986c403bf976911149a))
* **gate:** T3 r5 confirmation folds — per-table poetry problems, BASE_REF verify, label fix ([86f4e2a](https://github.com/equationalapplications/curated-thoughts/commit/86f4e2a6e25971250d3bf50867b38093b78e1158))
* **gate:** token-scan option lines, fail delta on inherited includes, keep poetry source identity in entry delta ([75c2438](https://github.com/equationalapplications/curated-thoughts/commit/75c24385a4df8bf3c4d00e0e1bed933bb57b9a5a))

## [3.17.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.16.4...v3.17.0) (2026-11-26)

### Features

* **deposit:** record blocked_by_privacy_mode in kick ledger error column ([#362](https://github.com/equationalapplications/curated-thoughts/issues/362)) ([ebdbf8b](https://github.com/equationalapplications/curated-thoughts/commit/ebdbf8b8cf556f17d18147b1b4d2130aae0f0550))

### Bug Fixes

* **privacy:** make Strict card copy honest about embeddings ([024fcf9](https://github.com/equationalapplications/curated-thoughts/commit/024fcf92ec2d6b0ee379537dac15b4399f50b380))

## [3.16.4](https://github.com/equationalapplications/curated-thoughts/compare/v3.16.3...v3.16.4) (2026-11-26)

### Bug Fixes

* **ci:** keep [extras] names parseable in requirements regex ([fbaa19b](https://github.com/equationalapplications/curated-thoughts/commit/fbaa19ba5d291531d8b36e9836824d247c6e1f8b))
* **ci:** resolve eslint findings in release-age script ([e56ff54](https://github.com/equationalapplications/curated-thoughts/commit/e56ff54dc1693f60c88c5a32ed7394834206157d))
* **ci:** strip PEP 508 extras before PyPI lookup ([f3059aa](https://github.com/equationalapplications/curated-thoughts/commit/f3059aa1063fe4dd1eee9cacfc5d7d446a79336b))

## [3.16.3](https://github.com/equationalapplications/curated-thoughts/compare/v3.16.2...v3.16.3) (2026-11-26)

### Bug Fixes

* **pipeline:** install the Run 2 confirmations hook inside start_pipeline ([#381](https://github.com/equationalapplications/curated-thoughts/issues/381)) ([52c9b80](https://github.com/equationalapplications/curated-thoughts/commit/52c9b80d9ea4a32ae6b22b10c663900536635af1))

### Performance Improvements

* **stated-ledger:** skip the wiki-wide hash scan when the confirmations ledger is empty ([#381](https://github.com/equationalapplications/curated-thoughts/issues/381)) ([83bcdc5](https://github.com/equationalapplications/curated-thoughts/commit/83bcdc5fb36c3de016eff7ba633b02dc1c6dc85d))

## [3.16.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.16.1...v3.16.2) (2026-11-26)

### Bug Fixes

* **ci:** remove keyless env: block that made build.yml unparseable ([58c993a](https://github.com/equationalapplications/curated-thoughts/commit/58c993a14b48fba543b5214b349b22264afa00a9)), closes [#337](https://github.com/equationalapplications/curated-thoughts/issues/337) [#337](https://github.com/equationalapplications/curated-thoughts/issues/337)

## [3.16.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.16.0...v3.16.1) (2026-11-26)

### Bug Fixes

* **db:** migrate repair reports to stderr — stdout is the --mcp JSON-RPC channel ([#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([e2a490e](https://github.com/equationalapplications/curated-thoughts/commit/e2a490e93bd22c3ca91f0f939a925597970ceda5))
* **db:** sweep the stated-ledger, kick-state and source-store tables on vault switch ([#376](https://github.com/equationalapplications/curated-thoughts/issues/376), [#213](https://github.com/equationalapplications/curated-thoughts/issues/213)) ([d4d00fc](https://github.com/equationalapplications/curated-thoughts/commit/d4d00fcb0fe8bbb238417225cee9e7386e2dc41c))
* **pipeline:** confirmations hook fires on every drain crossing, epoch-guarded (T3 r1, [#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([5db755c](https://github.com/equationalapplications/curated-thoughts/commit/5db755c09ceb49aa089ee888e81fce18e793e2ae))
* **pipeline:** harden the confirmations hook; real FTS cross-check in the guard (T4 cleanup, [#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([67c051b](https://github.com/equationalapplications/curated-thoughts/commit/67c051b7980439d8bd653f3a1eb68c3e1633ef8e))
* **pipeline:** stated-ledger repopulation — rebuild at switch, confirmations on queue drain ([#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([bf364ef](https://github.com/equationalapplications/curated-thoughts/commit/bf364efd10499674795bf142688c666add8e27cb))
* **vault:** pin the reorder at open time, restore the align net, surface Run 1 failures (T3 r1, [#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([6c0d62d](https://github.com/equationalapplications/curated-thoughts/commit/6c0d62d50d96880957a5afbfbe722ed6f295da29))
* **vault:** write config before the post-sweep reopen — root-dependent steps see the NEW vault ([#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([d3019ee](https://github.com/equationalapplications/curated-thoughts/commit/d3019ee73e7e6664ad8452befb3ddafd37eba1bd))

### Performance Improvements

* **db:** engine9_missing reads PRAGMA table_info once per table ([#376](https://github.com/equationalapplications/curated-thoughts/issues/376)) ([5084945](https://github.com/equationalapplications/curated-thoughts/commit/50849454c6dc8cd52cafdf96ceb8e9091bb77e47))

## [3.16.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.15.0...v3.16.0) (2026-11-25)

### Features

* **engine9:** core-llm-wiki 8.0.2 -> 9.18.0 — verbatim DDL regen, two-block ddl_compat extractor, guard 9.18.0, V33 engine-mirror step ([15ba8ae](https://github.com/equationalapplications/curated-thoughts/commit/15ba8ae90e8c9a759801f812edb802b4d20b14f2))

### Bug Fixes

* **ddl_compat:** extract every execAsync block inside setupDatabase ([1f5b26f](https://github.com/equationalapplications/curated-thoughts/commit/1f5b26fc5c59f93b37963836b1007c53dd8cff55))
* **engine9:** fold CodeRabbit round on d75ca75b — both MINORs ([cadb97e](https://github.com/equationalapplications/curated-thoughts/commit/cadb97ea45f23a96d6214867a4c1058cba13751d))
* **engine9:** fold haiku-r1 — COMMIT routes through the rollback path; removals-only boundary is token-exact ([827a4b2](https://github.com/equationalapplications/curated-thoughts/commit/827a4b2d2a4e32a1f9c4039beb1907689084663e))
* **engine9:** fold haiku-r3 — removals-only scan covers BOTH vector columns ([1749f91](https://github.com/equationalapplications/curated-thoughts/commit/1749f917319b21cf66cf665986ab44efb307abf2))
* **engine9:** fold T10 gate findings — writer-inventory removals-only exemption + parity-test type aliases ([86b66eb](https://github.com/equationalapplications/curated-thoughts/commit/86b66eb5ee11504ede96fca9520d1295ac580579))
* **engine9:** fold T4 round 2 (Fable delta) — 1 MAJOR + 6 MINOR + nits ([06a8c83](https://github.com/equationalapplications/curated-thoughts/commit/06a8c83020bd73d0f682cb71bed86debb523485c))
* **engine9:** load node:sqlite via process.getBuiltinModule in the TS setup proof ([d75ca75](https://github.com/equationalapplications/curated-thoughts/commit/d75ca75b19572baafc946e375579de7a7e2718c1))

## [3.15.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.14.2...v3.15.0) (2026-11-25)

### Features

* **entity-gate:** EA_SEED_TYPES 20-slug re-pin + aliases + epoch (plan T3) ([8816534](https://github.com/equationalapplications/curated-thoughts/commit/881653415927c4cb519d514a382bb0e7cb840787))
* **migrations:** sso9 manifest MERGE refresh (plan T4) ([390dde9](https://github.com/equationalapplications/curated-thoughts/commit/390dde937aedaf9659e7063bc03371e00cae0887))
* **migrations:** sso9 re-type + edge dispositions (plan T5) ([c772171](https://github.com/equationalapplications/curated-thoughts/commit/c772171d8d0307fb6663acff5af9656435965f22))
* **ontology:** sso 9.18.0 pin + 9.x contract tests + copy (plan T1+T2) ([9e3bca1](https://github.com/equationalapplications/curated-thoughts/commit/9e3bca1ae7ec59506f6c8f492fab7e58f5ae3e6b))

### Bug Fixes

* **migrations:** allowlist connection.rs base-table reads for the sso9 migrations (R2.7.5) ([848bd46](https://github.com/equationalapplications/curated-thoughts/commit/848bd462494643b9617f0500f9b55db9b8492fde))
* **migrations:** fold impl-review findings 1+7 — statement-target remap removed; kept_declared_about bucket ([b85c9d2](https://github.com/equationalapplications/curated-thoughts/commit/b85c9d240950701eae4806cbba13c28f95c32a8f))
* **sso9:** edge_writer_gate fixture baseline 7 -> 8 (slx2 trailing-space fixture) ([62632da](https://github.com/equationalapplications/curated-thoughts/commit/62632da66b7478dff6619bfb6c25a20525a9c303))
* **sso9:** fold CodeRabbit round on fa887299 — 5 findings (4 folded, 1 doc-only) ([677e190](https://github.com/equationalapplications/curated-thoughts/commit/677e19083856661006ca8f968e91a9fc09020245))
* **sso9:** fold CodeRabbit round-4 + T1.5 rung-2 findings — ungated keep, verbatim resolver, abort on unreadable manifests, backup prune ([b141e47](https://github.com/equationalapplications/curated-thoughts/commit/b141e476a8de595942a979316d3cf9f2c5aa9986))
* **sso9:** fold fresh-round t93k+t93c — malformed owner rows fall through like the gate; NULL-endpoint drops counted separately ([acc5901](https://github.com/equationalapplications/curated-thoughts/commit/acc59017a20f05ef86d75ca09118710fc7b364e7))
* **sso9:** fold T1.5 rung-1 nits 1+3, dismiss 2+4 with receipts; archive round-3 dispositions ([70ad5e7](https://github.com/equationalapplications/curated-thoughts/commit/70ad5e71b1e3c750859040cda7d8a72f75647623))
* **sso9:** fold T1.5 rung-3 BLOCKER — the about arm consults the applicable manifest too ([c772a0f](https://github.com/equationalapplications/curated-thoughts/commit/c772a0fa11cf993b63d5f8f954ce02bc12218710))
* **sso9:** fold T3 MAJOR — parent-aware declared-shape matching; record pending rulings ([5e1c61f](https://github.com/equationalapplications/curated-thoughts/commit/5e1c61f4c730a681337f011d5ac1c0db29fe9fd7))
* **sso9:** impl-review round 3 — per-row backup verification, inherited manifests, reservation bail ([16bde2d](https://github.com/equationalapplications/curated-thoughts/commit/16bde2d090d66313c660f9150bf778c331d475ff))
* **sso9:** impl-review round-2 — fold all 8 CodeRabbit findings + fix both red CI jobs ([2294df0](https://github.com/equationalapplications/curated-thoughts/commit/2294df049e88cf9ddad58e92e89a274d7ae074f6))
* **sso9:** owner ruling — NULL-endpoint parent edges are KEPT (spec errata E5-E7) ([fa88729](https://github.com/equationalapplications/curated-thoughts/commit/fa8872994146043d26eaf05573f0700c49eaa6e2))

## [3.14.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.14.1...v3.14.2) (2026-11-24)

### Bug Fixes

* **areas:** report §6.6 all-drop synthesis as failure; vet deposit path before existence probe ([7cb4f15](https://github.com/equationalapplications/curated-thoughts/commit/7cb4f155808da78f4f0d55df07396e415dcefbc4)), closes [#367](https://github.com/equationalapplications/curated-thoughts/issues/367) [#352](https://github.com/equationalapplications/curated-thoughts/issues/352) [#298](https://github.com/equationalapplications/curated-thoughts/issues/298) [#367](https://github.com/equationalapplications/curated-thoughts/issues/367)
* **synthesis:** mixed §6.6+§6.5 drops fail instead of sealing the watermark (CodeRabbit [#368](https://github.com/equationalapplications/curated-thoughts/issues/368)) ([d34aa14](https://github.com/equationalapplications/curated-thoughts/commit/d34aa1409b9f1af7f3b0fe610b12dd630bad2eb2))

## [3.14.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.14.0...v3.14.1) (2026-11-24)

### Bug Fixes

* **ci:** assert notarytool verdict is Accepted — submit --wait exits 0 on Invalid (CodeRabbit [#337](https://github.com/equationalapplications/curated-thoughts/issues/337)) ([ec23cdd](https://github.com/equationalapplications/curated-thoughts/commit/ec23cdd911f07e7763594766ff2adaaa9fef61cf))
* **ci:** draft-then-publish release gate, full verify coverage, scoped keychain ACL, key cleanup ([dafffc0](https://github.com/equationalapplications/curated-thoughts/commit/dafffc0627040887c2ef602bacc97767467bfd3c))
* **ci:** high rung — codesign -dvv so Authority= greps match; draft-publish runbook note ([c078749](https://github.com/equationalapplications/curated-thoughts/commit/c078749be5a6980358e6cc1f490e84366de319d4))
* **ci:** high-rung blockers — ct stapler always-fail, draft gate now covers the semantic-release path ([13786b6](https://github.com/equationalapplications/curated-thoughts/commit/13786b6d734d0d6efc86bf351ca62272b692bccd))
* **ci:** review rung-low fixes — full-secret gates, env-passed vars, pinned signing CLI, pipefail-safe verify ([f136e72](https://github.com/equationalapplications/curated-thoughts/commit/f136e72cb3326a8fa85542de789c07120fedb65c))
* **ci:** single-draft gate — create/reuse the release draft once before the matrix so concurrent tauri-action legs cannot race separate drafts on human-pushed tags (CodeRabbit [#337](https://github.com/equationalapplications/curated-thoughts/issues/337) build.yml:375) ([403eea6](https://github.com/equationalapplications/curated-thoughts/commit/403eea6983b97d4072773fdc995406e437f7f2b9))
* **ci:** sonnet-high — package Windows zip AFTER signing; dmg is signed-never-stapled ([b1a427a](https://github.com/equationalapplications/curated-thoughts/commit/b1a427ab7c256098044f47db7a4e883d432ce4a3))
* **ci:** verify packaged app exe inside MSI/NSIS installers — tauri restores unsigned binary into target/release (CodeRabbit [#337](https://github.com/equationalapplications/curated-thoughts/issues/337) :422) ([84b2c67](https://github.com/equationalapplications/curated-thoughts/commit/84b2c6720be6b71481a8d02f574a402de1f5bb64))
* **ci:** xhigh rung — GH_REPO/GH_TOKEN in publish-release, notarytool diag on hard fail, doc accuracy ([e5a31d2](https://github.com/equationalapplications/curated-thoughts/commit/e5a31d209f0e6af334e3697c4dc8ede56b6b4d26))
* **ci:** xhigh rung — secret-scope split, draft-lookup verified upstream, verify-step asserts ([ad45d79](https://github.com/equationalapplications/curated-thoughts/commit/ad45d7990cbfa01370eeb8e5a0de5fb03cd8152d))

## [3.14.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.13.1...v3.14.0) (2026-11-24)

### Features

* **cli:** ct wisdom areas rename via outbox with merge-group expansion ([9636961](https://github.com/equationalapplications/curated-thoughts/commit/9636961c625a66212c3b42d10bf34821177b90f9))
* **cli:** ct wisdom match --path= SCOPED wiring ([1c1ed34](https://github.com/equationalapplications/curated-thoughts/commit/1c1ed34cb9cce38bad7523ffebf69045eabb8d82))
* **config:** shared hub resolver (longest-prefix, redirect+live, glob match) ([bb0fa60](https://github.com/equationalapplications/curated-thoughts/commit/bb0fa604190c31013645639b6bd4fb53a73f8054))
* **config:** wisdom.areas_paths + org_entity_id (WisdomConfig) ([26e0bdb](https://github.com/equationalapplications/curated-thoughts/commit/26e0bdb5294684ecaf8121b0f4f683429a04da32))
* **db:** V30 adds llm_wiki_entries.area; INSERT binds it ([c781601](https://github.com/equationalapplications/curated-thoughts/commit/c781601d4f967484c49bff1aaaaeaba7d3fd784b))
* **deposit:** repo_path carrier — deposit-time hub resolution, hub: render, reply contract ([712eee6](https://github.com/equationalapplications/curated-thoughts/commit/712eee6f681efd4dce954f37efe5c9b597a643d0))
* **librarian:** areas write path — hub read, force-include, per-hub clause, LlmFact.area, drops ([add3c87](https://github.com/equationalapplications/curated-thoughts/commit/add3c87b73320c64ef9a95c64830acd1268fc3b0))
* **match:** band_predicate_where three-arm SCOPED predicate; WisdomItem band/area ([561405f](https://github.com/equationalapplications/curated-thoughts/commit/561405fa0027453f254a90000c464181e99f1dfb))
* **outbox:** area rides wiki_fact payloads; schema guard + bundle summary line ([792218d](https://github.com/equationalapplications/curated-thoughts/commit/792218d5e961c7202146442a17757c1972f9ace9))

### Bug Fixes

* **areas:** contain deposit-status path; liveness includes soft-delete ([0a2a60d](https://github.com/equationalapplications/curated-thoughts/commit/0a2a60d5f5809f5d5e29791e86e40a52426508b7))
* **areas:** key the §6.7 NULL-stamp exemption on configuration, not loaded vocabulary ([d9bd511](https://github.com/equationalapplications/curated-thoughts/commit/d9bd51114170439b013293ad95b1547fc345db80))
* **areas:** refuse areas rename when old == new ([4f02d9f](https://github.com/equationalapplications/curated-thoughts/commit/4f02d9fa91d5afd8a487c32c3d103ed1ef315aad))
* **cli:** load-side diagnostics printed loudly; duplicate-dir drop spawn test; minors folded ([9df97d4](https://github.com/equationalapplications/curated-thoughts/commit/9df97d4756e3bece7cfeb2ee31403280f5eebc28))
* **config:** clippy never_loop + derivable_impls; refuse relative areas paths at load ([8392d6b](https://github.com/equationalapplications/curated-thoughts/commit/8392d6b817ce7e9e0e7c4fd086048243774730f5))
* **config:** gauntlet task-11 fixes 1-3 — empty area name rejection, WisdomConfig map serializer round-trip, canonicalize_lenient remainder .. normalization ([c19fa87](https://github.com/equationalapplications/curated-thoughts/commit/c19fa87b59870134b3bf002964d8a30e41442330))
* **db,deposit:** coderabbit round-1 threads — true BEGIN IMMEDIATE rename tx ([4c51794](https://github.com/equationalapplications/curated-thoughts/commit/4c517948eb2682f443eab450d84c3dd363e5e2fa))
* **db:** gauntlet task-11 fixes 4-5 — BEGIN IMMEDIATE before rename capture, skew-safe updated_at ordering token ([89b343d](https://github.com/equationalapplications/curated-thoughts/commit/89b343d8096cb00dff3a67cb465e9bd605ae2e3b))
* **deposit:** review round 1 - empty-path refusal, read-only status, non-vacuous no-area pin, hub-value guard ([20f9eb7](https://github.com/equationalapplications/curated-thoughts/commit/20f9eb753b65866f605ce1ee85a87c38631b5569))
* **librarian:** review round 1 - unconfigured NULL-stamp, both-endpoint 6.5 drop, E2E hub-read fence, lenient-loader diagnostics; minors folded ([d3031de](https://github.com/equationalapplications/curated-thoughts/commit/d3031de31ff531aabd88a44e546fd1cdcc9c8531))
* **librarian:** surface the silent completer-build failure in llm_generation_configured ([cd48ec1](https://github.com/equationalapplications/curated-thoughts/commit/cd48ec16d6a318fac861a2118f4a4d6ec5a4e626))
* **match:** pre-V30 SCOPED degrades whole-repo; band invariants pinned ([9260559](https://github.com/equationalapplications/curated-thoughts/commit/926055978a6557beb63aa4a6c80e3653a3959839))
* **outbox:** review round 1 - summary after commit, restore carry pin, warnings channel, presence pins ([8d95180](https://github.com/equationalapplications/curated-thoughts/commit/8d95180bda7550b3f0a64d0de7ceded9c8d7411a))
* **rename:** review round 1 - update bound to captured ids w/ count check; minors folded ([51f4a7b](https://github.com/equationalapplications/curated-thoughts/commit/51f4a7b9402f1135bff9b43d879b5a4387759690))
* **resolver:** symlink tie + ScopedResolution three-way + loud areas-file errors ([647d0c2](https://github.com/equationalapplications/curated-thoughts/commit/647d0c2f98da02e328bf5b19f99891b7de66b7c9))
* **test,okf:** gauntlet task-11 fixes 6-7 — shared ENV_LOCK in counter tests, renders_as_string_scalar quote/whitespace guard ([4b91dba](https://github.com/equationalapplications/curated-thoughts/commit/4b91dba340cdf2e204e3b418e2807a06251342d8))
* **test:** coderabbit round-2 follow-ups - stricter miss classification, column-aware preview guard, serde_json fixture ([ae8d7e5](https://github.com/equationalapplications/curated-thoughts/commit/ae8d7e5169da359ad84bf66aecbdc98aa3762674))
* **test:** guard $HOME reads/writes with a module-local lock in cmds tests ([c68ee3c](https://github.com/equationalapplications/curated-thoughts/commit/c68ee3cd8d092958458d003b0650bbe34f0de0e0)), closes [#352](https://github.com/equationalapplications/curated-thoughts/issues/352)
* **test:** hermetic brain-dir pin + librarian env lock in generate_summary skip test ([7c936bf](https://github.com/equationalapplications/curated-thoughts/commit/7c936bff2e4b03276f31ec491dbbd8937dd90b02))
* **test:** scope CURATED_EMBED_COUNT_FILE to the pipeline stub guard ([224d8f7](https://github.com/equationalapplications/curated-thoughts/commit/224d8f7d70855760a4c73fafb965a7ec09850b5a))
* **test:** wisdom_gate_bench passes the Task-4 BandBindings arg (None = UNSCOPED frozen replay) ([4d23d9e](https://github.com/equationalapplications/curated-thoughts/commit/4d23d9ea78dbabf076d64f93c0d3e6ccc598dcd3))
* **tools:** gauntlet task-11 fix 8 — rename dry-run skips migrate (read-only preview, actionable stale-schema bail); declines 9-10 recorded (deferred note + model-miss vs drop distinction in measurement helper) ([02c2ef8](https://github.com/equationalapplications/curated-thoughts/commit/02c2ef82adf80fa340d274754d7530879a8f77a5))

## [3.13.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.13.0...v3.13.1) (2026-11-19)

### Bug Fixes

* abort backup when stale temp-entry unlink fails (CodeRabbit fold) ([5ee1e5f](https://github.com/equationalapplications/curated-thoughts/commit/5ee1e5f7e82154d01fe8e2ce0f87f8d08d2745cc))
* atomic brain.db.bak backup + strict-mode External completer gate ([8176dce](https://github.com/equationalapplications/curated-thoughts/commit/8176dceabfe5594972d6f499acbe8579fdb8e302)), closes [#360](https://github.com/equationalapplications/curated-thoughts/issues/360) [#360](https://github.com/equationalapplications/curated-thoughts/issues/360)
* fsync snapshot before install rename; drop stale PR citation in test doc ([f0d3cdf](https://github.com/equationalapplications/curated-thoughts/commit/f0d3cdf6dbcec01cdd1c6f89fb04313e95ed930c)), closes [#361](https://github.com/equationalapplications/curated-thoughts/issues/361)
* **test,docs:** T4 Fable nitpick folds — sweep robustness, rename proof, docs ([f40d5f0](https://github.com/equationalapplications/curated-thoughts/commit/f40d5f02dad0c8342083876ac4b08353ffda1d9e)), closes [#363](https://github.com/equationalapplications/curated-thoughts/issues/363)
* **test:** expect_err per clippy (err_expect, -D warnings) ([7d823c3](https://github.com/equationalapplications/curated-thoughts/commit/7d823c3a262efebea97970ad1de53f52bf1486a0))
* **test:** grant Connected privacy in folder_rules External-provider tests ([cdec0ea](https://github.com/equationalapplications/curated-thoughts/commit/cdec0ead4b380ed989d4a42052c312e2bb2b9f71))
* **test:** grant Connected privacy in librarian_evidence_e2e External test ([cc53b64](https://github.com/equationalapplications/curated-thoughts/commit/cc53b6431e01959e9e5caf81a2bcd1f1c9f1676b))
* unlink stale tmp entry before backup; branch-specific rename-arm assertion ([39161e9](https://github.com/equationalapplications/curated-thoughts/commit/39161e9d2c01e998fed132699efa85d290866fa7)), closes [#361](https://github.com/equationalapplications/curated-thoughts/issues/361)
* use expect_err per clippy (CI rust-ubuntu Clippy step, -D warnings) ([8694163](https://github.com/equationalapplications/curated-thoughts/commit/8694163123856ee17c3ec6bfb1f38870c51371a2))
* write-access fsync handles + snapshot sidecar sweep (T3 Opus fold) ([8e79e2a](https://github.com/equationalapplications/curated-thoughts/commit/8e79e2a38a4dbf09b1de7487e08e60f93a55b6ed)), closes [#362](https://github.com/equationalapplications/curated-thoughts/issues/362)

## [3.13.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.12.0...v3.13.0) (2026-11-14)

### Features

* **config:** ct_folder_age_days scalar function + register_ct_functions (issue [#347](https://github.com/equationalapplications/curated-thoughts/issues/347)) ([89f98b6](https://github.com/equationalapplications/curated-thoughts/commit/89f98b681c60d37a3ac6a4f1ce68d22098273ab4))
* **config:** ingest.folder_ages — per-folder chunk age-out (issue [#347](https://github.com/equationalapplications/curated-thoughts/issues/347)) ([b18b1be](https://github.com/equationalapplications/curated-thoughts/commit/b18b1be14dacf169fc91976e064f78c6103fae67))
* **search:** age-out predicate in the shared chunk-search SQL (issue [#347](https://github.com/equationalapplications/curated-thoughts/issues/347)) ([83c21bb](https://github.com/equationalapplications/curated-thoughts/commit/83c21bb1890acfa7f8508b2e749494291839d660))
* **search:** register the age predicate at every filtered consumer + completeness test (issue [#347](https://github.com/equationalapplications/curated-thoughts/issues/347)) ([d6f241d](https://github.com/equationalapplications/curated-thoughts/commit/d6f241de253524f368635f7007af25184468007a))

### Bug Fixes

* **config:** raw_ingest preservation marker on folder_ages salvage drops; record benchmark-pending for the step-4 battery (CodeRabbit [#350](https://github.com/equationalapplications/curated-thoughts/issues/350)) ([6a67a7b](https://github.com/equationalapplications/curated-thoughts/commit/6a67a7b5a14b89b4ee73634525b78d4db75077fc))
* **config:** try configured and canonical vault-root prefixes in ct_folder_age_days (CodeRabbit [#350](https://github.com/equationalapplications/curated-thoughts/issues/350)) ([4e1cf13](https://github.com/equationalapplications/curated-thoughts/commit/4e1cf13d68cdaf9d18bd88a123bf237bf9daa88a))

## [3.12.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.7...v3.12.0) (2026-11-14)

### Features

* **calibrate:** accept mixed-provenance positives for the [#344](https://github.com/equationalapplications/curated-thoughts/issues/344) floor re-tune ([5fdef5f](https://github.com/equationalapplications/curated-thoughts/commit/5fdef5f36b7f64af920455dd404d13d60b316b4a))
* **config:** confirmations.enabled turns the whole confirmation surface off (issue [#344](https://github.com/equationalapplications/curated-thoughts/issues/344)) ([db45e6f](https://github.com/equationalapplications/curated-thoughts/commit/db45e6fc0897848a96e8e3ea66bf3c85af0b2de2))
* **wisdom:** re-derive the :activity floor from a mixed-provenance pool (issue [#344](https://github.com/equationalapplications/curated-thoughts/issues/344)) ([ba132ed](https://github.com/equationalapplications/curated-thoughts/commit/ba132ed51a4eb67e7118daf879ebe83c6f82a77d))
* **wisdom:** remove the activity delivery aperture (issue [#344](https://github.com/equationalapplications/curated-thoughts/issues/344)) ([9455394](https://github.com/equationalapplications/curated-thoughts/commit/945539443afb85edab063dc2900b4ada80a5628c))
* **wisdom:** surface unverified matches from ct wisdom match (issue [#344](https://github.com/equationalapplications/curated-thoughts/issues/344) OQ1) ([cced688](https://github.com/equationalapplications/curated-thoughts/commit/cced688817b4612e66ab2240bce59aae357aaaeb))

### Bug Fixes

* **calibrate:** eligibility-true probe sampling, unified build ids, floor re-check (CodeRabbit [#349](https://github.com/equationalapplications/curated-thoughts/issues/349)) ([0ac536c](https://github.com/equationalapplications/curated-thoughts/commit/0ac536cecc3ffe74e73fef6caff8861b0386c7be))
* **calibrate:** embedding/scheme eligibility in probe sampling — grid + floor re-check (CodeRabbit [#349](https://github.com/equationalapplications/curated-thoughts/issues/349)) ([0127d99](https://github.com/equationalapplications/curated-thoughts/commit/0127d993672ee9a56d153b52cd3c02324d7c7f83))
* **config:** persist confirmations in BrainConfig::write + serde-built test fixture (CodeRabbit [#349](https://github.com/equationalapplications/curated-thoughts/issues/349)) ([1fada58](https://github.com/equationalapplications/curated-thoughts/commit/1fada58c7d4702c0f4e957cbdf1f65950a1c5fd6))
* **wisdom:** guard pre-selection corrections behind has_superseded_by — pre-V24 safe (CodeRabbit [#349](https://github.com/equationalapplications/curated-thoughts/issues/349)) ([dd5bedf](https://github.com/equationalapplications/curated-thoughts/commit/dd5bedf5dd92f43555a686428ff836fb1bad492a))
* **wisdom:** resolve correction heads before activity selection — no double delivery (CodeRabbit [#349](https://github.com/equationalapplications/curated-thoughts/issues/349)) ([2c28790](https://github.com/equationalapplications/curated-thoughts/commit/2c287902af28987e5acee8762cd2a38714093188))

## [3.11.7](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.6...v3.11.7) (2026-11-11)

### Bug Fixes

* **evidence:** adjudication hold column — truthful unanchored flag, no destructive path for held rows ([5b1460e](https://github.com/equationalapplications/curated-thoughts/commit/5b1460e12f464d689f02ff78d7775d1619739c2f)), closes [#336](https://github.com/equationalapplications/curated-thoughts/issues/336)
* **evidence:** CodeRabbit threads 4539690136/4539690125 — hold blocks the heal independently of the flag; spec prune window corrected ([92b47ac](https://github.com/equationalapplications/curated-thoughts/commit/92b47acfefba6584f97d2717c438d96280487427))
* **evidence:** CodeRabbit/Gemini punch list — grounding check under the lock, queue completeness, help-text truth ([3de22c4](https://github.com/equationalapplications/curated-thoughts/commit/3de22c476723a6abf9209788507743920ed28ade))
* **evidence:** flag dispositions follow the adjudication class — ambiguous/drift rows stay out of regrade's purge ([130ef59](https://github.com/equationalapplications/curated-thoughts/commit/130ef5917c2f018ce8f5942f9cf057c842fc7c4d))
* **evidence:** normalized-prefix quote matching — repairs the reanchored=0-by-construction dry-run ([871d4ee](https://github.com/equationalapplications/curated-thoughts/commit/871d4ee792625929993959c17b0bd65aae43a482))
* **evidence:** PR [#336](https://github.com/equationalapplications/curated-thoughts/issues/336) ladder fixes — two-tier matching, uniqueness before drift, backup inside the tested unit ([520a3b7](https://github.com/equationalapplications/curated-thoughts/commit/520a3b7df1d6f035fc8d55ce7e4797bb100b7c1b))
* **evidence:** sonnet delta review — converged apply writes nothing, named adjudication queue ([9f6db7d](https://github.com/equationalapplications/curated-thoughts/commit/9f6db7da1bdac0248011eb12b19def9be1410e89))
* **evidence:** T4 delta review — lock-free steady-state V29, arm-split migrate-first, stamp placement ([16a6ef8](https://github.com/equationalapplications/curated-thoughts/commit/16a6ef8b1f605297be193050d734083760be2c9b))
* **evidence:** T4 delta-2 — arm-split migrate ordering, candidate hold accounting, V29 tests ([a3a1804](https://github.com/equationalapplications/curated-thoughts/commit/a3a1804a42222c8ae04a6dcafdf46a4b25c13a50))
* **evidence:** T4 delta-3 — counter coverage MAJOR, flag-counter candidate gap, helper extraction ([65ddfe2](https://github.com/equationalapplications/curated-thoughts/commit/65ddfe25295c7f0a058b684dab7cf6c2de6dcc03))
* **evidence:** T4 review — lock-guarded V29, exact race-skip rollback, migrate-first evidence CLIs ([5178211](https://github.com/equationalapplications/curated-thoughts/commit/5178211094697187c064141fc521ec0e2eb49ec8))
* **evidence:** Tier-3/4 review (Opus + Fable) — word-boundary tiers, regrade hand-off made concrete ([27c416e](https://github.com/equationalapplications/curated-thoughts/commit/27c416ee0871e2e8bc1075da92c218ce84af6a03))

## [3.11.6](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.5...v3.11.6) (2026-11-11)

### Dependencies

* **deps:** pin minimatch vulnerable range to 11.0.2 (dependabot alert [#129](https://github.com/equationalapplications/curated-thoughts/issues/129)) ([ba44a32](https://github.com/equationalapplications/curated-thoughts/commit/ba44a32febcc9c48817fa2931d42ce5324400ae5))

## [3.11.5](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.4...v3.11.5) (2026-11-10)

### Dependencies

* **deps:** adopt [@equationalapplications](https://github.com/equationalapplications) llm-wiki 8.0.2 (behavior-preserving pins) ([4bf9443](https://github.com/equationalapplications/curated-thoughts/commit/4bf94432c739bde2b997266e7902bec458e22021)), closes [#252-era](https://github.com/equationalapplications/curated-thoughts/issues/252-era)

## [3.11.4](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.3...v3.11.4) (2026-11-10)

### Bug Fixes

* **deps:** align @tauri-apps/api with the tauri 2.12 crate ([#333](https://github.com/equationalapplications/curated-thoughts/issues/333)) ([f355c9a](https://github.com/equationalapplications/curated-thoughts/commit/f355c9a7527a8d76ff699c934518b3bd87bbb8a4)), closes [#319](https://github.com/equationalapplications/curated-thoughts/issues/319) [#301](https://github.com/equationalapplications/curated-thoughts/issues/301)
* **deps:** align tauri plugin npm pins with their crate minors ([#333](https://github.com/equationalapplications/curated-thoughts/issues/333) review) ([40cf841](https://github.com/equationalapplications/curated-thoughts/commit/40cf8418f0cc135a3471b6a8938c83363b5fc440)), closes [#334](https://github.com/equationalapplications/curated-thoughts/issues/334)

## [3.11.3](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.2...v3.11.3) (2026-11-10)

### Bug Fixes

* **wisdom:** probe both key forms so legacy relative-keyed deposits stay visible ([#325](https://github.com/equationalapplications/curated-thoughts/issues/325) review) ([29775e7](https://github.com/equationalapplications/curated-thoughts/commit/29775e7f1fc38a88b96e8df717c8e41daf4ab94a))
* **wisdom:** status probes use the canonical deposit key; failed outranks chunked ([#325](https://github.com/equationalapplications/curated-thoughts/issues/325)) ([e5601b5](https://github.com/equationalapplications/curated-thoughts/commit/e5601b598c05082a0a72499891f094160053d059))

## [3.11.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.1...v3.11.2) (2026-11-09)

### Bug Fixes

* **deps:** adapt to tree-sitter 0.27 and hold cc past the age gate ([95ac496](https://github.com/equationalapplications/curated-thoughts/commit/95ac496231b79f6eda70b14eeb35dd271c3364fb))
* **librarian:** keep vanished sources benign and name HTTP status ([#298](https://github.com/equationalapplications/curated-thoughts/issues/298)) ([6b69064](https://github.com/equationalapplications/curated-thoughts/commit/6b690642a2f4d9df21e1937e35ad464a43e56988))
* **librarian:** synthesis failures carry typed SynthesisFailure ([#298](https://github.com/equationalapplications/curated-thoughts/issues/298)) ([66ff273](https://github.com/equationalapplications/curated-thoughts/commit/66ff273d2621b84af4a1478d2b0e4d3c1d53e319)), closes [#299](https://github.com/equationalapplications/curated-thoughts/issues/299)
* **pipeline:** SynthesisFailure skips errors.log re-journal ([#298](https://github.com/equationalapplications/curated-thoughts/issues/298)) ([4915d0d](https://github.com/equationalapplications/curated-thoughts/commit/4915d0d07600d4e2e46becd025f87d070722dffb))

## [3.11.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.11.0...v3.11.1) (2026-11-09)

### Bug Fixes

* **deps:** re-pin Cargo.lock against main; dirs-only resolution ([94b78ae](https://github.com/equationalapplications/curated-thoughts/commit/94b78ae4c87730dd6cd98402cfc118ad8b4abce5)), closes [post-#319](https://github.com/equationalapplications/post-/issues/319) [pre-#319](https://github.com/equationalapplications/pre-/issues/319)

## [3.11.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.7...v3.11.0) (2026-11-09)

### Features

* **brand:** ct-c-v6 web favicons + regenerated Tauri icon set ([720f84a](https://github.com/equationalapplications/curated-thoughts/commit/720f84aea2f19240b69534f1cd3e3c01e97f9ab0))

## [3.10.7](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.6...v3.10.7) (2026-10-30)

### Dependencies

* **deps:** bump undici overrides to 6.29.1/7.30.1/8.12.2 (alerts [#107](https://github.com/equationalapplications/curated-thoughts/issues/107)-[#109](https://github.com/equationalapplications/curated-thoughts/issues/109), [#116](https://github.com/equationalapplications/curated-thoughts/issues/116)-[#126](https://github.com/equationalapplications/curated-thoughts/issues/126)) ([9a90eb5](https://github.com/equationalapplications/curated-thoughts/commit/9a90eb51f0a7231123e194910a25f3a1573d7f19))

## [3.10.6](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.5...v3.10.6) (2026-10-30)

### Dependencies

* **deps:** bump rustls to 0.23.46 (alerts [#84](https://github.com/equationalapplications/curated-thoughts/issues/84), [#110](https://github.com/equationalapplications/curated-thoughts/issues/110), [#111](https://github.com/equationalapplications/curated-thoughts/issues/111), [#112](https://github.com/equationalapplications/curated-thoughts/issues/112)) ([d42facb](https://github.com/equationalapplications/curated-thoughts/commit/d42facb4599e4bba6ccebf0e3ac157531eb56758))

## [3.10.5](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.4...v3.10.5) (2026-10-30)

### Dependencies

* **deps:** bump handlebars to 4.7.10 (GHSA-8r5x-fm3f-whwj, GHSA-p8wg-vrv2-v86f) ([917e577](https://github.com/equationalapplications/curated-thoughts/commit/917e57798e020cc7adc1a8ee3ef1ebf0c085c278))

## [3.10.4](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.3...v3.10.4) (2026-10-29)

### Bug Fixes

* **ci:** merge duplicate npm ignore keys; scope [@tauri-apps](https://github.com/tauri-apps) ignore to major+minor ([683510b](https://github.com/equationalapplications/curated-thoughts/commit/683510bbb50a55ee1d100087d61a7c5228d3c1c4))
* **deps:** re-pin [@tauri-apps](https://github.com/tauri-apps) npm minors to the crate-aligned set that builds ([c6d5d94](https://github.com/equationalapplications/curated-thoughts/commit/c6d5d949e7473caa042bcdf081b2ddf399bf1c09)), closes [#303](https://github.com/equationalapplications/curated-thoughts/issues/303) [#301](https://github.com/equationalapplications/curated-thoughts/issues/301)

## [3.10.3](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.2...v3.10.3) (2026-10-29)

### Bug Fixes

* **deps:** zip 8.6.0 -> 9.1.3, clears 2 critical parser-differential advisories ([d3bf13f](https://github.com/equationalapplications/curated-thoughts/commit/d3bf13fc25a567a4eb8144b47a3d8f8dd26c8af2))

## [3.10.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.1...v3.10.2) (2026-10-26)

### Bug Fixes

* **deps:** pin [@tauri-apps](https://github.com/tauri-apps) npm minors back to the crate-aligned set that built v3.10.0 ([1d0c6dd](https://github.com/equationalapplications/curated-thoughts/commit/1d0c6dda33fa9e2a1114b425d0acda1325095ed0)), closes [#289](https://github.com/equationalapplications/curated-thoughts/issues/289)

## [3.10.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.10.0...v3.10.1) (2026-10-26)

### Bug Fixes

* **db:** auto-approve refuses vanished-source proposals per D1 (Tier-1.5 rung 4, Kurt option A) ([859fcf4](https://github.com/equationalapplications/curated-thoughts/commit/859fcf4ec8a230c5ace01fe4c716721cddefec0e))
* **librarian:** evidence-source vanish continues to next bundle; dedupe test seams (Tier-1.5 rung 5) ([c84dbf2](https://github.com/equationalapplications/curated-thoughts/commit/c84dbf2e99cdb1dd4cc7b550c7584fe2760457cd))
* **librarian:** is_fk_violation matches the FK extended code (CodeRabbit) ([71a4309](https://github.com/equationalapplications/curated-thoughts/commit/71a43099cd56d2503348e8daa8b2124428ae46e9)), closes [issue-#299](https://github.com/equationalapplications/issue-/issues/299)
* **librarian:** rung-3 nits — skip line names leftover proposal; drop vacuous log assertion (Tier-1.5) ([4cf253c](https://github.com/equationalapplications/curated-thoughts/commit/4cf253c6133be706355bdf1f7511b157943e5645))
* **librarian:** skip line probes for a surviving proposal before claiming one (Tier-1.5 rung 4) ([f954fd7](https://github.com/equationalapplications/curated-thoughts/commit/f954fd7e2415a01a60f39f2dd2394ea6bc00be7a))
* **librarian:** skip-line probe requires status='pending' (CodeRabbit round 4) ([c3d514b](https://github.com/equationalapplications/curated-thoughts/commit/c3d514b080f107297f78efe13a51658ad0a42fbd))
* **librarian:** treat source-vanished synthesis as a benign skip ([#299](https://github.com/equationalapplications/curated-thoughts/issues/299)) ([ff634a6](https://github.com/equationalapplications/curated-thoughts/commit/ff634a646e9574aeb5d1e0efa9e7bd19c3183147))

## [3.10.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.9.0...v3.10.0) (2026-10-23)

### Features

* **app:** stated capture flow, queue ui, and verification modals ([a69b1e5](https://github.com/equationalapplications/curated-thoughts/commit/a69b1e5e1adaf211ba6cafae3f54a27db1c261e0))
* **db:** stated verification tables and app-written jsonl ledgers ([a0552ca](https://github.com/equationalapplications/curated-thoughts/commit/a0552ca4aa24bbe28abd58137d66d7dcf66b09cf))
* **deposit:** attribution frontmatter carrier with deposit-time index ([06811cf](https://github.com/equationalapplications/curated-thoughts/commit/06811cfef426bd55868f4d08caa989f238f404e0))
* **queue:** app-only confirm and deny with durable ledgers ([764fd4f](https://github.com/equationalapplications/curated-thoughts/commit/764fd4f115a0cdf628e4854e6bc05d3cb0e7af9b))
* **queue:** confirmation queue query and read-only mcp listing ([d25b102](https://github.com/equationalapplications/curated-thoughts/commit/d25b102cde33923372c21f133625affa76974967))
* **recall:** per-hit provenance labels and confidence ordinal ([d127d28](https://github.com/equationalapplications/curated-thoughts/commit/d127d282e962237c564c8a3399c93e08dc1d31d7))
* **recall:** unverified-match prompt drop emitter ([5b86126](https://github.com/equationalapplications/curated-thoughts/commit/5b86126ec2b19a9bc3111cc1a31bd3ceb3c09e90))
* **wisdom:** human-tier stamps require the desktop surface ([73212ab](https://github.com/equationalapplications/curated-thoughts/commit/73212aba5832b50e73025487905074de637a0d47))
* **wisdom:** widen activity aperture to user_confirmed and add attested-source arm ([a43d833](https://github.com/equationalapplications/curated-thoughts/commit/a43d833e1326adfba64e230e1ce92d4cf3ed8425))

### Bug Fixes

* **db:** CodeRabbit round-2 Rust-side adjudication — 3 REAL fixes, 1 FP pinned ([753b8b9](https://github.com/equationalapplications/curated-thoughts/commit/753b8b91e4ec531f7659ab78b7ae1bfb66f2b646))
* **db:** wire §8 rebuild convergence — rederive derived state once per brain ([54082f7](https://github.com/equationalapplications/curated-thoughts/commit/54082f70697a3d96701200e4ee3975605f043d47))
* **ledger:** length-prefixed confirmation content hash + spec rev 4.2 amendment (CR-2) ([98768f9](https://github.com/equationalapplications/curated-thoughts/commit/98768f9aaafe2a088d6cd8cb5c464a6c63798a12))
* **prompt_drop:** drain degrades non-object lines; ledger appends in one write ([bad9bab](https://github.com/equationalapplications/curated-thoughts/commit/bad9babe2587393fd0844ce2222f2f672a394c8d))
* **prompt_drop:** emitter append in one write; unglue wisdom.rs doc comment ([5c34352](https://github.com/equationalapplications/curated-thoughts/commit/5c34352a51e9d3244ed81a5df7cbb83aec778148))
* **provenance:** key stated_attestations + deposit_attribution in the watcher's virtual-absolute documents.path form (B1) ([0e6c66c](https://github.com/equationalapplications/curated-thoughts/commit/0e6c66c3d060963304895d001acce421e4b7876a)), closes [#204](https://github.com/equationalapplications/curated-thoughts/issues/204)
* **queue-ui:** CodeRabbit round-2 adjudication — 6 REAL findings ([8b07481](https://github.com/equationalapplications/curated-thoughts/commit/8b074816f3f68a18e7d71ff91bdf6aff435a02bb))
* **queue:** confirm retry gets the deny-side ledger-duplicate guard ([77dc9f7](https://github.com/equationalapplications/curated-thoughts/commit/77dc9f75c68550d3b0a0e3a201a25de26352dd5c))
* **queue:** contain and restore focus in UnverifiedPromptModal (a11y dialog pattern) ([f60668b](https://github.com/equationalapplications/curated-thoughts/commit/f60668b2f973427a01ea55860a169d06269d3fd3))
* **queue:** deny crash-retry completes the deny — supersedes Task-11 Info-1 ([e21d699](https://github.com/equationalapplications/curated-thoughts/commit/e21d699af2116144e58b88871b0ef246cb9c8f1b))
* **queue:** deterministic evidence pick shared by queue rows and denial key (D4) ([6ef6756](https://github.com/equationalapplications/curated-thoughts/commit/6ef6756ffb22cd810082f60e2a4f160d5daf370a)), closes [#294](https://github.com/equationalapplications/curated-thoughts/issues/294)
* **review:** attested-source instant-confirm arm skips edited decisions (CR-1) ([1ccee28](https://github.com/equationalapplications/curated-thoughts/commit/1ccee28a1e991cee38670f4af4aca0fb8106638c))
* **ui:** deny copy says hidden-from-queue; badge keeps last count on fetch error (D6a,D6b) ([9cf306a](https://github.com/equationalapplications/curated-thoughts/commit/9cf306a2cc2d6bd7bd7b5641c7bed02407bb973c))
* **wisdom:** by-hash confirmations stamp through the full helper (D1 v2) ([a0beba6](https://github.com/equationalapplications/curated-thoughts/commit/a0beba64467c799dd34612d66a833d720be9a75d))
* **wisdom:** canonical key form across capture, kick-ingest, and rebuild (B1 round 2) ([8635ad9](https://github.com/equationalapplications/curated-thoughts/commit/8635ad9a60e1c8c37d7ae41529d03075bf5abd8d)), closes [issue-#204](https://github.com/equationalapplications/issue-/issues/204)
* **wisdom:** stamp atomicity on the record path (D1 v2 review F1) ([16f4ace](https://github.com/equationalapplications/curated-thoughts/commit/16f4ace5fa986000c25398ee49f966d3ac6b9c54))

## [3.9.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.8.1...v3.9.0) (2026-10-19)

### Features

* **wisdom-gate:** register activity composite floor — restricted-cosine @ 0.65 (letter PASSED) ([03327ff](https://github.com/equationalapplications/curated-thoughts/commit/03327ff14e4380de5c833e623e6cfe603ad83a72)), closes [#282](https://github.com/equationalapplications/curated-thoughts/issues/282)

### Bug Fixes

* **review:** commit per-kind probe splits so expected.json pins are auditable (Tier-1.5 r3) ([fc46d4f](https://github.com/equationalapplications/curated-thoughts/commit/fc46d4f55208a682d9b0dfab7cedcab4e71bb9f2))
* **review:** correct activity freeze provenance hash + scope note (Tier-1.5 r1 findings 1,6) ([e2eaa9c](https://github.com/equationalapplications/curated-thoughts/commit/e2eaa9c371f52b4a89de5095fc6b6c78106e3d16))
* **review:** Tier-1.5 r2 findings — true floor-band ratios, full sweep evidence, sample caveats ([954eb12](https://github.com/equationalapplications/curated-thoughts/commit/954eb12024ee88e06c1e7a3ab6217caaff9a8a6a))

## [3.8.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.8.0...v3.8.1) (2026-10-18)

### Bug Fixes

* **deps:** revert [@tauri-apps](https://github.com/tauri-apps) npm minors to the crate-aligned set that built v3.6.0 ([7aaef71](https://github.com/equationalapplications/curated-thoughts/commit/7aaef71d10211667e2987eb369bbcd395828d196)), closes [#281](https://github.com/equationalapplications/curated-thoughts/issues/281)

## [3.8.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.7.0...v3.8.0) (2026-10-18)

### Features

* **wisdom:** activity query mode for the wisdom gate (issue [#282](https://github.com/equationalapplications/curated-thoughts/issues/282), spec rev-14) ([51d8d3a](https://github.com/equationalapplications/curated-thoughts/commit/51d8d3a5d5d247b152fc5c59cdbfbb9b5ca1a968))

### Bug Fixes

* **calibration:** CodeRabbit PR-288 — flip_plan letter recompute is metric-aware (recorded_letter); composite_floor_key derives :activity from query_kind (rev-8 m5 order); regression tests ([32dc457](https://github.com/equationalapplications/curated-thoughts/commit/32dc457850bc88211f461728a27e805815c5a630))
* **calibration:** one correction-head set for both arms, from the production resolver (find_corrections_public now pub) — CodeRabbit PR-288 minor ([fb37c72](https://github.com/equationalapplications/curated-thoughts/commit/fb37c7272f18b308f1a0f0195819089c0d472f09))
* **wisdom:** clippy nit (is_some_and) + harness test fixtures for the hit1/letter_metric/query_kind fields ([909e6e4](https://github.com/equationalapplications/curated-thoughts/commit/909e6e4c41b6cadc609e3e479a6f86319f380597))

## [3.7.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.6.0...v3.7.0) (2026-10-18)

### Features

* **wisdom-gate:** flip two-stage default — chunk-hop @ 0.65 (letter PASSED) ([4008632](https://github.com/equationalapplications/curated-thoughts/commit/400863236fc6abd8e44a9334f54f2792191aed52)), closes [#271](https://github.com/equationalapplications/curated-thoughts/issues/271) [#265](https://github.com/equationalapplications/curated-thoughts/issues/265) [#265](https://github.com/equationalapplications/curated-thoughts/issues/265)

### Bug Fixes

* **clippy:** iter_cloned_collect → to_vec in the harness paste simulation ([6c32fba](https://github.com/equationalapplications/curated-thoughts/commit/6c32fba307bff939213d145aaccbdda094e52ebf))

## [3.6.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.5.1...v3.6.0) (2026-10-17)

### Features

* **calibration:** grid picker with pinned tie-break + letter-gated flip-to-default ([37af849](https://github.com/equationalapplications/curated-thoughts/commit/37af849ac26308a11b0fab082e55e215e1f39317))
* **calibration:** paired live two-stage vs single-stage driver with acceptance-letter verdict + artifact ([14669e3](https://github.com/equationalapplications/curated-thoughts/commit/14669e3f528c8419a91b1cabd750f97bd63430d2))
* **chunker:** CHUNKER_FINGERPRINT constant for the funnel stamp ([7011c08](https://github.com/equationalapplications/curated-thoughts/commit/7011c08d63e19e0fc192a18e8fe84d205ff8d3a7))
* **cli:** ct reindex repair-embed-key --stale (DB-only per-doc repair under one IMMEDIATE txn) ([8e64eec](https://github.com/equationalapplications/curated-thoughts/commit/8e64eec7c6b67ce33bdb382fec36314496c015ee))
* **cli:** ct reindex verify-scratch — chunker-only stamp, sampled embed_key backfill, guarded live writes ([feb4a31](https://github.com/equationalapplications/curated-thoughts/commit/feb4a311e61ae8d454fb821e71ef4496c4789a3e))
* **cli:** ct wisdom match --two-stage — labels, seven-field audit line, embed-skip, coverage-first ordering ([dbb854f](https://github.com/equationalapplications/curated-thoughts/commit/dbb854f9a2ada8b9e0af8fcb72dbcf9b70ade67d)), closes [1/#2](https://github.com/1/curated-thoughts/issues/2) [4/#5](https://github.com/4/curated-thoughts/issues/5)
* **db:** cross-process bulk-deletion breaker (shared budget, |doomed|>=L rule, ct heal --reset-breaker/--allow-bulk) ([f07eaaf](https://github.com/equationalapplications/curated-thoughts/commit/f07eaaffb12216c52373c0052231a9e30714e0d4))
* **db:** librarian_evidence_seen fresh-brain marker (AFTER INSERT trigger + one-shot migration backfill) ([2bedb35](https://github.com/equationalapplications/curated-thoughts/commit/2bedb35d26ebfd0c3ac665b8de1e0b9897c50e67))
* **db:** mark_document_indexed gains indexed_hash param (sole last_indexed_hash writer) ([d40d300](https://github.com/equationalapplications/curated-thoughts/commit/d40d30014e986793290f7ab746e5e35fe91080b9))
* **db:** V28 adds documents.embed_key + last_indexed_hash (one-shot backfill, V22-gated stamp) ([9210dce](https://github.com/equationalapplications/curated-thoughts/commit/9210dce8891edf2d53fd59354b0958978e56469f))
* **pipeline:** diff-swap transaction with embed_key write, swap-race recheck, duplicate guard ([4517f86](https://github.com/equationalapplications/curated-thoughts/commit/4517f86008e030c74e991bef9666cf5f6255c096))
* **pipeline:** four-row funnel decision table + typed IngestRefused + refusal row reset ([e3cff34](https://github.com/equationalapplications/curated-thoughts/commit/e3cff345b1de2d1f611eea5971ac6094b41884d5))
* **pipeline:** IngestRefused downcasts at all four callers (skip semantics, no error-log storm) ([cb15a73](https://github.com/equationalapplications/curated-thoughts/commit/cb15a73798733752d99f51d0af66265636936f4a))
* **wisdom:** two_stage module — candidate set, structural complement, stage-1 search (Task 3) ([b8a1a1d](https://github.com/equationalapplications/curated-thoughts/commit/b8a1a1dafee7cedc78f771fdaa4f43c9312099bf))
* **wisdom:** two-stage decision core — rules (i)/(ii), structural v1-merge, §4 fallback matrix ([c602357](https://github.com/equationalapplications/curated-thoughts/commit/c6023572473d0d6b01c3957d343c41c4c6fd9107))

### Bug Fixes

* **calibration:** k row keyed by the resolver's unschemed profile key; flip rule validation; grid sha consistency; honest read-error context ([8e1e073](https://github.com/equationalapplications/curated-thoughts/commit/8e1e073a57251d3c0c8e8e1b0b017dd554f87f1b))
* **calibration:** side-core parity tripwire + SQL literal pins; artifact code_sha; honest embed-latency samples ([c58bf5a](https://github.com/equationalapplications/curated-thoughts/commit/c58bf5a8364e2100ec6df67590d3bb75104902b5))
* **cli:** repair-embed-key survives discovery-time doc deletion; per-chunk rows_affected guard ([63e1747](https://github.com/equationalapplications/curated-thoughts/commit/63e17474069d0f26ea377524889757403a953dc6))
* **cli:** verify-scratch dry-run previews the full analysis; RAII scratch cleanup; honest skip labels ([f33996e](https://github.com/equationalapplications/curated-thoughts/commit/f33996e1cc0c8c5824c07b9d04f09779be7572bc))
* **db:** breaker tripped-marker closes cross-writer rollover hole; pin recount-mismatch abort + allow-bulk bypass tests ([52ebfcf](https://github.com/equationalapplications/curated-thoughts/commit/52ebfcf306f06955ce56839a00e4cca66ae28292))
* **db:** update remaining tools test-fixture callers of mark_document_indexed for indexed_hash param ([aa6fbb8](https://github.com/equationalapplications/curated-thoughts/commit/aa6fbb851baadf82c618c3b493294f9aa908482a))
* **pr283-review:** Auto stays plain v1 until an explicit flip (§5 opt-in) ([27dc2a7](https://github.com/equationalapplications/curated-thoughts/commit/27dc2a734d9dee015cbeede2659ec745c868a5a0))
* **pr283-review:** baseline arm passes the unschemed profile key ([c7d4064](https://github.com/equationalapplications/curated-thoughts/commit/c7d406465dde578ba82c32c584014b6df75dbe64))
* **pr283-review:** bulk_reindex keeps refused docs' entities in the linker set ([8618597](https://github.com/equationalapplications/curated-thoughts/commit/8618597891a92e55a2ac976bd60ff787b5712be3))
* **pr283-review:** calibrate runbook runs the §9 step-3 grid end-to-end ([34139db](https://github.com/equationalapplications/curated-thoughts/commit/34139db7e89df4e68ebb15345a7e3e7ad7a00d1f))
* **pr283-review:** drop unused two_stage_test_support glob in the tests module (CI-only lint) ([9b2d54c](https://github.com/equationalapplications/curated-thoughts/commit/9b2d54c184937c527ab45573cde76228eb9cb937))
* **pr283-review:** dup-cleanup DELETE keeps its doc scope (CodeRabbit Critical regression test); breaker rollover ruling; runbook grid dir + test isolation ([5d2162d](https://github.com/equationalapplications/curated-thoughts/commit/5d2162d8186dcf43c3cb429033a737d72cc7f46f))
* **pr283-review:** never log embedder errors tainted by resolved_api_key ([ac55ea7](https://github.com/equationalapplications/curated-thoughts/commit/ac55ea75aac301775fd106f14968592e84410c06)), closes [#283](https://github.com/equationalapplications/curated-thoughts/issues/283)
* **pr283-review:** pipeline diff-swap — hash on zero-chunk, embed skip, kept-chunk spans, scoped dup cleanup ([da38da1](https://github.com/equationalapplications/curated-thoughts/commit/da38da1a9442c720e0950a26c17c664c2215be5e))
* **pr283-review:** regrade refusal commits the trip marker; export cleanup spares prior backups ([9107581](https://github.com/equationalapplications/curated-thoughts/commit/9107581566aee7f8c9e02272dc37bccb7110f3d0))
* **pr283-review:** verify-scratch rechunks with the canonical chunk list ([8a58865](https://github.com/equationalapplications/curated-thoughts/commit/8a58865500de846abcf7058c7aac0c2fa37fb9e1))

## [3.5.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.5.0...v3.5.1) (2026-10-14)

### Bug Fixes

* **deps:** [#186](https://github.com/equationalapplications/curated-thoughts/issues/186) engine gate reads the pin from schema_guard instead of a hardcoded 7.11.2 ([d983018](https://github.com/equationalapplications/curated-thoughts/commit/d98301864405fcdddbb4be630da0ca38f2c48c9f))
* **wiki:** converge the FTS index after setup; add unmocked engine runtime smoke ([f1b0228](https://github.com/equationalapplications/curated-thoughts/commit/f1b0228b45fd77546504668189e560cd60e2f074))
* **wiki:** discriminating searchKeyword assertion in smoke; HMR dispose; spec sync (GLM r2) ([4413207](https://github.com/equationalapplications/curated-thoughts/commit/44132078fd931bd667b8f3c673d7f87ac9393d6a))

### Dependencies

* **deps:** bump @equationalapplications/core-llm-wiki to 7.13.0 ([2446782](https://github.com/equationalapplications/curated-thoughts/commit/2446782e83d74b1e30dee2a8564da84b822f5ec8))

## [3.5.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.4.2...v3.5.0) (2026-10-09)

### Features

* **wisdom:** read-path scheme filter + query prefix from one read_scheme resolution (Task 3) ([80071e9](https://github.com/equationalapplications/curated-thoughts/commit/80071e97fed08e2fec61e3e089d431e2600c4ad8)), closes [#265](https://github.com/equationalapplications/curated-thoughts/issues/265)
* **wisdom:** scheme-filtered sweep + ct wisdom scheme admin (Task 4) ([f555e43](https://github.com/equationalapplications/curated-thoughts/commit/f555e4369682674f77d86b84ef221aec1f0ee5fb)), closes [#265](https://github.com/equationalapplications/curated-thoughts/issues/265)
* **wisdom:** V26 embed_scheme migration + scheme module + instr1 floor (Task 1) ([817ce8a](https://github.com/equationalapplications/curated-thoughts/commit/817ce8aa128b8daf1cfeadbe24b7b2050c607199)), closes [#265](https://github.com/equationalapplications/curated-thoughts/issues/265)
* **wisdom:** write-path embed_scheme stamping + WRITE-scheme parity (Task 2) ([526ff4d](https://github.com/equationalapplications/curated-thoughts/commit/526ff4ddcb0353ec680000b2d8eeccfde0b9f4b2)), closes [#265](https://github.com/equationalapplications/curated-thoughts/issues/265)

### Bug Fixes

* **tools:** wiki_search/wiki_context route queries through scheme-aware prefix ([f6c735d](https://github.com/equationalapplications/curated-thoughts/commit/f6c735d0cff4dd8ae8512f499f36b5e04ebcb1a9))
* **wisdom:** address /code-review findings on scheme resolution ([#270](https://github.com/equationalapplications/curated-thoughts/issues/270)) ([143d554](https://github.com/equationalapplications/curated-thoughts/commit/143d554c5929b8f29c9ae8f8df5e2d54f29bd200))
* **wisdom:** address second /code-review pass on embed-scheme cutover ([#270](https://github.com/equationalapplications/curated-thoughts/issues/270)) ([233dc1c](https://github.com/equationalapplications/curated-thoughts/commit/233dc1cfb57d56343bdb37144cc77f24f5f3ea6b))
* **wisdom:** resolve read scheme ONCE per wisdom_match call path ([c66d239](https://github.com/equationalapplications/curated-thoughts/commit/c66d23998e278a65530b373de4cfa586db187ef7))

## [3.4.2](https://github.com/equationalapplications/curated-thoughts/compare/v3.4.1...v3.4.2) (2026-10-09)

### Dependencies

* **deps:** bump @equationalapplications/*-llm-wiki 7.9.0 → 7.11.2 ([7647da1](https://github.com/equationalapplications/curated-thoughts/commit/7647da15b6332905d43b460b54a09baa8edf48a4))

## [3.4.1](https://github.com/equationalapplications/curated-thoughts/compare/v3.4.0...v3.4.1) (2026-10-08)

### Bug Fixes

* **bundle:** preview warning names each hold's cause, not always a missing fallback ([ae07ae1](https://github.com/equationalapplications/curated-thoughts/commit/ae07ae151e0ef12d485db89d2b5faecbfd9b62ef))
* **ontology:** /code-review max wave — memo epoch, named unusable rows, survivor rung 1b (r27) ([e477ae8](https://github.com/equationalapplications/curated-thoughts/commit/e477ae895ea40f7a0642b17b4b74afeca3400061))
* **ontology:** ensure reports/repairs unusable vocabularies (r26) ([3fca831](https://github.com/equationalapplications/curated-thoughts/commit/3fca83103bdaa8aa386a5997929f950972c19689)), closes [#274](https://github.com/equationalapplications/curated-thoughts/issues/274)
* **ontology:** make the no-usable-fallback hold explicit and name every hold's cause ([ad26a04](https://github.com/equationalapplications/curated-thoughts/commit/ad26a046782ecd97cdf80a8839ec67d07c12393e))
* **ontology:** skip merged-away rows in the ensure; attach --entity with = ([63ef0e8](https://github.com/equationalapplications/curated-thoughts/commit/63ef0e8e6caf36462128ec75a1cdded5d9ee9e43))

## [3.4.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.3.0...v3.4.0) (2026-10-08)

### Features

* **cli:** Task 8 — ct ontology set, wiki merge-duplicates wiring, sweep node-type display, MCP catalog test, tools CI step ([ade43e9](https://github.com/equationalapplications/curated-thoughts/commit/ade43e97c0e461cc5004dbbe901cbacf22b97598))
* **config:** ontology mode config core — resolver, salvage, degraded state, watermark (plan task 1) ([f9998dc](https://github.com/equationalapplications/curated-thoughts/commit/f9998dccda70b7c18c9c22ba6365147c1bc131b9))
* **db:** Task 2 — ImmediateTx + NodeVocabulary + ensure_manifest_vocabulary + SourceResolution core ([63127e8](https://github.com/equationalapplications/curated-thoughts/commit/63127e8525634a618d4246df0d09c5e1767ac3db))
* **db:** Task 3 — write-time node-type gate at the four insert sites ([8c3e83b](https://github.com/equationalapplications/curated-thoughts/commit/8c3e83b42a2068e827b88d3ae3694dd15ef295d2))
* **db:** Task 5 — ontology heal pass (R2.6, R2.2.8, §2.3 heal side) ([e26723b](https://github.com/equationalapplications/curated-thoughts/commit/e26723b99c035f8d035204afd5012dc2bbd09e3f))
* **db:** Task 6 — duplicate merge sweep (R2.7.1-R2.7.6) ([2374df5](https://github.com/equationalapplications/curated-thoughts/commit/2374df504953846a3fa1a7d96614c8f84483c952))
* **db:** Task 7 — read/write redirect resolution (R2.7.5) ([6053f09](https://github.com/equationalapplications/curated-thoughts/commit/6053f09400cb690401b16fc35b82281531d5295a))
* **db:** Task 9 — okf_migration abort observability + §6 item 6 tests ([35767e0](https://github.com/equationalapplications/curated-thoughts/commit/35767e04f8cd5dcaf63d5b9dcd5b37272c9b7ae0))
* **db:** V26 ontology-gate migration tables + tier-preserving clear (plan task 0) ([6f30e1b](https://github.com/equationalapplications/curated-thoughts/commit/6f30e1be26aba0e5373581299c9f2d0266a482ca))
* **db:** V26 origin-ledger r21 shape — reason column, nullable original_type (plan Task 0 addendum) ([6f5ada2](https://github.com/equationalapplications/curated-thoughts/commit/6f5ada22ba5ede2e57237d778a44d9b7ae9b9447))

### Bug Fixes

* **config,inference:** apply opus confirming review — neither provider-save failure path writes to disk (M1), drop no-op post-write rollback (m4), belt-and-braces purge made testable (m1/m2), real-handler rollback tests (m3), comment contracts unified (m5) ([7da4603](https://github.com/equationalapplications/curated-thoughts/commit/7da4603fbf4c314db2db089bc9c1c9e7c2f64249))
* **config,inference:** apply opus re-review — failed-save rollback keeps on-disk generation block (M1), drop redundant ontology parking (m2), x_custom unknown-key test + honest comments (m3), hash pin strengthening ([fe055aa](https://github.com/equationalapplications/curated-thoughts/commit/fe055aaee4eb6eb4730e7540b51cea9e1eafd931))
* **config:** apply tier-2 review — trusted_links salvage order, unmatchable keys in watermark, scoped tie holds, tie-key watermark exclusion, read-error memoization (+M1-M4) ([71b6600](https://github.com/equationalapplications/curated-thoughts/commit/71b660019bbfce3fffb633794432e510d293a4ab))
* **config:** opus tier-3 — replace_ontology preserved-keys purge, unplaceable 2b hold, rollback comment truth, test fixtures, raw-key marker, comment corrections (+M3-M6) ([9b86f94](https://github.com/equationalapplications/curated-thoughts/commit/9b86f9410f7bff5bfeda016bbccfe9dc1abf8cde))
* **db:** code-review wave — rung-3 for pathless mints, all-off SKIP, cluster census, CAS + fail-closed ([7aa4033](https://github.com/equationalapplications/curated-thoughts/commit/7aa4033f25103be3c49422b19adeaf1a55e4672f)), closes [#269](https://github.com/equationalapplications/curated-thoughts/issues/269) [#132](https://github.com/equationalapplications/curated-thoughts/issues/132)
* **db:** final review wave — R2.3.0 per-endpoint edge gate, hold-time I/O hoists, held-mint diagnostic ([8402d50](https://github.com/equationalapplications/curated-thoughts/commit/8402d50842df317c0b6068d8a4ed9e36784a61bd))
* **db:** review finding — rekey loser-owned facts to survivor on update/archive ([44d8764](https://github.com/equationalapplications/curated-thoughts/commit/44d8764559430509afee4cb389469fd1aaf77bfe)), closes [#132](https://github.com/equationalapplications/curated-thoughts/issues/132)
* **db:** review wave — endpoint ladder, fail-closed probes, cluster commits ([fe0b0f9](https://github.com/equationalapplications/curated-thoughts/commit/fe0b0f94f6c232fd9e52e7722369764f160be281))
* **db:** rung-2 source paths span the redirect cluster ([02278d8](https://github.com/equationalapplications/curated-thoughts/commit/02278d8075b16a93a04352fac752b1530822ab9c))
* **db:** Task 3 round 1 — wire full §2.3 ladder + watermark stamp, dedupe resolvers ([1ec104d](https://github.com/equationalapplications/curated-thoughts/commit/1ec104de9e54a1efb634c9a6984df84da599b790))
* **db:** Task 6 round 1 — report compression rewrites in redirects_rewritten ([0fdeb9f](https://github.com/equationalapplications/curated-thoughts/commit/0fdeb9fac0bcfa4ea473b878f2c8826684f5b9a8))
* **db:** Task 7 fix round 1 — four review findings ([aadefd3](https://github.com/equationalapplications/curated-thoughts/commit/aadefd30db0ea4daab1e39eb86efb922eb7ae463)), closes [#132](https://github.com/equationalapplications/curated-thoughts/issues/132)
* **db:** Task 8 fix round 1 — sweep --yes routes through the retyping-only ontology pass ([8315d5d](https://github.com/equationalapplications/curated-thoughts/commit/8315d5de9952695134add9df21c36e39dd8f2946))
* **db:** Task 9 fix round 1 — migration unlabeled landings record origin, pin GUI/LLM unlabeled arms ([5a4a443](https://github.com/equationalapplications/curated-thoughts/commit/5a4a443d144f9974238147a03e907c3fde18aadc))
* **db:** xhigh review wave — cluster-closed Replace, rung-3 edge endpoints, dry-run drift census ([f3e602e](https://github.com/equationalapplications/curated-thoughts/commit/f3e602e17f54e89882a266faa93de68755892870))
* **ontology:** E2 resolved — off-manifest purge spares write-gate SKIP rows (controller ruling, spec r24) ([315e3d9](https://github.com/equationalapplications/curated-thoughts/commit/315e3d919dead2ab8e9adc83daae4f366f9658b0))
* **ontology:** review wave 1 — cluster-closed opt-out/ledger/dedupe, edge-gate anchor vocab, ontology set validation, merge error containment ([3c84d15](https://github.com/equationalapplications/curated-thoughts/commit/3c84d15ca8c9e7b8761713ead3823d50da3b9848)), closes [#272](https://github.com/equationalapplications/curated-thoughts/issues/272)
* **ontology:** review wave 2 — r9-M1 mode-vs-vocabulary, gate-aware preview, provenance partials, DRY ([6054b3a](https://github.com/equationalapplications/curated-thoughts/commit/6054b3a8746d91a3ebb526931b733063d74db290))
* **ontology:** review wave 3 — edge anchor-owner check on the no-endpoint-strict arm, Hold strict-wins, heal ensure under unconfirmed drift, empty merge keys, census fail-closed ([b8df21c](https://github.com/equationalapplications/curated-thoughts/commit/b8df21c6b363cd3c7fe8d587b6a6b72b16263b43))
* **ontology:** review wave 4 — correct wave 3, close the ultra findings ([42e5c43](https://github.com/equationalapplications/curated-thoughts/commit/42e5c432f0980ac02bbff57b1ecdefde44aef137))
* **ontology:** review wave 5 — hold-arm r4-m4 parity, shared E2 purge probe ([2e9e35c](https://github.com/equationalapplications/curated-thoughts/commit/2e9e35c0ccf868c3c628a0035426318c34ed4c83))
* **ontology:** review wave 6 — bundle preview Held parity, post-commit file removal, one ladder-id per endpoint ([b681bed](https://github.com/equationalapplications/curated-thoughts/commit/b681bed66166d82f122252085c4d97ce89c5c167))

## [3.3.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.2.0...v3.3.0) (2026-10-07)

### Features

* **wisdom:** ct wisdom match ([#265](https://github.com/equationalapplications/curated-thoughts/issues/265)) — relevance-gated read-only match + corrections ([#266](https://github.com/equationalapplications/curated-thoughts/issues/266)) ([e83156b](https://github.com/equationalapplications/curated-thoughts/commit/e83156b2b21b7e032a52b9c2497d58095be6428b))

## [3.2.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.1.0...v3.2.0) (2026-10-03)

### Features

* **ci:** release first-party chore(deps) adoptions ([#253](https://github.com/equationalapplications/curated-thoughts/issues/253)) ([435c63b](https://github.com/equationalapplications/curated-thoughts/commit/435c63b29e27e914081e067585a67582ed5446e9))

### Dependencies

* **deps:** security bump undici and brace-expansion via pnpm overrides ([f0bbeb1](https://github.com/equationalapplications/curated-thoughts/commit/f0bbeb1f0674e174ef0ba64304a2464eef68b319)), closes [#72](https://github.com/equationalapplications/curated-thoughts/issues/72) [74/#76](https://github.com/74/curated-thoughts/issues/76) [#82](https://github.com/equationalapplications/curated-thoughts/issues/82) [#81](https://github.com/equationalapplications/curated-thoughts/issues/81)

## [3.1.0](https://github.com/equationalapplications/curated-thoughts/compare/v3.0.0...v3.1.0) (2026-10-02)

### Features

* **mcp:** vault_write_note description documents key_drop_refused (issue [#245](https://github.com/equationalapplications/curated-thoughts/issues/245)) ([f7d9f56](https://github.com/equationalapplications/curated-thoughts/commit/f7d9f56d360dfa30d5c8145532a7d3a2afeebcf5))
* **okf:** enforce frontmatter key preservation on If-Match edits (issue [#245](https://github.com/equationalapplications/curated-thoughts/issues/245)) ([c1c32db](https://github.com/equationalapplications/curated-thoughts/commit/c1c32dbe4a40ff3c2218a48017cc9f0ab99db1af))
* **okf:** existing-side frontmatter key-set extraction (issue [#245](https://github.com/equationalapplications/curated-thoughts/issues/245)) ([495fb02](https://github.com/equationalapplications/curated-thoughts/commit/495fb02d80da896ccaeecf6e03afdaa52717be8d))
* **okf:** KeyDropRefused/KeyDropUnrepresentable + enforce_key_preservation (issue [#245](https://github.com/equationalapplications/curated-thoughts/issues/245)) ([cf7304b](https://github.com/equationalapplications/curated-thoughts/commit/cf7304b4dd629f2de557dd7601dbefe15381fcde))

## [3.0.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.23.1...v3.0.0) (2026-10-02)

### ⚠ BREAKING CHANGES

* **cli:** remove ct approve; add ct wisdom subcommands; TTY-gate proposals review
* **mcp:** remove direct-insert write tools; wire wisdom_* surface

### Features

* **cli:** remove ct approve; add ct wisdom subcommands; TTY-gate proposals review ([4742300](https://github.com/equationalapplications/curated-thoughts/commit/47423003865c742c3a9d76c8c15bc3943641ea22))
* **db:** V25 — seed agent deposit folder rules + deposit_kick_state ledger ([613be91](https://github.com/equationalapplications/curated-thoughts/commit/613be918279f571d2c8ed96a4fd6d253756811d7))
* **mcp:** remove direct-insert write tools; wire wisdom_* surface ([a1fd731](https://github.com/equationalapplications/curated-thoughts/commit/a1fd731fcb505c9c769aa9e3e9ea8cd5f738e890))
* **wisdom:** wisdom_deposit dispatchers — append-only file deposit, lock-serialized per-doc kick, evidence-keyed status, supersession lane, pending listing ([a8d48a3](https://github.com/equationalapplications/curated-thoughts/commit/a8d48a394fc6fcbc9d395552786adf669ca9dfb4))

### Bug Fixes

* **mcp:** wisdom param structs — Serialize for Parameters<T>, crate-path refs; CI-feature build green ([7081be3](https://github.com/equationalapplications/curated-thoughts/commit/7081be35215d6d472016e12ce503161ba9eab78d))
* **wisdom:** /code-review high wave — recall-honest status, retryable failures, collision-safe supersessions ([d59e739](https://github.com/equationalapplications/curated-thoughts/commit/d59e739cfa6b97d1d2dc0f2114652f0736c0f364)), closes [#259](https://github.com/equationalapplications/curated-thoughts/issues/259)
* **wisdom:** address /code-review high findings on PR [#259](https://github.com/equationalapplications/curated-thoughts/issues/259) ([e9e4bda](https://github.com/equationalapplications/curated-thoughts/commit/e9e4bda0e03f7b68c94019c94e3fb6a7c8ff0513)), closes [#178](https://github.com/equationalapplications/curated-thoughts/issues/178)
* **wisdom:** address PR [#259](https://github.com/equationalapplications/curated-thoughts/issues/259) review — kick reads from vault, nested deposits, honest kick states ([0368c95](https://github.com/equationalapplications/curated-thoughts/commit/0368c9503623120f137e7d227a9f6ee4ee3ab8d5))
* **wisdom:** address PR [#259](https://github.com/equationalapplications/curated-thoughts/issues/259) review — no-create kick opens, pending supersession status, target token shape gate ([3ee5c79](https://github.com/equationalapplications/curated-thoughts/commit/3ee5c7982d1f21ad9939033fa1f6b030e9bad51f))
* **wisdom:** bootstrap lane dirs before path validation; exclusive-create supersessions too ([7bf0738](https://github.com/equationalapplications/curated-thoughts/commit/7bf0738e35ff8cfe7f6bbcb2c19e295f0b556f36))
* **wisdom:** initial kick-state writes via the lazy RW connection ([667f3ee](https://github.com/equationalapplications/curated-thoughts/commit/667f3ee77d2e19dbb9376fd7c908772b481505f6))
* **wisdom:** Opus impl-review nits — exclusive-create deposits, retryable lock, honest status/kick labels ([bd60bc9](https://github.com/equationalapplications/curated-thoughts/commit/bd60bc9d09317e0d8255a2f61fdfc0aea6998a28))

## [Unreleased]

### Changed

- **mcp:** remove the direct-insert write tools `curated_add_wisdom`, `curated_update_wisdom`,
  `curated_archive_wisdom`, and `curated_proposal_decide` (INTENT rule 1: agents never insert,
  update, approve, or archive brain rows directly). Replaced by the `wisdom_*` deposit surface:
  `wisdom_deposit` (append-only fact file under `immutable-source-files/agents/`), 
  `wisdom_deposit_status`, `wisdom_propose_supersession`, and `wisdom_pending`.

### Added

- **tools:** `ct wisdom deposit|status|propose-supersession|pending`, mirroring the MCP surface.

### Removed

- **tools:** `ct approve` and the stray `approve_pending_proposals` binary; `ct proposals review`
  now requires an interactive terminal (Human Verification Gate).

## [2.23.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.23.0...v2.23.1) (2026-10-01)

### Bug Fixes

* **pipeline:** replace AtomicUsize::fetch_update with compare_exchange loop ([#257](https://github.com/equationalapplications/curated-thoughts/issues/257)) ([cec5324](https://github.com/equationalapplications/curated-thoughts/commit/cec5324dc99c6c7280799cd2293a343062f1e8ba))

## [2.23.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.22.0...v2.23.0) (2026-09-30)

### Bug Fixes

* **deps:** adopt @equationalapplications llm-wiki 7.9.0 (engine migration 13 schema sync) ([#252](https://github.com/equationalapplications/curated-thoughts/issues/252)) ([5dc58d1](https://github.com/equationalapplications/curated-thoughts/commit/5dc58d1987d374137fabcb99b051b9ac02e3ec62))

## [2.22.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.21.0...v2.22.0) (2026-09-30)

### Features

* **walker:** exclude archive/ and backups/ at vault root (ISF restructure Option A) ([#250](https://github.com/equationalapplications/curated-thoughts/issues/250)) ([210c453](https://github.com/equationalapplications/curated-thoughts/commit/210c45391f1f2ac1aefdbc41692a50c1dd601e18)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)

## [2.21.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.20.1...v2.21.0) (2026-09-29)

### Features

* **events:** guardListen logs subscription registration failures once ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([6002397](https://github.com/equationalapplications/curated-thoughts/commit/6002397f1320e3d8f05af3d4fcb4ce4e54f29e46))
* **inference:** merge_stored helper for classifier config saves ([#230](https://github.com/equationalapplications/curated-thoughts/issues/230)) ([9889fa1](https://github.com/equationalapplications/curated-thoughts/commit/9889fa1e1ba37a968e19c08ea7dce079d2ab91a1))
* **okf:** CRLF-safe frontmatter split helper for byte-exact body measurement ([#240](https://github.com/equationalapplications/curated-thoughts/issues/240)) ([52d4db5](https://github.com/equationalapplications/curated-thoughts/commit/52d4db5513dd7125d1aa1bdd1f0bad225fbf6fa2))
* **okf:** shrink_refused and compaction_marker refusal variants with pinned displays ([#240](https://github.com/equationalapplications/curated-thoughts/issues/240)) ([5a2a7af](https://github.com/equationalapplications/curated-thoughts/commit/5a2a7af981dde8c244ef44a2be0843bc0b2b3e44))
* **okf:** size-drop + compaction-marker guards on vault_write_note ([#240](https://github.com/equationalapplications/curated-thoughts/issues/240)) ([c23157f](https://github.com/equationalapplications/curated-thoughts/commit/c23157f1f988d7766b3479efd1092e46f6516d00))
* **tools:** ct drift — read-only reconcile dry-run report ([#241](https://github.com/equationalapplications/curated-thoughts/issues/241)) ([c2bd500](https://github.com/equationalapplications/curated-thoughts/commit/c2bd5007df9489838f27f0caea204bad17a3eeec))
* **ui:** classifier model pin field for jev_http ([#230](https://github.com/equationalapplications/curated-thoughts/issues/230)) ([d1cd9a2](https://github.com/equationalapplications/curated-thoughts/commit/d1cd9a2e5817ee2e0c90409778394cada41c7828))

### Bug Fixes

* address CodeRabbit review threads on PR [#246](https://github.com/equationalapplications/curated-thoughts/issues/246) ([8d47dcc](https://github.com/equationalapplications/curated-thoughts/commit/8d47dccd70e93f2fa3fdedfed0e7ec55451a3d36))
* **ci:** drop unused anyhow::Result import from drift test module ([cadd380](https://github.com/equationalapplications/curated-thoughts/commit/cadd3802f478bcb93b2dcb2eedd995e1a36152c1))
* **drift:** emit full-shape JSON on the indeterminate exit 5 (CR review) ([81f96c3](https://github.com/equationalapplications/curated-thoughts/commit/81f96c338478bc3b2a2d3f20a1f0116a671b7fcf))
* **drift:** incomplete walk is indeterminate, not actionable drift ([#244](https://github.com/equationalapplications/curated-thoughts/issues/244)) ([b16717c](https://github.com/equationalapplications/curated-thoughts/commit/b16717c22eef0a16d85b6ea914cf682b57dd2757))
* **inference:** jev_http request body names the required model field ([#230](https://github.com/equationalapplications/curated-thoughts/issues/230)) ([2547a8b](https://github.com/equationalapplications/curated-thoughts/commit/2547a8bc8fd8df4c55ca8e5d03b13d2ce2ad4f2c))
* **mcp:** neutral allow_shrink schema wording + list the two new refusals in the tool description ([#240](https://github.com/equationalapplications/curated-thoughts/issues/240)) ([41de3fd](https://github.com/equationalapplications/curated-thoughts/commit/41de3fd813588fd3ffd213d1164f221d3ae49bf4))
* **setup:** fastembed init proceeds when event subscriptions reject ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([8f1fa58](https://github.com/equationalapplications/curated-thoughts/commit/8f1fa58c0bf5367e84309ecf57df73984b8b08c7))
* **setup:** model auto-install proceeds when progress subscriptions reject ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([a4a729a](https://github.com/equationalapplications/curated-thoughts/commit/a4a729afebaa9f3ba0b4742bff658892e139d22c))
* **tools,ci:** fast-review — tar single -C (OLDPWD unbound), canonical-root assert fixed for Linux, full-shape empty-walk JSON, shared-helper root resolution ([#249](https://github.com/equationalapplications/curated-thoughts/issues/249)) ([25ef297](https://github.com/equationalapplications/curated-thoughts/commit/25ef29730dcb566258834c542330de472ad958e6))
* **ui:** degrade gracefully when listen registration rejects ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([3540f4e](https://github.com/equationalapplications/curated-thoughts/commit/3540f4e93bea60477885598d97b0f8a7187ed658))
* **ui:** guard pending Tauri subscriptions in hooks and shell ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([9bec5d0](https://github.com/equationalapplications/curated-thoughts/commit/9bec5d017f1383b725fecc409f8eb9fc27762ef1))
* **ui:** hold pending subscription promises so one rejection cannot leak the rest ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([8a5cca9](https://github.com/equationalapplications/curated-thoughts/commit/8a5cca96369b423358def6590a8e5ffee1d0c78c))
* **ui:** model pulls proceed when their progress listener rejects ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([7a711cc](https://github.com/equationalapplications/curated-thoughts/commit/7a711ccf4166368916b3761ec51cb04a2f4ff32a))
* **wiki:** boot gate + held-promise cleanup for wiki event subscriptions ([#236](https://github.com/equationalapplications/curated-thoughts/issues/236)) ([6d07f22](https://github.com/equationalapplications/curated-thoughts/commit/6d07f22852ba6f3a49fd305b6901834e4afa340b))

## [2.20.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.20.0...v2.20.1) (2026-09-27)

### Bug Fixes

* **walk:** anchor records exclusion to the first path component (M4) ([7df4dde](https://github.com/equationalapplications/curated-thoughts/commit/7df4dde2ec8849230bff412d276b9180b3253fca))

## [2.20.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.19.3...v2.20.0) (2026-09-27)

### Features

* **chunker:** strip leading YAML frontmatter before chunk emission ([eef468a](https://github.com/equationalapplications/curated-thoughts/commit/eef468a31765b1e70a5987cbdfc9089d746cdbd9))
* **config,librarian:** per-folder ingest tiers with wisdom:false note override ([d177cfd](https://github.com/equationalapplications/curated-thoughts/commit/d177cfd837697dce77603e3451aeb6b2a2d2afcd)), closes [#178](https://github.com/equationalapplications/curated-thoughts/issues/178)
* **ingest:** exclude vault-root records/ tree from ingestion ([a763e1a](https://github.com/equationalapplications/curated-thoughts/commit/a763e1acac8fd47767b63cdcf8923416e8423b64))
* **write:** allow-list vault_write_note to the immutable-source-files, records, and wiki roots ([0106f15](https://github.com/equationalapplications/curated-thoughts/commit/0106f15e696f66d6634516f25315cd26447b904e))

### Bug Fixes

* **config:** key the ingest-policy cache on config bytes, not mtime/len ([86a6be7](https://github.com/equationalapplications/curated-thoughts/commit/86a6be71fd7b9f7e63cb24ed1299962957229537))
* **ingest:** enforce `none` tier in pipeline; vault-anchored tiers; source-relative chunk lines ([64733b5](https://github.com/equationalapplications/curated-thoughts/commit/64733b5b34c9db3037d52fb41bfff2cddf9195d6)), closes [#242](https://github.com/equationalapplications/curated-thoughts/issues/242)
* **tests:** resolve clippy 1.98 lints (needless_borrow, unnecessary_get_then_check) ([7e2b51d](https://github.com/equationalapplications/curated-thoughts/commit/7e2b51d8a56d4f55af9be1700b9980bfedeacba1))

## [2.19.3](https://github.com/equationalapplications/curated-thoughts/compare/v2.19.2...v2.19.3) (2026-09-27)

## [2.19.2](https://github.com/equationalapplications/curated-thoughts/compare/v2.19.1...v2.19.2) (2026-09-27)

### Bug Fixes

* **events:** stop unlisten racing Tauri's listener registration ([b5c0419](https://github.com/equationalapplications/curated-thoughts/commit/b5c041906bd06e6b1d2632f0cb2eb569ac51b43a))
* **setup:** name the app, not the Tessera agent, and label step 1 "Vault" ([dc78672](https://github.com/equationalapplications/curated-thoughts/commit/dc78672f8dc34a27e66faae36d88867d2ac46eb4))
* **setup:** StepModel removes auto-install listeners pending at unmount ([30e0155](https://github.com/equationalapplications/curated-thoughts/commit/30e015591d363da7d30cc8e5ce43ff4f154c0369))

## [2.19.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.19.0...v2.19.1) (2026-09-27)

### Bug Fixes

* **a11y:** re-terminate docs/a11y/index.css GENERATED header comment ([52e2a2b](https://github.com/equationalapplications/curated-thoughts/commit/52e2a2baac6eee6e77a5de9b9830fe99cc50e444)), closes [#234](https://github.com/equationalapplications/curated-thoughts/issues/234)
* **timeline:** keep literal backslashes in POSIX paths when shortening ([80ae8f1](https://github.com/equationalapplications/curated-thoughts/commit/80ae8f1bc2da8700ec1f14fb475a12024b1ce947))
* **ui:** address review on visual polish ([4a85406](https://github.com/equationalapplications/curated-thoughts/commit/4a854065047cd7d8248e78b796531336e41d5b1b))
* **vault:** map get_vault_layout's folder list into the shape FolderTree reads ([56db365](https://github.com/equationalapplications/curated-thoughts/commit/56db365028b9f3e0d56f0fd3c9c49535d17ff04b))

## [2.19.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.18.0...v2.19.0) (2026-09-25)

### Features

* **startup:** log unparsable-note scan results once at app startup ([a2d4e68](https://github.com/equationalapplications/curated-thoughts/commit/a2d4e680e599c490537f21330121f40eee466179))

## [2.18.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.17.0...v2.18.0) (2026-09-25)

### Features

* **okf:** existing_unparsable error contract + updated_at in WriteNoteResult (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([2c2af5b](https://github.com/equationalapplications/curated-thoughts/commit/2c2af5b2be31591c2e13664fa5cfdddb52f4de08))
* **okf:** quote title/supersedes conditionally, tags always, in render_frontmatter (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([8ea3d4b](https://github.com/equationalapplications/curated-thoughts/commit/8ea3d4bef5cfa552fb007201b5f0a147160f54ae))
* **okf:** report-only repair scan for unparsable notes (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([f5d8e9b](https://github.com/equationalapplications/curated-thoughts/commit/f5d8e9b4d35d453dc618219786a5b1bf16541f75))
* **okf:** write-path quoting predicates note_needs_quoting/quote_for_note (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([26336b8](https://github.com/equationalapplications/curated-thoughts/commit/26336b8b64b54a790521554a3dd5d09f5413c4a9))

### Bug Fixes

* **okf:** exact key-set round-trip guard rejects non-string keys; fix injected-key test position ([#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([ef73246](https://github.com/equationalapplications/curated-thoughts/commit/ef732460db845e0c2d96cc6bc4ca34696ee14244))
* **okf:** pre-write round-trip guard in write_note (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([d40680d](https://github.com/equationalapplications/curated-thoughts/commit/d40680defe1b19b1c93cd2af7aff8c288aa91356))
* **okf:** refuse non-UTF-8 existing note instead of silent clobber ([#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([45b1d5a](https://github.com/equationalapplications/curated-thoughts/commit/45b1d5a52c3ed3abbef93267bee8d87ffbe04456))
* **okf:** repair scan drops index.md skip per write_note contract ([#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([9808904](https://github.com/equationalapplications/curated-thoughts/commit/98089046c33f2a59441901d4b64c50f9455ddc0a))
* **okf:** restore CRLF note editability; collect fence once for both token paths ([#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([16ea669](https://github.com/equationalapplications/curated-thoughts/commit/16ea669f85edd1aba45c089602b0f54e95904629))
* **okf:** round-trip guard reuses token-reader fence view; pin editability + 64-line cap ([#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([ea2155e](https://github.com/equationalapplications/curated-thoughts/commit/ea2155e2d805c131c1b896aee334fd33f86955dc))
* **okf:** strict-first, tolerant-fallback If-Match token read (issue [#231](https://github.com/equationalapplications/curated-thoughts/issues/231)) ([c526106](https://github.com/equationalapplications/curated-thoughts/commit/c52610622b294d70659de247c00ff1fc237e8b20))

## [2.17.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.16.1...v2.17.0) (2026-09-25)

### Features

* **build:** beforeBundleCommand runs the sidecar guard before every bundle ([6cdbff4](https://github.com/equationalapplications/curated-thoughts/commit/6cdbff471eb380ee0c20a84e3ef6668e2925500d))
* **scripts:** build-local-bundle.sh — CI sidecar recipe + guarded bundle in one command ([8697d09](https://github.com/equationalapplications/curated-thoughts/commit/8697d0963445184e9128feb52df3af791b86509f))
* **scripts:** install-ct.sh refuses .debs with broken sidecars; error message points at the wrapper ([1a649c5](https://github.com/equationalapplications/curated-thoughts/commit/1a649c5eae9a807511c5c6397076429f23e5ebd6))
* **scripts:** sidecar verifier — pure lib + thin CLI, fail-closed, vitest-covered ([fa485a7](https://github.com/equationalapplications/curated-thoughts/commit/fa485a7e55c7355613f7a4b32017d1be1acd44d0))

### Bug Fixes

* **scripts:** fstat the open handle instead of stat-then-open (CodeQL js/file-system-race, alert [#11](https://github.com/equationalapplications/curated-thoughts/issues/11)) ([5b80f13](https://github.com/equationalapplications/curated-thoughts/commit/5b80f13c396a69ecdbf50cf6e9b24e178cc5e28d))
* **scripts:** platform-aware Fix line for Windows; CLI exit-code regression tests; docs Windows route (final-review m1/m3 + nits) ([3d03b8a](https://github.com/equationalapplications/curated-thoughts/commit/3d03b8a71e93429a5d1db30a722dad67a454e112))

## [2.16.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.16.0...v2.16.1) (2026-09-25)

### Bug Fixes

* **scripts:** install-ct.sh — absolute REPO_ROOT (relative resolution breaks when run from ~/kv-script.sh) ([fadfbb1](https://github.com/equationalapplications/curated-thoughts/commit/fadfbb143fc0224b44b3d1cd3e6d127b2bc2ab9d))

## [2.16.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.15.1...v2.16.0) (2026-09-25)

### Features

* **db:** extract heal core to db::heal::heal_invalid_sources_conn ([9638677](https://github.com/equationalapplications/curated-thoughts/commit/963867749ca26063d027569143317476ca031dde))
* **tools:** ct heal subcommand with --yes write gate + summary JSON ([c25cd61](https://github.com/equationalapplications/curated-thoughts/commit/c25cd6178ab0e9ef7bb7d06b0c2dcc96f4d34adc))
* **ui:** surface watcherHealth in StatusBar and MaintenanceDashboard ([5555e58](https://github.com/equationalapplications/curated-thoughts/commit/5555e584cd0f14eb7a6872f140596326cb991e52))
* **watcher:** arm/liveness state on WatcherHandle + record_watcher_error seam ([bd24875](https://github.com/equationalapplications/curated-thoughts/commit/bd248753cae5a4d1b1763b30043dd0a2a8fdd4ad))
* **watcher:** periodic self-check monitor + degraded latch + watcherHealth on wiki status ([fd7903c](https://github.com/equationalapplications/curated-thoughts/commit/fd7903c862492fd0fdd87d4a3fd467d528e50a42))

### Bug Fixes

* **watcher/heal:** address /fix-pr PR [#228](https://github.com/equationalapplications/curated-thoughts/issues/228) review threads ([ba41653](https://github.com/equationalapplications/curated-thoughts/commit/ba4165304772e43ddd87b064e33601ec6ce686eb))
* **watcher:** address Opus review round 1 — B1 UI drop + M1-M3 monitor discipline ([e2ec63b](https://github.com/equationalapplications/curated-thoughts/commit/e2ec63bd0acc0d8cf9cf5bcf7e3194356cc00350))
* **watcher:** fresh-eyes pass — join-based liveness, teardown stops monitor, heal summary logged ([d45718b](https://github.com/equationalapplications/curated-thoughts/commit/d45718bae238ca434f2da978425779210975e44e))
* **watcher:** round-2 review — refusal opens RO, one exit path latches+restarts monitor ([0c1a223](https://github.com/equationalapplications/curated-thoughts/commit/0c1a2234fc429665d3157b98ad7036cff665d79e))
* **watcher:** round-3 review — vault-changed Ok exit restarts monitor; callers stop double-latching ([b268826](https://github.com/equationalapplications/curated-thoughts/commit/b26882684954a6d4ebaa0047daa79e6ddbe57edc))
* **watcher:** round-4 review — atomic replace_monitor; superseded exit spawns only if empty ([577c2a4](https://github.com/equationalapplications/curated-thoughts/commit/577c2a495681c06d29f55cc03f0910c7d7afbb04))
* **watcher:** round-5 nits — first-tick always publishes; docs/audit trail corrections ([34ab002](https://github.com/equationalapplications/curated-thoughts/commit/34ab0023c25b4141bbfefd0a006ac626658c3566))

## [2.15.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.15.0...v2.15.1) (2026-09-24)

### Bug Fixes

* **test:** load jest-dom vitest matchers for vitest 5 assertion types ([c1148b0](https://github.com/equationalapplications/curated-thoughts/commit/c1148b0a98df2c2d0c743cb575ce5b92b05d47b7))

## [2.15.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.14.0...v2.15.0) (2026-09-24)

### Features

* **ci:** auto-dispatch Build workflow after semantic-release publishes ([#207](https://github.com/equationalapplications/curated-thoughts/issues/207)) ([f8d624c](https://github.com/equationalapplications/curated-thoughts/commit/f8d624c73f5ba2a4f8dcf5c2fb9c8298b3e1b37f))

### Bug Fixes

* **ci:** capture ls-remote rc under bash -e (delta r3 M1) ([69481d1](https://github.com/equationalapplications/curated-thoughts/commit/69481d1ca728693b8139204c8655c4b13d077309))
* **ci:** git-based tag fallback so a failed publish still dispatches the build ([fe5e703](https://github.com/equationalapplications/curated-thoughts/commit/fe5e70380491529d309a82ff38e950d4067c77ec))
* **ci:** keep ls-remote stderr for debuggable loud-failure path (delta r4) ([e9e9e74](https://github.com/equationalapplications/curated-thoughts/commit/e9e9e749501b4ea678029ae9666f43fb324c5e4d))
* **ci:** rc-aware origin check, fixed-string tag match (delta r2 minors) ([6feea9a](https://github.com/equationalapplications/curated-thoughts/commit/6feea9af582bd9d0038be913d59bf27a32acaf24))
* **ci:** scope tag fallback to failed releases with new, pushed tags only ([f439881](https://github.com/equationalapplications/curated-thoughts/commit/f4398813bd2c8d4991e0e950181383827c0e41f4))

## [2.14.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.13.0...v2.14.0) (2026-09-24)

### Features

* **okf:** pin zip entry mtimes for byte-deterministic bundles ([2912361](https://github.com/equationalapplications/curated-thoughts/commit/291236170bbef77ab34bcdd42730974bf3b1bbfd))
* **tools:** add headless export_okf_bundle for nightly backups ([389ee13](https://github.com/equationalapplications/curated-thoughts/commit/389ee13e5021344c61d9a0c92a34705bbbee92ac))

### Bug Fixes

* **okf:** accept .okf bundles in import/export dialog filters ([dafc3bf](https://github.com/equationalapplications/curated-thoughts/commit/dafc3bfdf658c465eaf709bad23671150ce47fdd))
* **okf:** fsync bundle before rename and parent dir after (CR 4088815428) ([bc5aa95](https://github.com/equationalapplications/curated-thoughts/commit/bc5aa9539ea95a5f5e876d1f2ecbc1f6696b6133))
* **okf:** Opus final-pass polish — entity order tiebreaker, digest from verified bytes, context hygiene ([3e57e5c](https://github.com/equationalapplications/curated-thoughts/commit/3e57e5ccb67ef2987d0de0c2844e7601471da175))
* **okf:** write bundle through held 0o600 handle; no path re-open (CR round-4) ([8ff08c9](https://github.com/equationalapplications/curated-thoughts/commit/8ff08c9fdf7d2b87d1d456862723eb2eff73b5f5))
* **tools:** create export temp file 0o600 so rename never widens backup perms (CR 4088815424) ([3bc73c7](https://github.com/equationalapplications/curated-thoughts/commit/3bc73c7b5e16f9126b1cbe6de190d0ff9f7c298e))
* **tools:** create_new exclusive 0o600 temp so bundle never exists wide (CR 4089129047) ([47ae0f1](https://github.com/equationalapplications/curated-thoughts/commit/47ae0f1308b909044cdb17ef085de09e581bb1d0))
* **tools:** enforce 0o600 on published export and normalize empty dest parent (CR 4088929994, 4088929987) ([3a343f8](https://github.com/equationalapplications/curated-thoughts/commit/3a343f849638ad013bede30a35dc1904833c517c))
* **tools:** resolve $HOME only for the default export path (CR 4088815418) ([9c96592](https://github.com/equationalapplications/curated-thoughts/commit/9c96592534fb49a72448f9d59c8f6098533483dd))

## [2.13.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.12.1...v2.13.0) (2026-09-23)

### Features

* **classifier:** privacy-gated Jev classify bridge with Cloudflare preset ([3d30dbf](https://github.com/equationalapplications/curated-thoughts/commit/3d30dbfed306b7447a08f691ab9429984b46da11))
* **classifier:** wire Jev classify into the engine and add Settings panel ([2e7d697](https://github.com/equationalapplications/curated-thoughts/commit/2e7d69723899276b65e03a54364ea596185f30d4))
* **drafts:** drafts panel with Rust-side promotion; explicit excludeDrafts ([93eb238](https://github.com/equationalapplications/curated-thoughts/commit/93eb238619da082cc4303092beb141affd9b8dd9))
* **drafts:** promote drafts in Rust with trust append and outbox row ([1fcd3c1](https://github.com/equationalapplications/curated-thoughts/commit/1fcd3c10a02bcc290cba5012f1426990f3ea7c2c))
* **wiki:** forward engine onDiagnostic reports to Rust and surface counts ([0da2492](https://github.com/equationalapplications/curated-thoughts/commit/0da2492b103d53e18158a9c38995aefee0a0ebf8))
* **wiki:** lint health report, Type untyped facts action, LLM-only schema-switch backfill ([f885055](https://github.com/equationalapplications/curated-thoughts/commit/f885055e2e0c585362f074e3cc839f9ea25a7517))

### Bug Fixes

* **ci:** relax vi.fn() typing in DraftsPanel/ClassifierPanel tests ([ec284c9](https://github.com/equationalapplications/curated-thoughts/commit/ec284c9a9595089d6526647c6cde517bbf97ff2b))
* **ci:** remove stale Cfg type ref in ClassifierPanel test ([c3293f4](https://github.com/equationalapplications/curated-thoughts/commit/c3293f48cd932b0dcc6b20d5048ddbd56c670889))
* **ci:** TypeScript strict-mode issues in review follow-up ([dd2c53d](https://github.com/equationalapplications/curated-thoughts/commit/dd2c53d8166b5a82d85b1f01b7f283cfe1c6be38))
* **review:** address /code-review high findings on llm-wiki 7.7.4 adoption ([029cf08](https://github.com/equationalapplications/curated-thoughts/commit/029cf08998feafafc38f029acccff9f6d84bd894))
* **review:** address 9 CodeRabbit findings on llm-wiki 7.7.4 adoption ([acbdde0](https://github.com/equationalapplications/curated-thoughts/commit/acbdde000701798d2f59e323f72ecb661a379f69))
* **wiki:** useWikiStatus snapshot-vs-event race (CodeRabbit follow-up) ([f3dd907](https://github.com/equationalapplications/curated-thoughts/commit/f3dd9071fc4fafa6f9a8ab7fa9f321a7c033a25f))

## [2.12.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.12.0...v2.12.1) (2026-09-16)

### Bug Fixes

* **deps:** align tauri-plugin-notification crate to 2.4.0 with the npm package ([4cae6e6](https://github.com/equationalapplications/curated-thoughts/commit/4cae6e6bfb67579477885b5e67c0213a55cf19f7)), closes [#209](https://github.com/equationalapplications/curated-thoughts/issues/209) [post-#215](https://github.com/equationalapplications/post-/issues/215)

## [2.12.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.11.0...v2.12.0) (2026-09-16)

### Features

* **db:** capture replica obligations before a restore overwrites brain.db ([6885493](https://github.com/equationalapplications/curated-thoughts/commit/6885493a1107a47df1819420eb047faaa5e8f201))
* **db:** clear the knowledge layer on vault switch ([#213](https://github.com/equationalapplications/curated-thoughts/issues/213)) ([251d04d](https://github.com/equationalapplications/curated-thoughts/commit/251d04dccbc64d0ae3ff3950498258a61a651576)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **db:** sync the replica across a backup restore ([d683082](https://github.com/equationalapplications/curated-thoughts/commit/d6830820346994942b732fe380c9f008184afcd7))
* **ui:** confirm before a vault switch destroys the knowledge base ([4365d36](https://github.com/equationalapplications/curated-thoughts/commit/4365d367d83448bf117eebff194e67d99e2c8cac))
* **vault:** run the restore-path replica sync, crash-safe ([2ab459c](https://github.com/equationalapplications/curated-thoughts/commit/2ab459cba6f012a136b095b2bf42938a423b4b74))

### Bug Fixes

* **db:** chunk delete_librarian_evidence past SQLite's variable limit ([8f17d3c](https://github.com/equationalapplications/curated-thoughts/commit/8f17d3c904c207c4c78bf08100363bdf68f9c390))
* **vault:** keep the outgoing WAL, gate crash recovery on an install marker ([faab4fc](https://github.com/equationalapplications/curated-thoughts/commit/faab4fc79fb71a5bb3fff44224b35bf15c81e0a2)), closes [#215](https://github.com/equationalapplications/curated-thoughts/issues/215)
* **vault:** make the restore path crash-safe and its capture install-gated ([b2c37e7](https://github.com/equationalapplications/curated-thoughts/commit/b2c37e7b7655c3706cdf4fe1a1fd6e7ae3deacb7)), closes [#215](https://github.com/equationalapplications/curated-thoughts/issues/215) [#213](https://github.com/equationalapplications/curated-thoughts/issues/213)

## [2.11.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.10.2...v2.11.0) (2026-09-15)

### Features

* **ct:** proposals show lists deleted sources ([c2510de](https://github.com/equationalapplications/curated-thoughts/commit/c2510de4923d1b1d16a7e8ec912175be011c5110)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **db:** delete_document records pending-proposal provenance in the caller's tx ([c8e929c](https://github.com/equationalapplications/curated-thoughts/commit/c8e929cdc7e9f530ad87d0e78d6224ffb186758f)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **db:** V23 deleted-source provenance table, never stamped past V22 ([2f09f18](https://github.com/equationalapplications/curated-thoughts/commit/2f09f183306381bdffdf75f4bd6117d004bf5861)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **proposals:** supersede a stranded proposal when its deleted trigger's bytes reappear ([77e5d76](https://github.com/equationalapplications/curated-thoughts/commit/77e5d768d03ba3110852015ea94a78ca05016385)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **review:** mark deleted and stranded sources in the Review desk ([ed35698](https://github.com/equationalapplications/curated-thoughts/commit/ed356981d129875e2c691e666935f0f2ad03d1d7)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **review:** surface deleted sources on proposals, review queue and commit label ([bffa076](https://github.com/equationalapplications/curated-thoughts/commit/bffa0760e74b0e6873ee40f80f8d36ce86ddba90)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)

### Bug Fixes

* **#211:** PR [#214](https://github.com/equationalapplications/curated-thoughts/issues/214) review wave — a11y header, watcher backup dir, stranded feedback ([d6e3deb](https://github.com/equationalapplications/curated-thoughts/commit/d6e3deb4a81b72d524acb63874f7ae02dec4496d)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211) [#186](https://github.com/equationalapplications/curated-thoughts/issues/186) [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **a11y:** regenerate docs/a11y/index.css for the [#211](https://github.com/equationalapplications/curated-thoughts/issues/211) review-desk markers ([92e3ea6](https://github.com/equationalapplications/curated-thoughts/commit/92e3ea6fa4e07beea2fe1a2df0177330434ce060))
* **ct:** review card shows deleted sources and the stranded warning ([3e5b022](https://github.com/equationalapplications/curated-thoughts/commit/3e5b022e7a4cff1885ce003fc6ae89bcd322099b)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **queue:** record deleted sources on watcher Remove and vanished-file deletes ([001d69f](https://github.com/equationalapplications/curated-thoughts/commit/001d69f05b05b76e86e55eb3cf63b5a486463ed1)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **reconcile:** record deleted sources on vanished, excluded and .brain purges ([f6dcc71](https://github.com/equationalapplications/curated-thoughts/commit/f6dcc7133a6155592207bdd3065e214a4a1998de)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **reconcile:** startup excluded-row purge records deleted sources in one tx ([44d2297](https://github.com/equationalapplications/curated-thoughts/commit/44d22971620944b56a23ac23d8990a475f7864e5)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **tools:** migrate at the ct watch startup probe so deletes work on pre-V23 brains ([0791315](https://github.com/equationalapplications/curated-thoughts/commit/079131565a8e39c13dbebfe895f40c5ea46cd30f)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211)
* **vault:** keep pending proposals stranded with provenance on no-restore switch ([bbbcbea](https://github.com/equationalapplications/curated-thoughts/commit/bbbcbea857a64d621f53b8995a104e73686fdeef)), closes [#211](https://github.com/equationalapplications/curated-thoughts/issues/211) [#213](https://github.com/equationalapplications/curated-thoughts/issues/213)

## [2.10.2](https://github.com/equationalapplications/curated-thoughts/compare/v2.10.1...v2.10.2) (2026-09-15)

### Bug Fixes

* **watch:** gate enqueue_vault_event staging by ingestable extension ([#203](https://github.com/equationalapplications/curated-thoughts/issues/203)) ([fd3495e](https://github.com/equationalapplications/curated-thoughts/commit/fd3495ef38fdde93e3479ef1a944a10433a3eff3))

## [2.10.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.10.0...v2.10.1) (2026-09-11)

### Bug Fixes

* **db:** v22 review feedback — chars, rootless skip, drop step 1 ([6627619](https://github.com/equationalapplications/curated-thoughts/commit/6627619c6cd5308c7795e4a211afb606defb588f))
* **watcher:** unify documents.path on the virtual form (issue [#204](https://github.com/equationalapplications/curated-thoughts/issues/204)) ([0941c36](https://github.com/equationalapplications/curated-thoughts/commit/0941c36ddd10695b04d8f11789657a536cfec96e))

## [2.10.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.9.0...v2.10.0) (2026-09-10)

### Features

* **walk:** add .brain to EXCLUDED_DIRS with shared exclusion predicates ([12f4ca6](https://github.com/equationalapplications/curated-thoughts/commit/12f4ca60d212d3c7e9c50aa3ee47bef9da31d826))

### Bug Fixes

* **desktop:** self-heal excluded-dir rows on startup ([32b136a](https://github.com/equationalapplications/curated-thoughts/commit/32b136ab893052659ca45dc4ffe7e1601ee96ea1))
* **reconcile:** delete excluded-dir rows before rename detection ([f4dac80](https://github.com/equationalapplications/curated-thoughts/commit/f4dac807ad795612517086c706d7b63fb1214328))
* **reconcile:** purge .brain rows on an empty walk, nothing else ([153eecc](https://github.com/equationalapplications/curated-thoughts/commit/153eecc828eb94807d095db059d0ee94a7556dc2))
* **walk:** report excluded-name symlinks as Denied instead of skipping ([8d02be0](https://github.com/equationalapplications/curated-thoughts/commit/8d02be09e37c17c87368268f2653298dc5652a4d))
* **watch:** clippy/fmt cleanup for brain-dir-exclusion PR ([d42bba0](https://github.com/equationalapplications/curated-thoughts/commit/d42bba04e65a6c0c1a2e58ca445dfd37e6f37e7e))
* **watch:** gate .brain and excluded dirs in enqueue_vault_event ([05a967b](https://github.com/equationalapplications/curated-thoughts/commit/05a967b37c1acda0e953452baf2380124e3fd753))

## [2.9.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.8.0...v2.9.0) (2026-09-10)

### Features

* **cli:** ct proposals review + evidence-rendering show + folder-rule gate test (hvg) ([daa60be](https://github.com/equationalapplications/curated-thoughts/commit/daa60be8b0c17ff72144226224dd08d8d64e1c2e))
* **db:** migration V21 — curated_proposals.reviewed_by (hvg) ([64b2979](https://github.com/equationalapplications/curated-thoughts/commit/64b297934f517b7dd60d57e2364a3377b5708122))
* **db:** reviewed_by in ResolveOptions + in-transaction pending guard (hvg) ([758100e](https://github.com/equationalapplications/curated-thoughts/commit/758100e2bc91bb4d67319faa5b0d592506a695c9))
* **db:** shared proposals review core (hvg) ([eabbf57](https://github.com/equationalapplications/curated-thoughts/commit/eabbf57ee12e0817ac84e8bc0a33278f9ef7d99d))
* **mcp:** curated_proposals_list + curated_proposal_decide (hvg) ([120bba4](https://github.com/equationalapplications/curated-thoughts/commit/120bba48073527a7cf78bfbb5d926474451b8920))

### Bug Fixes

* **cli:** make review-loop skip advance past skipped proposals + review fixes (hvg) ([db7bbdc](https://github.com/equationalapplications/curated-thoughts/commit/db7bbdc769492910bb87b87ee8f5aa0f70e46bd5))
* **hvg:** address 8 verified findings from /code-review; push back on 2 ([8422909](https://github.com/equationalapplications/curated-thoughts/commit/842290972a8ee51c48b7576aa998eba7c87acb24))
* **hvg:** CI tool-list gate + CodeRabbit review wave (PR [#201](https://github.com/equationalapplications/curated-thoughts/issues/201)) ([a0f22ea](https://github.com/equationalapplications/curated-thoughts/commit/a0f22ea20d6139fd77721fa168c46388e83ff186))
* **hvg:** final review wave — V20 recovery-pending semantics, shell rollback, item-less reject un-wedged ([b5e8da6](https://github.com/equationalapplications/curated-thoughts/commit/b5e8da6a1551fb09ef7d342e5e368dc7eb6f296e)), closes [#132](https://github.com/equationalapplications/curated-thoughts/issues/132)
* **mcp:** decide approve echoes true outcome status, not hardcoded 'approved' (hvg whole-branch F1) ([f895119](https://github.com/equationalapplications/curated-thoughts/commit/f895119ebff7322b54801f5ec6fbdc86b0b4f692))

## [2.8.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.7.0...v2.8.0) (2026-09-10)

### Features

* **cli:** ct evidence regrade — idempotent manual V20 recovery ([#186](https://github.com/equationalapplications/curated-thoughts/issues/186) §2.4) ([8854c4b](https://github.com/equationalapplications/curated-thoughts/commit/8854c4b1212b5a31097c2e1116061ad000e6d279))
* **commit:** phase2 insert-time skip+log gate for unanchored fact_add ([1b2acda](https://github.com/equationalapplications/curated-thoughts/commit/1b2acda84dfe22aeb5cbb45acc0aa243cab6a014))
* **db:** evidence_regrade module with re-grade, export, gated purge ([#186](https://github.com/equationalapplications/curated-thoughts/issues/186) §2.4) ([6b87f0d](https://github.com/equationalapplications/curated-thoughts/commit/6b87f0df784dff2d2655e6f6448038b95634222f))
* **db:** MIGRATION_V20 gate — one-pass re-grade, stamp, pins ([#186](https://github.com/equationalapplications/curated-thoughts/issues/186) §2.4) ([86561a2](https://github.com/equationalapplications/curated-thoughts/commit/86561a2468ba1850dc0085526afb23643c72bdb5))
* **db:** revert phase1 unanchored heal carve-out ([#186](https://github.com/equationalapplications/curated-thoughts/issues/186) §2.3) ([06f8449](https://github.com/equationalapplications/curated-thoughts/commit/06f84490d78c454d059c5a1ef3bb6ab03f44baf7))

### Bug Fixes

* **commit:** review round-1 fixes for phase2 skip gate ([19138d6](https://github.com/equationalapplications/curated-thoughts/commit/19138d61f86fae41ec8717b727158763dd7160f1))
* **db:** final-review fixes — fail-safe export errors, degenerate-none guard, export-dir name ([39f4139](https://github.com/equationalapplications/curated-thoughts/commit/39f4139a687d9a9cfefac43c8f4ca461729fe091))

## [2.7.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.6.2...v2.7.0) (2026-09-09)

### Features

* **mcp:** entityId optional + cross-partition mode docs + wiki_search steer fix ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190)) ([6887914](https://github.com/equationalapplications/curated-thoughts/commit/6887914c2b8e2f307d115d8cbcee450b4dbe3441))
* **wiki-graph:** cross-partition walker — ranking, cap 8, per-partition gating, node stamping, Both-mode fan-out ([c24a085](https://github.com/equationalapplications/curated-thoughts/commit/c24a0855c78b027ec5b1d295403992d55f11b2d5)), closes [#190](https://github.com/equationalapplications/curated-thoughts/issues/190)
* **wiki-graph:** Option entity_id dispatch + scoped characterization + entry-space error contract ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190)) ([cfb792f](https://github.com/equationalapplications/curated-thoughts/commit/cfb792ffbe0e699316436c5c470d75774ad92066))

### Bug Fixes

* **review:** CodeRabbit wave 1 — 4-field edge_keys (partition-distinct triples) + two-id wiki_search description ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190)) ([9c347f0](https://github.com/equationalapplications/curated-thoughts/commit/9c347f090a83526886cc4897f730d27ded344922))
* **review:** CodeRabbit wave 2 — pre-rank per-partition dedup + empty-manifest ungated alignment ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190)) ([eb9c0d2](https://github.com/equationalapplications/curated-thoughts/commit/eb9c0d28809781aac77686d483d61f7f81d50e9b))
* **review:** correct description escaping to rust convention (1 backslash + quote) ([4b3e43c](https://github.com/equationalapplications/curated-thoughts/commit/4b3e43c29be4b7db96cd0bd39d3475a200dff811))
* **wiki-graph:** dedup self-loop edges in cross-partition Both mode ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190) final review) ([7f263e9](https://github.com/equationalapplications/curated-thoughts/commit/7f263e99e52cc68b5ec775eb1a9aa65a1c43d89b))
* **wiki-graph:** resolve cross-partition gate through the shared cascade ([#190](https://github.com/equationalapplications/curated-thoughts/issues/190)) ([0b588b3](https://github.com/equationalapplications/curated-thoughts/commit/0b588b354187e0df245d8be6d696c59a869d8009)), closes [#197](https://github.com/equationalapplications/curated-thoughts/issues/197) [#158](https://github.com/equationalapplications/curated-thoughts/issues/158)

## [2.6.2](https://github.com/equationalapplications/curated-thoughts/compare/v2.6.1...v2.6.2) (2026-09-08)

### Bug Fixes

* **edges:** guard the bundle import path against dead endpoints ([275203d](https://github.com/equationalapplications/curated-thoughts/commit/275203d142e4de94889cbd0b90b685d49c102148)), closes [#193](https://github.com/equationalapplications/curated-thoughts/issues/193)
* **edges:** refuse a dead `self` edge endpoint ([673adca](https://github.com/equationalapplications/curated-thoughts/commit/673adca507bb87931ec06874c41b4b01ed40299b))
* **edges:** refuse dead edge endpoints; declare pnpm workspace root ([8a65b5c](https://github.com/equationalapplications/curated-thoughts/commit/8a65b5cdb817384f5bcaf386fd44a86b29b160b2)), closes [#192](https://github.com/equationalapplications/curated-thoughts/issues/192) [#189](https://github.com/equationalapplications/curated-thoughts/issues/189)

## [2.6.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.6.0...v2.6.1) (2026-09-08)

### Bug Fixes

* **#189,#191:** close review gaps in the edge writer wave ([8b75953](https://github.com/equationalapplications/curated-thoughts/commit/8b75953e590500ac822969f8a749c41f679afbb3)), closes [#192](https://github.com/equationalapplications/curated-thoughts/issues/192) [#189](https://github.com/equationalapplications/curated-thoughts/issues/189)
* **#189:** drop same-name curated endpoint pairs ([0e97ca6](https://github.com/equationalapplications/curated-thoughts/commit/0e97ca6f4c15d94a7f11713e5e6f1686c5caa236)), closes [#189](https://github.com/equationalapplications/curated-thoughts/issues/189)
* **#189:** write the manifest's canonical edge_type spelling ([fd6a71c](https://github.com/equationalapplications/curated-thoughts/commit/fd6a71cf5b44aafc84f0d9060dc9ec59e7441e9a)), closes [#189](https://github.com/equationalapplications/curated-thoughts/issues/189)
* **#191:** normalize_epoch_ms read guard for edge timestamps ([b55d5b3](https://github.com/equationalapplications/curated-thoughts/commit/b55d5b39d0a99375af1db2bdc3ce3cc5072b206a)), closes [#191](https://github.com/equationalapplications/curated-thoughts/issues/191)
* **#191:** tighten V19 idempotency claim and add tiny-value test ([c8c2211](https://github.com/equationalapplications/curated-thoughts/commit/c8c2211be2799edb68db389382f2f8f99c6428e7)), closes [#191](https://github.com/equationalapplications/curated-thoughts/issues/191)
* **#191:** V19 repairs seconds-epoch llm_wiki_edges.created_at ([089440c](https://github.com/equationalapplications/curated-thoughts/commit/089440c64c2e513fe7080f7ffe6c22233c5ebc36)), closes [#191](https://github.com/equationalapplications/curated-thoughts/issues/191)
* **#191:** write llm_wiki_edges.created_at in milliseconds ([b9af291](https://github.com/equationalapplications/curated-thoughts/commit/b9af2916b8c1070b40ef7c4e3b115aa041e6a09c)), closes [#191](https://github.com/equationalapplications/curated-thoughts/issues/191)

## [2.6.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.5.1...v2.6.0) (2026-09-06)

### Features

* **bundle:** carry librarian_evidence through export and apply ([f3e0214](https://github.com/equationalapplications/curated-thoughts/commit/f3e0214e329b589e0b485e6eb28d732f99d614b5))
* **commit:** write librarian token + evidence row in one transaction ([a1f5fae](https://github.com/equationalapplications/curated-thoughts/commit/a1f5fae938d8458a4c4129d9bf5d659ebac68949))
* **db:** [#186](https://github.com/equationalapplications/curated-thoughts/issues/186) repair census with token-shape detection ([8d48733](https://github.com/equationalapplications/curated-thoughts/commit/8d48733b4062adf4297b4ea4bee8ddaaf9d29e00))
* **db:** [#186](https://github.com/equationalapplications/curated-thoughts/issues/186) repair with outbox-first, valid-JSON and two extraction paths ([f149408](https://github.com/equationalapplications/curated-thoughts/commit/f14940817c4ac1ffff53f9e60019ccdfdb48c7e5))
* **db:** backup export + brain-complete gate, wire repair into V18 ([1943477](https://github.com/equationalapplications/curated-thoughts/commit/1943477928e43dc490f1edbc4357419e43972a89))
* **db:** librarian source_ref token + evidence-row helpers ([f19a690](https://github.com/equationalapplications/curated-thoughts/commit/f19a690dea885ad3237d801eab9b63a7fc840b9c))
* **db:** route provenance and grounding through librarian_evidence ([9649f55](https://github.com/equationalapplications/curated-thoughts/commit/9649f55874b50d7cddd3c4e091196f21547836ae))
* **db:** V18 librarian_evidence table with json_valid guardrail ([7efb48b](https://github.com/equationalapplications/curated-thoughts/commit/7efb48b5866e0725534cb1f8df947368f6b2710a))

### Bug Fixes

* **#186:** CodeRabbit review wave — 8 edge cases across probe, heal, and V18 repair ([fccc707](https://github.com/equationalapplications/curated-thoughts/commit/fccc707fc2980894b5cd6562e9a2cf0ccb1c1d90)), closes [#186](https://github.com/equationalapplications/curated-thoughts/issues/186) [#158](https://github.com/equationalapplications/curated-thoughts/issues/158)
* **#186:** review round 3 — enforce per-row backup invariant before orphan deletion ([2eb8aa8](https://github.com/equationalapplications/curated-thoughts/commit/2eb8aa8fe269322309bcea419f4dfbd00bb2d376)), closes [#186](https://github.com/equationalapplications/curated-thoughts/issues/186)
* **#186:** review round 4 — strict token routing at every source_ref branch ([9a3e1e3](https://github.com/equationalapplications/curated-thoughts/commit/9a3e1e3119da7b33d99d4e06ea29635f74e492d2)), closes [#186](https://github.com/equationalapplications/curated-thoughts/issues/186)
* **#186:** review round 5 — 10-finding fix wave from the deep self-review ([aec3d2e](https://github.com/equationalapplications/curated-thoughts/commit/aec3d2e833b835f5b9ed0eb424d7f39bc890ab15)), closes [#132](https://github.com/equationalapplications/curated-thoughts/issues/132)
* **db:** final-review fixes — real-shape content_hash extraction, unanchored computation, bundle ref normalization ([5582f2c](https://github.com/equationalapplications/curated-thoughts/commit/5582f2c78f502232cd97a3404f7a7c614242cdfa))
* **db:** make V18 repair-skip warning honest about non-rerun ([1c4d09e](https://github.com/equationalapplications/curated-thoughts/commit/1c4d09e8f7f282370b434b001258e556cfaa6a17))
* **db:** pair librarian_evidence deletes with every entry hard-delete ([0c4bc54](https://github.com/equationalapplications/curated-thoughts/commit/0c4bc547e4d9a69e5636dbb68404387e952e4cbf))
* **db:** pin lib-tier schema watermark tests at 18 (V18 follow-up) ([4ec26a4](https://github.com/equationalapplications/curated-thoughts/commit/4ec26a4ddf5855a5a12421e0e8bd4231d45ebb26))
* **graph:** revive get_chunk_ids_for_wiki_entry via librarian_evidence ([6d30dfa](https://github.com/equationalapplications/curated-thoughts/commit/6d30dfa6a7a0d87a3c9236efc92c47d01950fda8))
* **test:** degrade engine probe version read to unknown without pnpm ([94ca593](https://github.com/equationalapplications/curated-thoughts/commit/94ca593166b8fabc1a567f99f64d5f6c8fe9db27))

## [2.5.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.5.0...v2.5.1) (2026-09-06)

### Bug Fixes

* **bridge:** explicit curated_* capability gate in dispatch (defense in depth over sentinel path) ([bac24e9](https://github.com/equationalapplications/curated-thoughts/commit/bac24e9795cec7e4e7227585bb608ee86ddde3c5))
* **bridge:** point cloud bridge ctx at sentinel db_path so curated tools fail closed (hotfix for [#185](https://github.com/equationalapplications/curated-thoughts/issues/185)) ([4b18fd8](https://github.com/equationalapplications/curated-thoughts/commit/4b18fd82344d772b7c4a9ed3753475d48a924db2))

## [2.5.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.4.3...v2.5.0) (2026-09-06)

### Features

* **mcp:** curated read dispatchers (recall/get_entry/search_code) ([9f2783e](https://github.com/equationalapplications/curated-thoughts/commit/9f2783e699d492b36fbc7b263f39cae75d6d1fdd))
* **mcp:** curated wisdom write tools via db::wisdom core (fail-closed audit) ([e1fe838](https://github.com/equationalapplications/curated-thoughts/commit/e1fe838445f1b3974df006853f84cf1962defaf4))
* **mcp:** expose curated memory CRUD tools on the main MCP server ([305aabf](https://github.com/equationalapplications/curated-thoughts/commit/305aabf07708902eaec9346a6ba93fdfa370961f))
* **mcp:** lazy read-write brain connection for memory tools ([f5aebb3](https://github.com/equationalapplications/curated-thoughts/commit/f5aebb3be816a0c2a5c0bdb7618d6e5183458f21))
* **mcp:** port curated memory read helpers into tool_dispatch ([8af9dab](https://github.com/equationalapplications/curated-thoughts/commit/8af9dab3d04e1813e733a1bac4cb8839460176d7))

### Bug Fixes

* **mcp:** atomic wisdom+audit transactions, accurate tool descriptions, padded test vectors ([778ac07](https://github.com/equationalapplications/curated-thoughts/commit/778ac075990a87ad32827dd75bf6a07902214549))
* **mcp:** move wisdom embedding precompute off the tokio worker thread ([fd03b73](https://github.com/equationalapplications/curated-thoughts/commit/fd03b73026fef6c49833e0a68c01ae4e67ad38e8)), closes [#185](https://github.com/equationalapplications/curated-thoughts/issues/185)
* **tests:** add db_path/rw_conn to cloud_bridge_integration context literal (Task 4 ripple) ([29f0522](https://github.com/equationalapplications/curated-thoughts/commit/29f052201132bf5337e7d5f592357c6a87c7457c))
* **tests:** seed curated integration fixture with raw vector blobs ([a444de8](https://github.com/equationalapplications/curated-thoughts/commit/a444de81e6e30a32dbc677989943775d063a68d3))

## [2.4.3](https://github.com/equationalapplications/curated-thoughts/compare/v2.4.2...v2.4.3) (2026-09-04)

### Bug Fixes

* **tests:** bind TempDir handles and tighten live-brain guard opt-out ([b8292d2](https://github.com/equationalapplications/curated-thoughts/commit/b8292d22778a9e810ccd801ea68ea14272a732de))

## [2.4.2](https://github.com/equationalapplications/curated-thoughts/compare/v2.4.1...v2.4.2) (2026-09-04)

### Bug Fixes

* **config:** config setters never clobber a config that fails strict load ([97de7e7](https://github.com/equationalapplications/curated-thoughts/commit/97de7e710e0eae8aa80fdfe854c3d345ab0f035c)), closes [#178](https://github.com/equationalapplications/curated-thoughts/issues/178) [#172](https://github.com/equationalapplications/curated-thoughts/issues/172) [#178](https://github.com/equationalapplications/curated-thoughts/issues/178)

## [2.4.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.4.0...v2.4.1) (2026-09-04)

### Bug Fixes

* **ci:** run the clippy step after the placeholder sidecar step ([dbebd7d](https://github.com/equationalapplications/curated-thoughts/commit/dbebd7d541c388c62b1acaff06a59f55f908daa4))

## [2.4.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.3.0...v2.4.0) (2026-09-04)

### Features

* **walk:** exclude editor temp files ([1fa31fb](https://github.com/equationalapplications/curated-thoughts/commit/1fa31fb7b4ccec188123995e15a27fc3eb017b2e))

### Bug Fixes

* **watch:** apply the walker's exclusion filter in enqueue_vault_event ([ee21b5f](https://github.com/equationalapplications/curated-thoughts/commit/ee21b5f5edb8666f5f5cdf99f43153d60b1935e4))
* **watch:** run deletes before the temp-file exclusion check ([727fe2e](https://github.com/equationalapplications/curated-thoughts/commit/727fe2e1b5f129fcab7cce5c361b135e8b21d12f))
* **watch:** treat a vanished file as a delete rather than an error ([b3ac354](https://github.com/equationalapplications/curated-thoughts/commit/b3ac35441328dc825a977afdc056ea9a102836a3))

## [2.3.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.2.1...v2.3.0) (2026-09-04)

### Features

* **ct:** reconcile the vault before ingesting ([939d925](https://github.com/equationalapplications/curated-thoughts/commit/939d9250ff9611b9fd79897262c010ffd42dd305)), closes [#159](https://github.com/equationalapplications/curated-thoughts/issues/159)
* **reconcile:** diff documents against the vault walk ([8e2d4d4](https://github.com/equationalapplications/curated-thoughts/commit/8e2d4d4cd84ca7386d3f75e44906c4b09d0ebd21)), closes [#159](https://github.com/equationalapplications/curated-thoughts/issues/159)

## [2.2.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.2.0...v2.2.1) (2026-09-04)

### Bug Fixes

* **embed:** fail startup rather than falling back to a local profile ([2c945a1](https://github.com/equationalapplications/curated-thoughts/commit/2c945a123263a3885205a8c1c65dea8e957622fb))
* **embed:** resolve embed profile before vault recovery rewrites config ([9c66cfa](https://github.com/equationalapplications/curated-thoughts/commit/9c66cfaf0c914b8116efa82b1cb3f8006a978371))

## [2.2.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.1.0...v2.2.0) (2026-09-04)

### Features

* **wiki:** sweep off-manifest edges and surface gate fail-open ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([a333c7a](https://github.com/equationalapplications/curated-thoughts/commit/a333c7ad2387b5c702e0fca84fb0fc245a3f72ca))

### Bug Fixes

* **commit:** make strict-vocabulary resolver fall back to tier_fact on first miss ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([b4feb6e](https://github.com/equationalapplications/curated-thoughts/commit/b4feb6e46660ac7ad10c3fed112b49f2a315749b))
* **db:** compose purge_off_manifest_edges inside a caller transaction ([6df0b88](https://github.com/equationalapplications/curated-thoughts/commit/6df0b889a060cd241251e83b157e0cd67dd3d06c)), closes [#171](https://github.com/equationalapplications/curated-thoughts/issues/171)
* **librarian:** constrain edge extraction to the declared ontology vocabulary ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([e2441e6](https://github.com/equationalapplications/curated-thoughts/commit/e2441e6caa4036e909b8ada9ba2c46fe71352d9f))
* **librarian:** resolve edge vocabulary per synthesis candidate target ([61d5886](https://github.com/equationalapplications/curated-thoughts/commit/61d588699d1fb7d62cd6ff754646184abbe5cb27)), closes [#171](https://github.com/equationalapplications/curated-thoughts/issues/171)
* **librarian:** resolve ontology manifest via partition fallback in synthesis prompt ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([5c4e124](https://github.com/equationalapplications/curated-thoughts/commit/5c4e124a7091d2f236d7e95ee0a5a73c483b0b73))
* **wiki_graph:** gate wiki_context walk per seed entity vocabulary ([926cb04](https://github.com/equationalapplications/curated-thoughts/commit/926cb04917359fb659130c6e165afff0f5b70361)), closes [#171](https://github.com/equationalapplications/curated-thoughts/issues/171)
* **wiki:** filter off-manifest edges out of strict-ontology traversal ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([8ea49f7](https://github.com/equationalapplications/curated-thoughts/commit/8ea49f7232ec15c78399117391c4c5b7a355aeb4))
* **wiki:** wire sweep trigger, gate read paths, and resolve latent ([#158](https://github.com/equationalapplications/curated-thoughts/issues/158)) ([c6c0b0e](https://github.com/equationalapplications/curated-thoughts/commit/c6c0b0e6a3dadc57b43f98a9b098e854dabcaafe)), closes [#171](https://github.com/equationalapplications/curated-thoughts/issues/171)

## [2.1.0](https://github.com/equationalapplications/curated-thoughts/compare/v2.0.2...v2.1.0) (2026-09-04)

### Features

* **ct:** add anchored source_ref prefix resolver ([#163](https://github.com/equationalapplications/curated-thoughts/issues/163)) ([3e18612](https://github.com/equationalapplications/curated-thoughts/commit/3e186120ca81e5074094c14a0ace7c1411bbc13a))
* **ct:** add wiki_forget_cmd delegating to forget_entries_by_source_refs ([#163](https://github.com/equationalapplications/curated-thoughts/issues/163)) ([f49633e](https://github.com/equationalapplications/curated-thoughts/commit/f49633e0b0c6d65af40098c087909d62405b1b64))
* **ct:** wire wiki forget subcommand ([#163](https://github.com/equationalapplications/curated-thoughts/issues/163)) ([7a99969](https://github.com/equationalapplications/curated-thoughts/commit/7a999696e030a9bb385ab837f83153112a868861)), closes [r#ref](https://github.com/equationalapplications/r/issues/ref)
* **db:** warn at startup on JSON-shaped malformed source_refs ([#162](https://github.com/equationalapplications/curated-thoughts/issues/162)) ([5aeb6d9](https://github.com/equationalapplications/curated-thoughts/commit/5aeb6d90ca11567b8c97a1b973c391db8a266753)), closes [#99](https://github.com/equationalapplications/curated-thoughts/issues/99)
* **tier_backfill:** report rows skipped for malformed source_ref ([#162](https://github.com/equationalapplications/curated-thoughts/issues/162)) ([e7b0b1f](https://github.com/equationalapplications/curated-thoughts/commit/e7b0b1f02428cb9edb62127b9ad556656ce043cb))

## [2.0.2](https://github.com/equationalapplications/curated-thoughts/compare/v2.0.1...v2.0.2) (2026-09-04)

### Bug Fixes

* **release:** pin changelog preset to v9 to match writer@8 ([9ef9698](https://github.com/equationalapplications/curated-thoughts/commit/9ef9698fee4af194bb85d751e6c9656741c567c9)), closes [#155](https://github.com/equationalapplications/curated-thoughts/issues/155)
* **release:** repoint version tooling and docs at the workspace root ([14a26eb](https://github.com/equationalapplications/curated-thoughts/commit/14a26eb7cb51422eb9f11cfa08736359c9d076a4))

## [2.0.1](https://github.com/equationalapplications/curated-thoughts/compare/v2.0.0...v2.0.1) (2026-09-03)

### Bug Fixes

* **release:** release major on breaking changes ([ca0279e](https://github.com/equationalapplications/curated-thoughts/commit/ca0279e8cd1fabb5f2cc1e276c1901dfdccb6a93)), closes [#160](https://github.com/equationalapplications/curated-thoughts/issues/160)

## [2.0.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.8...v2.0.0) (2026-09-03)

### ⚠ BREAKING CHANGES

* **spec:** rule fix split out as issue #160: it changes
version-numbering behavior for every release. Spec's matrix omits
breaking rows so CI stays green until that lands atomically.

Refs #160.

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01Pbep1BCTiwwpfnpcQfYR9T

### Documentation

* **spec:** release-toolchain guard (CI smoke test + dependabot grouping) ([aed4b9c](https://github.com/equationalapplications/curated-thoughts/commit/aed4b9ccdc6823c759abcf5687007c5a17c81b23)), closes [#155](https://github.com/equationalapplications/curated-thoughts/issues/155)

## [1.42.8](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.7...v1.42.8) (2026-09-03)

### Bug Fixes

* **vault:** bootstrap writable subdirs when allowlist is empty ([#119](https://github.com/equationalapplications/curated-thoughts/issues/119)) ([cbcf39c](https://github.com/equationalapplications/curated-thoughts/commit/cbcf39c87ffd62cd1009efe8523932742757c51e))

## [1.42.7](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.6...v1.42.7) (2026-09-03)

### Bug Fixes

* **test:** gate ingest_document_command_tests behind test-utils feature ([099a74b](https://github.com/equationalapplications/curated-thoughts/commit/099a74bcdb00d5563fddb7e970563496a8301f23))

## [1.42.6](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.5...v1.42.6) (2026-09-03)

### Bug Fixes

* **test:** use nonexistent vault in empty-link regression; fix MD018 in spec (CodeRabbit, PR [#150](https://github.com/equationalapplications/curated-thoughts/issues/150)) ([4d51cfd](https://github.com/equationalapplications/curated-thoughts/commit/4d51cfd78f5c7ee9d48a96199bbd487dbed465c1))
* **tools,config:** preserve lock error sources and bound diagnostic truncation cost (Copilot follow-ups on [#147](https://github.com/equationalapplications/curated-thoughts/issues/147)/[#148](https://github.com/equationalapplications/curated-thoughts/issues/148)) ([587a6dd](https://github.com/equationalapplications/curated-thoughts/commit/587a6dd9fce731c67805ebd5ac6e93be7cc35960))
* **vault:** reject empty and whitespace-only links at classify and predicate boundaries (issue [#143](https://github.com/equationalapplications/curated-thoughts/issues/143)) ([db3cc49](https://github.com/equationalapplications/curated-thoughts/commit/db3cc493bcd0c5e56537d66fb31ab03ccc7a2373))

## [1.42.5](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.4...v1.42.5) (2026-09-03)

### Bug Fixes

* **config:** reject non-vault-relative TrustedLink::link at the load boundary (issue [#140](https://github.com/equationalapplications/curated-thoughts/issues/140)) ([2b8aee3](https://github.com/equationalapplications/curated-thoughts/commit/2b8aee378fad05e24f3c2d3f413f7469b33477eb)), closes [#144](https://github.com/equationalapplications/curated-thoughts/issues/144)
* **lock:** distinguish WouldBlock from real I/O errors in vault lock diagnostics (issue [#146](https://github.com/equationalapplications/curated-thoughts/issues/146)) ([7f79f0e](https://github.com/equationalapplications/curated-thoughts/commit/7f79f0ecf1d49f435df079b317125e394e8864fd))

## [1.42.4](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.3...v1.42.4) (2026-09-03)

### Bug Fixes

* **tools:** ct trust uses shared vault-relative predicate; redact helper errors (issue [#142](https://github.com/equationalapplications/curated-thoughts/issues/142)) ([61404e3](https://github.com/equationalapplications/curated-thoughts/commit/61404e3dac94412b632878982d32e40fb6d1e701))
* **tools:** migrate VaultLock to fs4 1.x try_lock API (unification regression from PR [#110](https://github.com/equationalapplications/curated-thoughts/issues/110)) ([f5e6dc6](https://github.com/equationalapplications/curated-thoughts/commit/f5e6dc661987437bc1c191f16a9acf1ea294be51))
* **vault:** refuse non-vault-relative links in approve_into (issue [#142](https://github.com/equationalapplications/curated-thoughts/issues/142)) ([9326496](https://github.com/equationalapplications/curated-thoughts/commit/9326496aee575df78b5c33c4fbd4dfae0d99cbbb))
* **vault:** reject ParentDir traversal in is_vault_relative_link (CodeRabbit, PR [#144](https://github.com/equationalapplications/curated-thoughts/issues/144)) ([0ed629b](https://github.com/equationalapplications/curated-thoughts/commit/0ed629b7571636f8e011fc13f676985c98658116))

## [1.42.3](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.2...v1.42.3) (2026-09-03)

### Bug Fixes

* **watcher:** migrate to fs4 1.x try_lock for the vault lock ([390d6e7](https://github.com/equationalapplications/curated-thoughts/commit/390d6e7be4a5319955cacd0cf533417d6cfda921)), closes [#96](https://github.com/equationalapplications/curated-thoughts/issues/96)

## [1.42.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.1...v1.42.2) (2026-09-02)

### Bug Fixes

* **ct:** redact home paths at all three ct trust print sites ([88e79ce](https://github.com/equationalapplications/curated-thoughts/commit/88e79cebcbb99f88c1a7ec38c8f37dc5df806343)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#124](https://github.com/equationalapplications/curated-thoughts/issues/124) [#140](https://github.com/equationalapplications/curated-thoughts/issues/140) [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#140](https://github.com/equationalapplications/curated-thoughts/issues/140)
* **lock:** do not truncate a symlinked vault lockfile ([66b3392](https://github.com/equationalapplications/curated-thoughts/commit/66b3392a4c93adefe8761fa610909c323ebb00d0)), closes [#141](https://github.com/equationalapplications/curated-thoughts/issues/141)
* **spec,tools:** de-hardcode CodeQL alert numbers ([26f5b7c](https://github.com/equationalapplications/curated-thoughts/commit/26f5b7cc15104fa9d676ea537ed86e85fb38dc8f)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **tools:** normalize Windows path prefixes in redact_home; refuse absolute trust links ([6a2539e](https://github.com/equationalapplications/curated-thoughts/commit/6a2539e1fc60aa5f3ad0a75973fe695d2a56ac36)), closes [#129](https://github.com/equationalapplications/curated-thoughts/issues/129) [#140](https://github.com/equationalapplications/curated-thoughts/issues/140)

## [1.42.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.42.0...v1.42.1) (2026-09-02)

### Bug Fixes

* **build:** make tiptapTestAliases() lazy via getter ([98eb181](https://github.com/equationalapplications/curated-thoughts/commit/98eb181866db039c0cc641cf4927ebfeeda48b46))
* **build:** scope the [@tiptap](https://github.com/tiptap) aliases to vitest, and stop throwing at config load ([d8a997a](https://github.com/equationalapplications/curated-thoughts/commit/d8a997a358cd9bc8c7d6029d21dd1282f299903d))
* **deps:** bump @tiptap/* 3.30.2 -> 3.30.6 (GHSA-cp6q-959q-f8rh, Dependabot [#50](https://github.com/equationalapplications/curated-thoughts/issues/50)) ([21e5d6a](https://github.com/equationalapplications/curated-thoughts/commit/21e5d6ab6d56ae9b552f4b8d48c51c303bf648b5))

## [1.42.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.41.0...v1.42.0) (2026-09-02)

### Features

* **config:** add wiki.deposit_default_tier, shipped default wisdom ([ee40e85](https://github.com/equationalapplications/curated-thoughts/commit/ee40e8508c53375766305bbe9a931b824e7b1c38))
* **memory:** ontology activation, entry tier dimension, wiki_context ([0adbcff](https://github.com/equationalapplications/curated-thoughts/commit/0adbcff30d3318f06050038ad35a32737f9345df))
* **ontology:** deterministic folder to node-type resolution ([650bedf](https://github.com/equationalapplications/curated-thoughts/commit/650bedff623908d71760ca3fc41c1d8b092222c7))
* **ontology:** seed manifests atomically when a recorded selection has none ([f615b03](https://github.com/equationalapplications/curated-thoughts/commit/f615b034214b9105c3fc6104690e1733a57d55f6)), closes [#78](https://github.com/equationalapplications/curated-thoughts/issues/78)
* **schema:** V16 adds llm_wiki_entries.tier with a CHECK constraint ([6dd8979](https://github.com/equationalapplications/curated-thoughts/commit/6dd897956498b9a61fffb083d72aa143861ba93b))
* **tools:** tier_backfill with a parameterizing marker ([61e7af8](https://github.com/equationalapplications/curated-thoughts/commit/61e7af8da6331bb3510dc646b64e66f888c9217a))
* **wiki:** expose stored tier on search hits and as an optional filter ([f1812dc](https://github.com/equationalapplications/curated-thoughts/commit/f1812dcd3f990a3a5fc12cc02375723a0d275418)), closes [#133](https://github.com/equationalapplications/curated-thoughts/issues/133)

### Bug Fixes

* **config:** B3 I-1 write() persists wiki block; I-2 narrow serde(default) to per-field ([42cf45f](https://github.com/equationalapplications/curated-thoughts/commit/42cf45f75efd9e8a9862f34be04adefce278b450))
* **memory-architecture:** align spec status with shipped coverage ([a016d9e](https://github.com/equationalapplications/curated-thoughts/commit/a016d9e3c348cccc654e7ed8c189ff798fe59fb5))
* **memory-architecture:** review follow-up across spec + impl ([fadfb25](https://github.com/equationalapplications/curated-thoughts/commit/fadfb25700088737d79be9001dd8560d2adbc748)), closes [#28](https://github.com/equationalapplications/curated-thoughts/issues/28)
* **tier_backfill:** add json_valid guard on JSON source_ref branch ([cd50006](https://github.com/equationalapplications/curated-thoughts/commit/cd5000672e27d52287ae7dd6d5cb3ec97480fb2b))
* **tools/tier_backfill:** classify both source_ref forms via join ([babe415](https://github.com/equationalapplications/curated-thoughts/commit/babe4158c97237fa58b05b24847e7af3bda9bd72))

## [1.41.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.40.1...v1.41.0) (2026-09-02)

### Features

* **a11y:** add a11y primitives (focus trap, roving tabindex, announcer, skip link, visually hidden) ([5e17f57](https://github.com/equationalapplications/curated-thoughts/commit/5e17f57a8a62df190982e4748630b2ce9897539b))
* **a11y:** add jsx-a11y lint enforcement + axe smoke test ([d4fe4a6](https://github.com/equationalapplications/curated-thoughts/commit/d4fe4a6a7027f218c58f93359e0b0e4626df836d))
* **a11y:** axe unit tests, CI a11y gate, mark spec implemented ([37e5a4d](https://github.com/equationalapplications/curated-thoughts/commit/37e5a4d68224b1c42ea67988ed3ad6eb87dc494a))
* **a11y:** retune palette to WCAG AA, add focus ring + reduced-motion ([a22ab39](https://github.com/equationalapplications/curated-thoughts/commit/a22ab39044b7764b35c7c323e7d9203e2af6504f))
* **a11y:** wire skip link + announcer; trap PeekPanel with inert guard ([eb0ec08](https://github.com/equationalapplications/curated-thoughts/commit/eb0ec0835a7dd9ab8656773afae682a108884f68)), closes [#main-content](https://github.com/equationalapplications/curated-thoughts/issues/main-content)

### Bug Fixes

* **a11y:** actually regenerate docs/a11y/index.css snapshot (Task 3 primitives block was missing; header claimed byte-identity it didn't have) ([c3bee09](https://github.com/equationalapplications/curated-thoughts/commit/c3bee094b1720a34b4914a1d4bf86dca384f2bde))
* **a11y:** address CodeRabbit review (TasksMode headings, focusable contenteditable) ([1d3dab8](https://github.com/equationalapplications/curated-thoughts/commit/1d3dab8ea2ccb13df2b15f17452b4a7eb178dc4c))
* **a11y:** address CodeRabbit round-2 review (13 findings) ([3df4dcd](https://github.com/equationalapplications/curated-thoughts/commit/3df4dcdba751e9fbc48d0af54161540a41f1e37b)), closes [#main-content](https://github.com/equationalapplications/curated-thoughts/issues/main-content)
* **a11y:** address CodeRabbit round-3 (3 findings) ([4317c63](https://github.com/equationalapplications/curated-thoughts/commit/4317c6323901befb70ede6c54df746d19a114d3a)), closes [#rrggbb](https://github.com/equationalapplications/curated-thoughts/issues/rrggbb)
* **a11y:** address CodeRabbit round-5 nitpicks ([3d9db26](https://github.com/equationalapplications/curated-thoughts/commit/3d9db26d0e68258e0e3dc568439fb3e04aec3800))
* **a11y:** address pre-push fix loop (9 review nitpicks + 2 controller items) ([e636438](https://github.com/equationalapplications/curated-thoughts/commit/e636438d25df1030c7feb55f087d080800c9177a))
* **a11y:** exclude colocated a11y tests from build type-check ([8f9cb2e](https://github.com/equationalapplications/curated-thoughts/commit/8f9cb2edbd74278ff385a1410ae4a8301a178b55))
* **a11y:** exclude nested editable hosts without tabindex from tab candidates ([4da80ca](https://github.com/equationalapplications/curated-thoughts/commit/4da80cad51e2a5ec2b745940001af645ba1bd500))
* **a11y:** focus trap excludes tabindex=-1 elements from sequential candidates (CodeRabbit round-4) ([cb4cb65](https://github.com/equationalapplications/curated-thoughts/commit/cb4cb6526b3c749491f08a30ad5081800f7f8b69))
* **a11y:** implement spec'd sequential announcer drain; audit follow-ups ([19e3530](https://github.com/equationalapplications/curated-thoughts/commit/19e3530dbd261581a8c92c9c3ec2541cd38e0db7))
* **a11y:** release inert guard before focus restore (self-review-2 B1); ref-first useFocusTrap ([b2eee81](https://github.com/equationalapplications/curated-thoughts/commit/b2eee81a6e523a4469ba00c9b15860a5f07acbe7))

## [1.40.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.40.0...v1.40.1) (2026-09-01)

### Bug Fixes

* **wiki:** push OutboxOperation::Delete rows from wiki_forget ([#132](https://github.com/equationalapplications/curated-thoughts/issues/132)) ([ef10efe](https://github.com/equationalapplications/curated-thoughts/commit/ef10efe0f972dd10ed2c22b79d2b64e7fc2c8b87))
* **wiki:** resolve BFS neighbors in the walk's own node space ([#134](https://github.com/equationalapplications/curated-thoughts/issues/134)) ([55bc37a](https://github.com/equationalapplications/curated-thoughts/commit/55bc37a9aa6073d30baa3410cd3bc50b2d8ec610))
* **wiki:** search all live entries, and resolve traversal seeds across spaces ([#133](https://github.com/equationalapplications/curated-thoughts/issues/133), [#134](https://github.com/equationalapplications/curated-thoughts/issues/134)) ([1f255e1](https://github.com/equationalapplications/curated-thoughts/commit/1f255e131aa0c3dfee2d12e8ea7d27d171607a98))
* **wiki:** walk entity-anchored edges in wiki_traverse_graph ([#134](https://github.com/equationalapplications/curated-thoughts/issues/134)) ([909907d](https://github.com/equationalapplications/curated-thoughts/commit/909907db0ccd8376416cc26300d86d25e501416f))

## [1.40.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.39.0...v1.40.0) (2026-09-01)

### Features

* **commit:** embed wiki entries at write time, outside the transaction ([baa39ed](https://github.com/equationalapplications/curated-thoughts/commit/baa39ed66e637f9068d96be9e6962658e37e9fc6))
* **db:** add cascading edge-purge helper for entry deletion ([4743f9a](https://github.com/equationalapplications/curated-thoughts/commit/4743f9acf948b9cfba1e8a0b14621e36aa0f0804))
* **embed:** add bounded null-embedding sweep for wiki entries ([ce4c4ee](https://github.com/equationalapplications/curated-thoughts/commit/ce4c4eeb9e3621296f3f6e60f07a9aa1da5f9583))
* **embed:** trigger the null-embedding sweep at startup and on wiki heal ([57c7f7f](https://github.com/equationalapplications/curated-thoughts/commit/57c7f7f09cc00f15bf4ff3b43953f1dc473d1ce6))
* **facts:** optional write-time embedding for Brain-mode facts ([2e64ca0](https://github.com/equationalapplications/curated-thoughts/commit/2e64ca0619708014971ea044e6495f19ac6000f3))
* **tools:** add graph_reanchor migration for orphan edges and null embeddings ([3639bd8](https://github.com/equationalapplications/curated-thoughts/commit/3639bd8bcadab77937761986f98819ceff241d45))

### Bug Fixes

* **commit:** purge edges when a fact is archived during regeneration ([f0f8269](https://github.com/equationalapplications/curated-thoughts/commit/f0f82694dbc98c836a371d0c0b01f0952b8d4670))
* **commit:** re-embed on fact update so vectors never describe stale text ([207477a](https://github.com/equationalapplications/curated-thoughts/commit/207477a9c4a1143abe6dfb63f9b279322e3dbe11))
* **facts:** purge edges when a fact is archived in Brain mode ([6d0b1cb](https://github.com/equationalapplications/curated-thoughts/commit/6d0b1cb195db42f4880f3ab7cb8357a027191588))
* **security:** suppress CodeQL cleartext-logging false positive in facts.rs ([95d84ca](https://github.com/equationalapplications/curated-thoughts/commit/95d84ca9551249a129058e67e2ecc85323e77056)), closes [#5](https://github.com/equationalapplications/curated-thoughts/issues/5)
* **security:** suppress CodeQL cleartext-logging false positives in embed paths ([b2bc2fb](https://github.com/equationalapplications/curated-thoughts/commit/b2bc2fbb1d1dc7a40bb98de3da8925fed6c9acf5))
* **tools:** add embed_profile to ResolveOptions in approve_one_on ([eb16c1c](https://github.com/equationalapplications/curated-thoughts/commit/eb16c1c4210c03e087b5768e44fcb91de55fd8e5))
* **wiki:** address PR [#131](https://github.com/equationalapplications/curated-thoughts/issues/131) code-review findings — embeddings, edges, flakes ([aa03579](https://github.com/equationalapplications/curated-thoughts/commit/aa03579e3fcd842e7ed37422d06f68eebefd682f)), closes [#1](https://github.com/equationalapplications/curated-thoughts/issues/1) [#8](https://github.com/equationalapplications/curated-thoughts/issues/8) [#10](https://github.com/equationalapplications/curated-thoughts/issues/10)
* **wiki:** cascade edge purge through heal and prune deletion sites ([6241046](https://github.com/equationalapplications/curated-thoughts/commit/6241046d4d78b60bd1081ea50ea2f9045eb28984))
* **wiki:** cascade edges at run_wiki_forget (closes spec §2 follow-up) ([8f33b1a](https://github.com/equationalapplications/curated-thoughts/commit/8f33b1a34bd8a1274aa97c337bb9628511706858))
* **wiki:** edge_purge SQL caching and consolidation + embed_sweep defensive guard ([052d832](https://github.com/equationalapplications/curated-thoughts/commit/052d8324f910d20c57bf955f02a21e43f76181a4))
* **wiki:** post-review remediation for graph_reanchor migration + write-time embed ([09f6905](https://github.com/equationalapplications/curated-thoughts/commit/09f6905ed61a308f5db3633a34376e910b8a5bdf)), closes [#1-2](https://github.com/equationalapplications/curated-thoughts/issues/1-2) [#1](https://github.com/equationalapplications/curated-thoughts/issues/1) [#5](https://github.com/equationalapplications/curated-thoughts/issues/5) [#18](https://github.com/equationalapplications/curated-thoughts/issues/18) [#4](https://github.com/equationalapplications/curated-thoughts/issues/4) [6/#7](https://github.com/6/curated-thoughts/issues/7)
* **wiki:** post-review remediation for heterogeneous edges + write-time embed ([184d43e](https://github.com/equationalapplications/curated-thoughts/commit/184d43e95d8b7825a17fa19b8df70d4a9e665bbe))
* **wiki:** precompute entry embeddings outside the DbState mutex ([9cf3b03](https://github.com/equationalapplications/curated-thoughts/commit/9cf3b0329295bc244ed47fc77af2a560d76bddc7))
* **wiki:** prune compared ms deleted_at against unix seconds, never fired ([2333479](https://github.com/equationalapplications/curated-thoughts/commit/23334797535dfcda42d6d1baf81559c5b3b6cd09))
* **wiki:** round-3 review remediation — embed cardinality, approve sweep, honest rollback test ([4fc2fd1](https://github.com/equationalapplications/curated-thoughts/commit/4fc2fd1cc449828c894abb98cba699bc77611be3))

## [1.39.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.38.1...v1.39.0) (2026-08-31)

### Features

* **db:** add V13 watchdog tables and documents.quarantined_at ([c436488](https://github.com/equationalapplications/curated-thoughts/commit/c4364887ca5a39004bb4fdb6cb4da37e94f584be))
* **pipeline:** publish stage heartbeat and honor the epoch guard ([6755871](https://github.com/equationalapplications/curated-thoughts/commit/67558710038a46b24fa77c32f5260be659782672))
* **pipeline:** try_send producers and bounded shutdown join ([845c030](https://github.com/equationalapplications/curated-thoughts/commit/845c03042c95d9cfc7348744f41ee61fdbc0fc4f))
* **status:** replace ingesting bool with an ingest health enum ([64cd492](https://github.com/equationalapplications/curated-thoughts/commit/64cd492fd155ebabf50984077bb09cfa0d7f3467))
* **watchdog:** add Stage and non-blocking Heartbeat ([f7c5a93](https://github.com/equationalapplications/curated-thoughts/commit/f7c5a93fb25ddfac76dc082b7a6332ae861bec6c))
* **watchdog:** add the missing pending-row drainer sweep ([d2e5e02](https://github.com/equationalapplications/curated-thoughts/commit/d2e5e026af317314720720cd996f6c6ce4b075f1))
* **watchdog:** per-stage budgets derived from the active embed profile ([ffc0427](https://github.com/equationalapplications/curated-thoughts/commit/ffc0427ed1f5ab45c33f7299f4aff31627a9becf))
* **watchdog:** persist trips to pipeline_stalls before recovery ([c6cf0c1](https://github.com/equationalapplications/curated-thoughts/commit/c6cf0c1d7f3122144630f68a47368e24b7ccf9a4))
* **watchdog:** stage-stall and drain-stall detection ([2d19412](https://github.com/equationalapplications/curated-thoughts/commit/2d19412c5ec1cc74d7f2dbd4001b96d5d5d5058b))
* **watchdog:** strike ledger, quarantine, and respawn cap ([a1c76b1](https://github.com/equationalapplications/curated-thoughts/commit/a1c76b1b2eba790dc686cf9277bb0f42ae3509c7))
* **watchdog:** supervisor loop with recovery ladder and sweep ([f586ed1](https://github.com/equationalapplications/curated-thoughts/commit/f586ed1c926d38b2939be8a78223bc3bed8e32be))

### Bug Fixes

* **db:** harden add_column_if_missing helper ([ef754e0](https://github.com/equationalapplications/curated-thoughts/commit/ef754e0a492a6ff3f88329d792936e42154b5545))
* **tests:** pass Heartbeat arg to PipelineWorker constructors ([2ce521b](https://github.com/equationalapplications/curated-thoughts/commit/2ce521ba3225eedd0942dbfec602ed91900c8842))
* **watchdog:** address CodeRabbit review threads for atomicity, attribution, and sweep ([b91b7f1](https://github.com/equationalapplications/curated-thoughts/commit/b91b7f14bed8cd9000399b2c04add76aac13ade7))
* **watchdog:** make worker replacement real; fix seqlock, sweep, and CI ([d21f71d](https://github.com/equationalapplications/curated-thoughts/commit/d21f71d4e6c7b485d22f1466f110786b8d213643)), closes [#130](https://github.com/equationalapplications/curated-thoughts/issues/130)
* **watchdog:** order recovery per spec §4 and resolve endpoints for trips ([8f38980](https://github.com/equationalapplications/curated-thoughts/commit/8f3898012c45c69f4b6842a361693d5579874b13))
* **watchdog:** pin over_cap rolling-hour invariant ([aaa91bf](https://github.com/equationalapplications/curated-thoughts/commit/aaa91bfffd29d18a2822912e9c546fbd2196081e))
* **watchdog:** wire stage/subject through on_health; supervisor stop + replace; deferred reindex stage; epoch guards in linker; bounded stack capture; null metadata clear ([b06c60d](https://github.com/equationalapplications/curated-thoughts/commit/b06c60d7df96842e844b2c24be28e1fccc955ff0))

## [1.38.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.38.0...v1.38.1) (2026-08-31)

### Bug Fixes

* **ci:** smoke-test answers 3rd onboard prompt + seeds brain.db ([9cd4237](https://github.com/equationalapplications/curated-thoughts/commit/9cd42375447ac71f0124c91827fb5f2c3fbf784f)), closes [#124](https://github.com/equationalapplications/curated-thoughts/issues/124)

## [1.38.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.37.0...v1.38.0) (2026-08-31)

### Features

* **cli:** ct trust for approving symlinks, plus ingest --trust-new-links ([3d32913](https://github.com/equationalapplications/curated-thoughts/commit/3d32913e726ee3be22934c402066c787a3578836))
* **config:** add ontology selection block with preserved-key round-trip ([eb0db9c](https://github.com/equationalapplications/curated-thoughts/commit/eb0db9c72bf1f8e282bdea98ef1ab66cfb1cb4d3))
* **deps:** pin llm-wiki 6.2.0, add schema packages; correct spec export names and off-mode ([79cd4c4](https://github.com/equationalapplications/curated-thoughts/commit/79cd4c470090ca1188d6a17318d7b2587427ee93))
* **ingest:** gate symlink traversal on the trusted-links ledger ([84d4093](https://github.com/equationalapplications/curated-thoughts/commit/84d4093cfe011a5f6bb0302a2739ef604b1e627c))
* **ingest:** walker emits virtual/read path pairs for symlinked docs ([eba8a44](https://github.com/equationalapplications/curated-thoughts/commit/eba8a4482f20dee718ae2860e01ad2fd40298d6e))
* **ipc:** get/set ontology selection commands ([c2c5c19](https://github.com/equationalapplications/curated-thoughts/commit/c2c5c19e5e4d9afb8ea7168291c8145fa6a0f7b6))
* **onboard:** prompt for knowledge schema, defaulting to software-org ([0b3bc15](https://github.com/equationalapplications/curated-thoughts/commit/0b3bc15b3e43a3d8b9be78b701624d2ea1fce117))
* **pipeline:** virtual/read path split so symlinked files keep vault identity ([b0ca245](https://github.com/equationalapplications/curated-thoughts/commit/b0ca2451bce4edfd4297829de3a5a81f47892f98))
* **review:** approve pending symlinks from the desktop review surface ([3d043d8](https://github.com/equationalapplications/curated-thoughts/commit/3d043d87c9b81c0bf12249b0bd57acab0482a9d0))
* **security:** trusted-links ledger with non-approvable deny rules ([baf0032](https://github.com/equationalapplications/curated-thoughts/commit/baf0032c0f53e02c3a5cd55564969b4fe1b928e1))
* **settings:** knowledge-schema panel with confirmed switch and backfill ([0278d39](https://github.com/equationalapplications/curated-thoughts/commit/0278d39331b3ca79f96be84170a3a8a60d99802c))
* **setup:** preselected ontology choice in welcome step, no new wizard step ([a6b8e38](https://github.com/equationalapplications/curated-thoughts/commit/a6b8e380390c38ed76e450c4f7e0ffb7e5eaa58a))
* **wiki:** seed the selected ontology manifest into createWiki, fail boot on bad manifest ([59a47f6](https://github.com/equationalapplications/curated-thoughts/commit/59a47f686ea32c4597ac70fe95c94001c77f8b11))

### Bug Fixes

* **review:** address CodeQL rust/cleartext-logging in ct trust --list ([088d972](https://github.com/equationalapplications/curated-thoughts/commit/088d972ba5241019f3eefb869063e1fa40d3095e))
* **review:** address CodeRabbit + CodeQL findings for PR [#124](https://github.com/equationalapplications/curated-thoughts/issues/124) ([37697ea](https://github.com/equationalapplications/curated-thoughts/commit/37697eaa497007f659ac3b946c34bd5e194d0e83))
* **review:** address second-round CodeRabbit + Copilot findings for PR [#124](https://github.com/equationalapplications/curated-thoughts/issues/124) ([6c1113e](https://github.com/equationalapplications/curated-thoughts/commit/6c1113e13bb4604f5f50d8dfd79994ffc5ad8dfe))
* **review:** apply /code-review medium findings for PR [#124](https://github.com/equationalapplications/curated-thoughts/issues/124) ([0f63e98](https://github.com/equationalapplications/curated-thoughts/commit/0f63e9874513e2d8ef823e4785cd88725e93e6ed))
* **review:** canonicalize home before comparison in classify_link ([f0c30e8](https://github.com/equationalapplications/curated-thoughts/commit/f0c30e818f06cb4578fa47afe9508717d7e13337))

## [1.37.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.36.0...v1.37.0) (2026-08-30)

### Features

* **mcp:** allow nested agent deposits under immutable-source-files/agents/ ([a552753](https://github.com/equationalapplications/curated-thoughts/commit/a552753fa5fda486470b5992b4434a7f4b1418db))

### Bug Fixes

* **okf:** harden deposit parent-bootstrap after self-review ([8b5c00d](https://github.com/equationalapplications/curated-thoughts/commit/8b5c00db1776b4c2114cacb48648fceaece353fb))

## [1.36.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.35.1...v1.36.0) (2026-08-30)

### Features

* **ingest:** walker emits virtual/read path pairs for symlinked docs so a symlinked repo keeps its vault-relative identity ([eba8a44](https://github.com/equationalapplications/curated-thoughts/commit/eba8a44))
* **security:** trusted-links ledger with non-approvable deny rules (filesystem root, home dir, vault ancestor, contains-vault, ancestor-of-trusted) ([baf0032](https://github.com/equationalapplications/curated-thoughts/commit/baf0032))
* **ingest:** gate symlink traversal on the trusted-links ledger ([84d4093](https://github.com/equationalapplications/curated-thoughts/commit/84d4093))
* **cli:** ct trust for approving symlinks, plus ingest --trust-new-links for scripted setups ([3d32913](https://github.com/equationalapplications/curated-thoughts/commit/3d32913))
* **review:** approve pending symlinks from the desktop review surface ([3d043d8](https://github.com/equationalapplications/curated-thoughts/commit/3d043d8))
* **cli:** add --doctor subcommand for configuration diagnostics ([5a362be](https://github.com/equationalapplications/curated-thoughts/commit/5a362bea99762fd4612dc5acd223be27df9ab60b))
* **cli:** add --onboard subcommand for headless setup ([270f70a](https://github.com/equationalapplications/curated-thoughts/commit/270f70aeca3fe05c0351d7b77ff5c77751d73ce4))
* **config:** add unified BrainConfig schema and LoadReport ([0cc3033](https://github.com/equationalapplications/curated-thoughts/commit/0cc3033dfc13e7363f4f120d4683068a4a0d5967))
* **config:** implement atomic raw-document merge write ([63b16df](https://github.com/equationalapplications/curated-thoughts/commit/63b16df68237b7f827b11f6f91755b8d48422041))
* **config:** implement strict and lenient load paths ([baba398](https://github.com/equationalapplications/curated-thoughts/commit/baba3989c0760d60d9eeb6e10ff4a62c3ffd1f62))
* **config:** re-export GenerationConfig and EmbeddingConfig for back-compat ([4a98b32](https://github.com/equationalapplications/curated-thoughts/commit/4a98b32a74916bff08e68aafcb8329c938adc81d))
* **startup:** handle malformed config with recoverable banner ([27b3554](https://github.com/equationalapplications/curated-thoughts/commit/27b3554b438f1dc3e4bb35c613e2dae815f84fab))
* **ui:** add brain dir source indicator to AgentIntegrationPanel ([77461da](https://github.com/equationalapplications/curated-thoughts/commit/77461da44d17478f26137831d3b784927ec286e6))

### Bug Fixes

* **config:** address final PR [#120](https://github.com/equationalapplications/curated-thoughts/issues/120) review threads (21, 22) ([5bee344](https://github.com/equationalapplications/curated-thoughts/commit/5bee3445f735a2a8e3ac4c974a70b725e799d4ed)), closes [#21](https://github.com/equationalapplications/curated-thoughts/issues/21) [#22](https://github.com/equationalapplications/curated-thoughts/issues/22)
* **config:** address new PR [#120](https://github.com/equationalapplications/curated-thoughts/issues/120) review threads 14-15 ([92a3492](https://github.com/equationalapplications/curated-thoughts/commit/92a34924e6a781ebf0747f2346dd288bd3518916))
* **config:** address post-merge review on unified config loader ([811b5a8](https://github.com/equationalapplications/curated-thoughts/commit/811b5a8a583fb3eeda9a6e504a42075f84ee6f2d))
* **config:** address PR [#120](https://github.com/equationalapplications/curated-thoughts/issues/120) CodeRabbit review threads 1-4 ([745b520](https://github.com/equationalapplications/curated-thoughts/commit/745b5208813a97d3056cc264aa7876690ee99b62))
* **config:** address PR [#120](https://github.com/equationalapplications/curated-thoughts/issues/120) review threads + honor supplied brain_dir ([151b2be](https://github.com/equationalapplications/curated-thoughts/commit/151b2bef60e3c957d2a237ef01f4016efd78d7db))
* **config:** create brain dir before first config write ([e9f5334](https://github.com/equationalapplications/curated-thoughts/commit/e9f5334f2ec59f109ed43ea1422403721a9fb9c5))
* **config:** preserve unknown keys and tighten test assertions ([4b3a21a](https://github.com/equationalapplications/curated-thoughts/commit/4b3a21a5b8b563f6e4ae88fd886059fbadf2eaf3))
* resolve final review findings — panel save, --force, AppDb, doctor, startup ([2b08f84](https://github.com/equationalapplications/curated-thoughts/commit/2b08f84fec2c8c38f665f4ccbae9056fa0b5d336))
* **test:** prevent ConnectionsPanel race by preserving test-setup mock for unrelated commands ([e032585](https://github.com/equationalapplications/curated-thoughts/commit/e0325852f6d18811443039c44a2e902274e03a6d))
* **vault_config:** route setters through unified write (Problem class 4) ([41bc314](https://github.com/equationalapplications/curated-thoughts/commit/41bc314ec9a3152999e01e30e8ac7104dfcf705e))

## [1.35.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.35.0...v1.35.1) (2026-08-29)

### Bug Fixes

* **librarian:** record configured generation model, not local fallback ([e5edd5c](https://github.com/equationalapplications/curated-thoughts/commit/e5edd5c3586068ce387bfd1f92073e5b8a913075))

## [1.35.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.34.0...v1.35.0) (2026-08-28)

### Features

* **inference:** version-aware chat-completions URL resolver + table tests ([3a1d699](https://github.com/equationalapplications/curated-thoughts/commit/3a1d699865f827ea77928ade6f4846ed9f29badd))

## [1.34.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.33.0...v1.34.0) (2026-08-28)

### Features

* agent deposit write path — immutable-source-files/agents/ + supersession ([9ed1653](https://github.com/equationalapplications/curated-thoughts/commit/9ed1653b9c4e759f78c48987d29ec2d07fa7a7dc)), closes [#117](https://github.com/equationalapplications/curated-thoughts/issues/117)

### Bug Fixes

* **deposit:** flat agents/ layout, correct dir creation, supersedes hardening ([333a364](https://github.com/equationalapplications/curated-thoughts/commit/333a3647753e01504ceecf6b81853c217def8146)), closes [#118](https://github.com/equationalapplications/curated-thoughts/issues/118)

## [1.33.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.32.1...v1.33.0) (2026-08-27)

### Features

* vault folder structure refactoring - enforce immutable source tier ([9e6e66b](https://github.com/equationalapplications/curated-thoughts/commit/9e6e66b4c98ca145c4a9c2f4962466b6e9960b6d)), closes [#115](https://github.com/equationalapplications/curated-thoughts/issues/115)

### Bug Fixes

* **vault:** complete v2 layout in vault-setting commands + update integration tests ([f41acc2](https://github.com/equationalapplications/curated-thoughts/commit/f41acc294b1e6270651e365eaf0412c3112b4157)), closes [#115](https://github.com/equationalapplications/curated-thoughts/issues/115)

## [1.32.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.32.0...v1.32.1) (2026-08-27)

### Bug Fixes

* **security:** supply-chain hardening — exact pins + 14-day age gate ([#103](https://github.com/equationalapplications/curated-thoughts/issues/103)) ([03a84d2](https://github.com/equationalapplications/curated-thoughts/commit/03a84d206694f4261d470d4044b7ea6b511331e1))

## [1.32.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.31.0...v1.32.0) (2026-08-27)

### Features

* MCP write path + OKF frontmatter (v2 stabilization) ([#102](https://github.com/equationalapplications/curated-thoughts/issues/102)) ([4c0cbe0](https://github.com/equationalapplications/curated-thoughts/commit/4c0cbe09b056afc24f7a1cdad1b79817d8b592f7)), closes [#101](https://github.com/equationalapplications/curated-thoughts/issues/101) [#101](https://github.com/equationalapplications/curated-thoughts/issues/101)

### Bug Fixes

* **test:** update prune test to use millisecond timestamps ([#100](https://github.com/equationalapplications/curated-thoughts/issues/100)) ([3769c8e](https://github.com/equationalapplications/curated-thoughts/commit/3769c8e663364a7eaaf2d358e25a97dbe95bbf7f))
* **wiki:** source_ref consumer + timestamp unit contract (SPEC ONLY) ([#99](https://github.com/equationalapplications/curated-thoughts/issues/99)) ([bb5315b](https://github.com/equationalapplications/curated-thoughts/commit/bb5315beee8abd7cd789944b1433f0ce5dbc40f4)), closes [#7](https://github.com/equationalapplications/curated-thoughts/issues/7)

## [1.31.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.30.0...v1.31.0) (2026-08-26)

### Features

* **tools:** add --foreground flag to ct watch ([d4b8069](https://github.com/equationalapplications/curated-thoughts/commit/d4b8069b58874241b6d9284a4b09c9fc9cd6abbb)), closes [#96](https://github.com/equationalapplications/curated-thoughts/issues/96)
* **tools:** add ct watch subcommand ([5ce3268](https://github.com/equationalapplications/curated-thoughts/commit/5ce32689e5b64f9aca69b0d040fe3fece1bffe1e))
* **watch:** add VaultLock to src-tauri watcher and duplicate in tools (phase 2 v2) ([7c35b11](https://github.com/equationalapplications/curated-thoughts/commit/7c35b117bfd29a89f8d09e7d128e2c83f531701e))

### Bug Fixes

* **tauri:** acquire VaultLock on brain_dir, not vault path ([6258cfd](https://github.com/equationalapplications/curated-thoughts/commit/6258cfd2b98e3dc2b0a42107fe44cc9bfed717e8))
* **tauri:** swap in-process pipeline for DB-backed enqueue_vault_event ([2ed0acf](https://github.com/equationalapplications/curated-thoughts/commit/2ed0acfb4b29a3993d3b05cc23e9a2bfaacf346b))
* **tools:** add watcher absolute-paths test + fix VaultLock name shadowing ([8f49511](https://github.com/equationalapplications/curated-thoughts/commit/8f495115362c99049a1a5966bd90f705ca7d4857))
* **tools:** address CodeRabbit review on PR [#96](https://github.com/equationalapplications/curated-thoughts/issues/96) ([c1c54cb](https://github.com/equationalapplications/curated-thoughts/commit/c1c54cbe717e2845c8fef59eac334fbebb4ea773))
* **tools:** address CodeRabbit review pass 2 on PR [#96](https://github.com/equationalapplications/curated-thoughts/issues/96) ([a1c33b3](https://github.com/equationalapplications/curated-thoughts/commit/a1c33b3d235fb7a0b511c5746cf15453a598abd4))
* **tools:** address CodeRabbit review pass 3 on PR [#96](https://github.com/equationalapplications/curated-thoughts/issues/96) ([5c22235](https://github.com/equationalapplications/curated-thoughts/commit/5c22235a2fcd37bf1aafa60f132219c166be1f93)), closes [#12](https://github.com/equationalapplications/curated-thoughts/issues/12)
* **tools:** correct paths.rs vault_contains doc-comment line ref + trailing newlines ([e93c283](https://github.com/equationalapplications/curated-thoughts/commit/e93c2836b2dbc1d0bf99be64fba9624702aa5d5f))
* **tools:** ct watch JSON to stdout, kind field, add ts_ms ([fca4e77](https://github.com/equationalapplications/curated-thoughts/commit/fca4e779b2b305b02c34a5ee346410fea6f0ab60)), closes [#96](https://github.com/equationalapplications/curated-thoughts/issues/96)
* **tools:** map DB errors to exit 3, notify init errors to exit 4 ([9b5eb7b](https://github.com/equationalapplications/curated-thoughts/commit/9b5eb7bb8be692bb2d3b815800dcc73f113627b8)), closes [#96](https://github.com/equationalapplications/curated-thoughts/issues/96)

## [1.30.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.29.0...v1.30.0) (2026-08-25)

### Features

* **db:** add MIGRATION_V11 synthesis watermark columns with backfill ([eaa5495](https://github.com/equationalapplications/curated-thoughts/commit/eaa5495e3774473565d292a68c50992778829584))
* **db:** dedupe fact_add proposals by normalized exact body match ([1ce2e63](https://github.com/equationalapplications/curated-thoughts/commit/1ce2e63e4d55e7b9e43ca461c4927359babab5d1))
* **librarian:** hash-gated synthesis watermark, dirty-doc selection, --force ([b4f14b2](https://github.com/equationalapplications/curated-thoughts/commit/b4f14b207450304e07d3fad6c745438ae4680cf7))
* **librarian:** merge observability branch + hand-resolve merge conflicts (phase 1 intergration) ([d91f7a5](https://github.com/equationalapplications/curated-thoughts/commit/d91f7a5c90f3fc36e689a12eb966bbc821a0a330))
* **librarian:** stderr per-doc progress, error surfacing, configurable timeout_secs, run summary ([104fd4e](https://github.com/equationalapplications/curated-thoughts/commit/104fd4e4410a5f8c0f69a465e6bf406f378d5ac8))

### Bug Fixes

* **ci:** repair tests + CodeRabbit findings on phase-1 watermark ([f8a02cc](https://github.com/equationalapplications/curated-thoughts/commit/f8a02cc2cdf272d2ff429decc44f05dff2f52919))
* **db:** anchor duplicate-count test by event_type to avoid timestamp tie ([4c6ecf4](https://github.com/equationalapplications/curated-thoughts/commit/4c6ecf45e6e223120c8800caad90a5573a275336)), closes [#84](https://github.com/equationalapplications/curated-thoughts/issues/84)
* **db:** treat NULL synth_model as dirty in watermark gate ([6e00531](https://github.com/equationalapplications/curated-thoughts/commit/6e00531a0289ba10d2587289dca82cbbf32e4740)), closes [#84](https://github.com/equationalapplications/curated-thoughts/issues/84)
* **librarian:** revert drive-by cargo fmt artifact in embedder/mod.rs ([a1620c8](https://github.com/equationalapplications/curated-thoughts/commit/a1620c8c3205cee1f3443599f01db79194c6e003))

## [1.29.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.28.1...v1.29.0) (2026-08-25)

### Features

* **tools:** add ct dispatcher with status subcommand, --json and exit-code contract ([5f5c1ad](https://github.com/equationalapplications/curated-thoughts/commit/5f5c1ada0bbc21a4abc1278e53bbffb4570948ed))
* **tools:** add tools lib shell with cli_common path resolution ([ab7498a](https://github.com/equationalapplications/curated-thoughts/commit/ab7498a8605b7b00814a7660edd1936f9266db75))
* **tools:** ct graph traversal and ct wiki get/list ([0589491](https://github.com/equationalapplications/curated-thoughts/commit/0589491bf2da009a201026c613dd5cae3b0521e9))
* **tools:** ct proposals list/show for headless proposal inspection ([78da780](https://github.com/equationalapplications/curated-thoughts/commit/78da7808374df7d3a4e09ebdf300f24547986347))
* **tools:** ct search/recall/code over shared query helpers ([02e4643](https://github.com/equationalapplications/curated-thoughts/commit/02e4643713080db07843071f735ffece2593fa0b))

### Bug Fixes

* **tools:** address CodeRabbit review round on ct CLI ([a39a860](https://github.com/equationalapplications/curated-thoughts/commit/a39a860ed2958c0c039927132230e5c6e2ff4e4b))
* **tools:** clippy clean under -D warnings (needless Ok/?, while-let, unused mut) ([b3c2a47](https://github.com/equationalapplications/curated-thoughts/commit/b3c2a47ee5d55022a3bf4a43bcb66afc35ab7531))

## [1.28.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.28.0...v1.28.1) (2026-08-25)

### Bug Fixes

* **mcp:** read llm_wiki_entries.updated_at as integer in recall_context ([3bd6298](https://github.com/equationalapplications/curated-thoughts/commit/3bd62980a20932384f49e33c38fb58d6f7e96617)), closes [#78](https://github.com/equationalapplications/curated-thoughts/issues/78)

## [1.28.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.27.2...v1.28.0) (2026-08-25)

### Features

* **tools:** add approve_pending_proposals one-off bin ([f90c84f](https://github.com/equationalapplications/curated-thoughts/commit/f90c84f460970557abd039a9afda2c83caafe8ba))

## [1.27.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.27.1...v1.27.2) (2026-08-25)

### Bug Fixes

* **librarian:** raise LLM completer timeout and cap reasoning effort ([ddbf8c5](https://github.com/equationalapplications/curated-thoughts/commit/ddbf8c53cf45da806485197f910e446d8841b931))

## [1.27.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.27.0...v1.27.1) (2026-08-24)

### Bug Fixes

* **mcp:** aggregate+rank wiki candidates across all query terms; TEXT column types ([d2b2ca9](https://github.com/equationalapplications/curated-thoughts/commit/d2b2ca9e1f3a211afac01f38b92a38076b75aedc))
* **mcp:** harden wiki-entry NULL handling per review gate ([badeaec](https://github.com/equationalapplications/curated-thoughts/commit/badeaec3d4d722cdf51e045eaa50b0df95954317))
* **mcp:** rewrite recall_context/search_code/get_wiki_entry SQL to real schema ([ee1d08c](https://github.com/equationalapplications/curated-thoughts/commit/ee1d08c6c25cc5166c514f817398817b654f71dd))

## [1.27.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.26.0...v1.27.0) (2026-08-24)

### Features

* **mcp:** graph_neighbors tool — walk call/import graph without SQL ([dd2de9f](https://github.com/equationalapplications/curated-thoughts/commit/dd2de9f5e374a4cfb94bdca554a247e23e1649d7))

### Bug Fixes

* **mcp:** address CodeRabbit review — validate direction, cap before enrichment ([52503e4](https://github.com/equationalapplications/curated-thoughts/commit/52503e49838211cea01a8f4641a494feff6f572d))
* **mcp:** graph_neighbors review fixes — resolve defs, normalize case, cap results ([cd83a7b](https://github.com/equationalapplications/curated-thoughts/commit/cd83a7bf8d62fdf5746b87bd9d1ecc7c5e73a59a))

## [1.26.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.25.3...v1.26.0) (2026-08-24)

### Features

* **db:** preserve per-doc ingest history (ingest_runs, V10) ([68701d4](https://github.com/equationalapplications/curated-thoughts/commit/68701d4d3272ca93159f1de1915f6e41886505f7))

### Bug Fixes

* **db:** bump schema-version test to 10; use MIGRATION_V10 import ([4535426](https://github.com/equationalapplications/curated-thoughts/commit/4535426380a5e9fed39113670335486de83e8eca))

## [1.25.3](https://github.com/equationalapplications/curated-thoughts/compare/v1.25.2...v1.25.3) (2026-08-24)

### Bug Fixes

* **mcp:** add busy_timeout to agent-log connection ([93393f2](https://github.com/equationalapplications/curated-thoughts/commit/93393f2a44be838aa066b3894d5e7e3151122ac2))
* **mcp:** wire agent-access logging into sidecar tool handlers ([47877dd](https://github.com/equationalapplications/curated-thoughts/commit/47877dd29aedd8a4fa54fd0e7ff11bcd94b7a7e0))

## [1.25.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.25.1...v1.25.2) (2026-08-24)

### Bug Fixes

* **ingest:** exclude machine-generated files instead of failing on them ([c452983](https://github.com/equationalapplications/curated-thoughts/commit/c4529831bc59b1a1e697f6013a6df68093530601))

## [1.25.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.25.0...v1.25.1) (2026-08-24)

### Bug Fixes

* **ingest:** restrict symlink follow to documents/ children; count traversal errors; tighten multibyte regression test ([cccd349](https://github.com/equationalapplications/curated-thoughts/commit/cccd349d4748606ea8bbca1ace6b7028e7f3f050))

## [1.25.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.24.2...v1.25.0) (2026-08-24)

### Features

* **embedder:** add External profile for OpenAI-compatible embedding endpoints ([b7619e7](https://github.com/equationalapplications/curated-thoughts/commit/b7619e7ec4412710751dfd67d1d2bf1956ee984f))

### Bug Fixes

* **embedder:** restore exhaustive EmbedProfile match arm lost in fmt commit ([6caf82a](https://github.com/equationalapplications/curated-thoughts/commit/6caf82afe8db49c2b00607aa5ea10a5925fc135c))
* **embedder:** serde default for external base_url; no_proxy on external client ([2f28e5f](https://github.com/equationalapplications/curated-thoughts/commit/2f28e5fa929b92f61b6885e3c0b7f803c9b68b1a))
* **embedder:** strict response validation; never persist external api_key; spec default model correction ([af6ff55](https://github.com/equationalapplications/curated-thoughts/commit/af6ff55dd594ad3032a03508b9e776e107347633))

## [1.24.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.24.1...v1.24.2) (2026-08-24)

### Bug Fixes

* **embedder:** replace redaction-placeholder default Ollama base URL with localhost ([02f1806](https://github.com/equationalapplications/curated-thoughts/commit/02f1806ed79c254d4d37542bc8a38ecc8b7b5d0d))

## [1.24.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.24.0...v1.24.1) (2026-08-23)

### Bug Fixes

* **embed:** guard embed inputs against model context length ([#69](https://github.com/equationalapplications/curated-thoughts/issues/69)) ([a7ecc23](https://github.com/equationalapplications/curated-thoughts/commit/a7ecc23fb83585fc69dcc8d55b672e2f70f08f8d))

## [1.24.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.23.1...v1.24.0) (2026-08-23)

### Features

* ship MCP server as bundled sidecar ([#67](https://github.com/equationalapplications/curated-thoughts/issues/67)) ([5eab8fa](https://github.com/equationalapplications/curated-thoughts/commit/5eab8fa962d97672134a39519453c51bb9d0262a))

## [1.23.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.23.0...v1.23.1) (2026-08-23)

### Bug Fixes

* **config:** tolerate unknown embed_profile variants in config.json ([#68](https://github.com/equationalapplications/curated-thoughts/issues/68)) ([b3de0b9](https://github.com/equationalapplications/curated-thoughts/commit/b3de0b9d46d383c96976e002218b62244e30917f))

## [1.23.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.22.0...v1.23.0) (2026-08-22)

### Features

* add Curated Thoughts MCP tools for context recall and code search ([8c4d40e](https://github.com/equationalapplications/curated-thoughts/commit/8c4d40e62bb65c8afed069708de075e9dbab61b3))
* add curated_superpowers_setup tool and Superpowers skill file ([922f4ad](https://github.com/equationalapplications/curated-thoughts/commit/922f4adccb69e240deabd59025dfae32f46aa576))

### Bug Fixes

* **tools:** compile curated_thoughts_mcp against rmcp 3.x / rusqlite 0.32 (params_from_iter, clone before move) ([ee661cf](https://github.com/equationalapplications/curated-thoughts/commit/ee661cfc4e9bf9d97722b3a8596e971531b558f5))

## [1.22.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.21.2...v1.22.0) (2026-08-22)

### Features

* **tools:** add ingest_vault_once for headless initial vault ingestion ([#66](https://github.com/equationalapplications/curated-thoughts/issues/66)) ([d0fe992](https://github.com/equationalapplications/curated-thoughts/commit/d0fe992b02acf7883168c39e7cc5c974c4996083))

## [1.21.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.21.1...v1.21.2) (2026-08-22)

### Bug Fixes

* **embedder:** disable proxy resolution and raise request timeout ([#64](https://github.com/equationalapplications/curated-thoughts/issues/64)) ([98be2af](https://github.com/equationalapplications/curated-thoughts/commit/98be2afda8cccc948acce5a901e6321574b627a1))

## [1.21.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.21.0...v1.21.1) (2026-08-22)

### Bug Fixes

* **deps:** remediate 30 of 31 Dependabot alerts + supply-chain hardening ([#45](https://github.com/equationalapplications/curated-thoughts/issues/45)) ([bbc3122](https://github.com/equationalapplications/curated-thoughts/commit/bbc31221f7ee70bbb7e9b170dcc2149dba9b467c))

## [1.21.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.20.0...v1.21.0) (2026-08-22)

### Features

* **shell:** global ⌘K command palette (Phase 8 Plan C) ([#46](https://github.com/equationalapplications/curated-thoughts/issues/46)) ([90f60ca](https://github.com/equationalapplications/curated-thoughts/commit/90f60ca28a1437a5ef1b52bda7a4a1ec58933d2c))

## [1.20.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.19.0...v1.20.0) (2026-08-22)

### Features

* **brain:** alt+click dispatch rule on fact source chips ([187a034](https://github.com/equationalapplications/curated-thoughts/commit/187a034b164e1412e11420cb009bd0a90e28dbe7))
* **brain:** thread onPeekSource through EntityPage and BrainMode ([800fca2](https://github.com/equationalapplications/curated-thoughts/commit/800fca2afa57778da805f2b090aaf0b2c31d24b8))
* **chunks:** fetch_chunk_content command returning chunk text by (path, hash) ([7055a43](https://github.com/equationalapplications/curated-thoughts/commit/7055a43d839445d0a760e7df3f533b954be39358))
* **chunks:** find_chunk_text query for peek panels ([c4ee6f1](https://github.com/equationalapplications/curated-thoughts/commit/c4ee6f140bc5f3e79290c1dc9ee4e6b464297ed2))
* **shell:** AppShell owns peekTarget state and promotion navigation ([6d1edac](https://github.com/equationalapplications/curated-thoughts/commit/6d1edac9b3087593f7a024fb6874d08bc9fa763e))
* **shell:** PeekPanel slide-over with focus trap and chunk-slice body states ([8388d24](https://github.com/equationalapplications/curated-thoughts/commit/8388d2455fb58a4a3c12ee4c90556d5184ea3b71))

### Bug Fixes

* **phase-8-plan-b:** register overlay command under its frontend wire name ([902eeb8](https://github.com/equationalapplications/curated-thoughts/commit/902eeb8bdb6f41cb94d5f18a5ce2ef7b7e072386))
* **shell:** clear peek target on vault switch; drop deprecated word-break ([a718add](https://github.com/equationalapplications/curated-thoughts/commit/a718add2046a57139cc9ad715a8216e04b7877ed))

## [1.19.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.18.0...v1.19.0) (2026-08-21)

### Features

* **chunks:** resolve_chunk_overlay Tauri command + frontend binding ([9bddf74](https://github.com/equationalapplications/curated-thoughts/commit/9bddf74fdd8b4378e4e573c0485b6c3f56658c2c))
* **commit:** write content_hash on every evidence commit ([c30f141](https://github.com/equationalapplications/curated-thoughts/commit/c30f141458c1beed4dc5b9733bbc7dccab8ba074))
* **db:** add compute_chunk_hash for stable content-derived ids ([32fa105](https://github.com/equationalapplications/curated-thoughts/commit/32fa105de7c09a82dacbd5b98f2986aac495771a))
* **db:** bulk content_hash migration (idempotent, transactional, progress events) ([806e27a](https://github.com/equationalapplications/curated-thoughts/commit/806e27a9943fffd0b91f2f96456ae230b09b9ee8))
* **db:** bulk content_hash migration preserves embeddings + relationships ([b11043c](https://github.com/equationalapplications/curated-thoughts/commit/b11043cc9b9d5fdbe4fb7ace51731a28f0f07a56))
* **db:** schema V9 adds chunks.content_hash + pipeline computes it on ingest ([064c4d7](https://github.com/equationalapplications/curated-thoughts/commit/064c4d727fa76114f39b9f796e3595167f7e88d2))
* **editor:** hash-based line-range overlay (replaces heading-text match) ([4ca1d48](https://github.com/equationalapplications/curated-thoughts/commit/4ca1d4863b4ca705fb614acafaa97dd12256bba9))
* **editor:** inject line metadata into BlockNote + cached line-to-block map ([1f703a0](https://github.com/equationalapplications/curated-thoughts/commit/1f703a09d7159f81227ad6c7965807f79af69685))
* **entities:** source_docs join on content_hash (stable chunk id) ([edc841a](https://github.com/equationalapplications/curated-thoughts/commit/edc841a159e71f1062c756989725dce5375a2598))
* **startup:** run chunk_hash migration at first start, emit progress events ([10372e8](https://github.com/equationalapplications/curated-thoughts/commit/10372e8e11b38458ef051d38a9cb922ab0e0c99b))
* **ui:** SplashScreen + AppShell mount for chunk-hash migration ([c2f7cb2](https://github.com/equationalapplications/curated-thoughts/commit/c2f7cb22f5865a967ef997b9d5e3f4306844ec68))

### Bug Fixes

* **editor:** hide source-moved notice when × clicked ([1daa011](https://github.com/equationalapplications/curated-thoughts/commit/1daa011b30753f29bd69f2830ef76dd80e4a235d))
* **editor:** wire auto-dismiss after 1.5s for chunk overlay ([e2ba5c7](https://github.com/equationalapplications/curated-thoughts/commit/e2ba5c72c7a8f2b5ec1098aacf95f730f1d095a5))
* **phase-9:** address 3 post-review findings before merge ([c1e1735](https://github.com/equationalapplications/curated-thoughts/commit/c1e1735c51c86c1924c9bd2a9d3afe93d24e836a))
* **phase-9:** address 4 review findings before PR ([fae40bf](https://github.com/equationalapplications/curated-thoughts/commit/fae40bfe89a9dbd6f43e023d712508fdda96f671)), closes [#1](https://github.com/equationalapplications/curated-thoughts/issues/1) [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) [#4](https://github.com/equationalapplications/curated-thoughts/issues/4)
* **phase-9:** address CodeRabbit review feedback before PR ([42729c5](https://github.com/equationalapplications/curated-thoughts/commit/42729c50e79bd309e450182fe14d32dc5cc82a84)), closes [#43](https://github.com/equationalapplications/curated-thoughts/issues/43)

## [1.18.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.17.1...v1.18.0) (2026-08-20)

### Features

* **brain:** pass source_docs chunk ids through fact source chips ([b07afca](https://github.com/equationalapplications/curated-thoughts/commit/b07afcac6a8a7d5853caa68c726574be77df6c6e))
* **entities:** surface chunk ids in source_docs_from_ref ([a2ca99e](https://github.com/equationalapplications/curated-thoughts/commit/a2ca99ed6567f449db8388055909560764cec814))

## [1.17.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.17.0...v1.17.1) (2026-08-20)

### Bug Fixes

* **brain:** suppress empty Connections sections when embedder is unavailable ([#38](https://github.com/equationalapplications/curated-thoughts/issues/38)) ([0e6833a](https://github.com/equationalapplications/curated-thoughts/commit/0e6833a59e9d57c8d7c2d18f796881b22213a401))

## [1.17.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.16.0...v1.17.0) (2026-08-19)

### Features

* **brain:** [[Entity]] autocomplete in summary editor ([4ae049b](https://github.com/equationalapplications/curated-thoughts/commit/4ae049bbd42826e6a9ac0a45b0efc5c92889dd5e))
* **brain:** entity sort picker (recently updated / name / created) ([e54c57f](https://github.com/equationalapplications/curated-thoughts/commit/e54c57f8e1cad91807d9f7a7efd2996e54805c55))
* **brain:** expose OKF v0.2 fields on EntityFact ([8c30907](https://github.com/equationalapplications/curated-thoughts/commit/8c3090706c235dc907eece8c4604b224fae52ff9))
* **brain:** per-fact '…' power-layer menu with OKF v0.2 provenance ([f16eabf](https://github.com/equationalapplications/curated-thoughts/commit/f16eabf1d2aac2c982a26cbeb42cb0aaf9158e1b))
* **brain:** WikilinkText resolves names and styles broken links ([e611db6](https://github.com/equationalapplications/curated-thoughts/commit/e611db6e7f9daee8d708ce32b3dbb0838aab0a5b))
* **health:** inline feature notice when embedder or generation is down ([8e43a0b](https://github.com/equationalapplications/curated-thoughts/commit/8e43a0b7416c51944a89eb8f9ea3ffe561e8650f))
* **library:** chunk-level deep-link highlight ([2b715f7](https://github.com/equationalapplications/curated-thoughts/commit/2b715f7c135622359e6d7971739edcc0bf096aa0))
* **modes:** per-mode empty states (Brain, Library, Review) ([3b86ddd](https://github.com/equationalapplications/curated-thoughts/commit/3b86dddaf192a9a0f34ae4f63ffc326420e34a10))
* **okf:** default export to llm-wiki/2 + okf_version 0.2 ([bf2b81a](https://github.com/equationalapplications/curated-thoughts/commit/bf2b81a8e06633fb82042a34908b7fed3c3f8dfc))
* **okf:** emit v0.2 frontmatter from fact_file / task_file ([de35deb](https://github.com/equationalapplications/curated-thoughts/commit/de35debbce8c3c97a0d2802c9ae59ddd130b9756))
* **okf:** extend WikiFact/WikiTask typed models with v0.2 fields ([ab67c28](https://github.com/equationalapplications/curated-thoughts/commit/ab67c28776f7bdad586e1c6c07e21252e2ac4ebe))
* **okf:** flow-mapping frontmatter parser for v0.2 emit/read ([e9f30df](https://github.com/equationalapplications/curated-thoughts/commit/e9f30df8bebd397e1cf84dc72bf9c28b9a7afbe5))
* **okf:** v0.2 read path + status-rename rule + persist v0.2 columns on import ([74ab50d](https://github.com/equationalapplications/curated-thoughts/commit/74ab50d9c37d895ccb238d7c161d55f619fb23ca))
* **styles:** power menu, sort picker, provider notice, anchor highlight ([754306f](https://github.com/equationalapplications/curated-thoughts/commit/754306ff993c7e05503c5bce186d7044d803010c))

### Bug Fixes

* **brain:** dedup listEntities round-trips in WikilinkText resolver ([5f4411e](https://github.com/equationalapplications/curated-thoughts/commit/5f4411e8258c3983b2dad48d503de13de61858cc))
* **brain:** handle listEntities rejection silently in WikilinkText ([e28b233](https://github.com/equationalapplications/curated-thoughts/commit/e28b2331d88db6e7c188908a9de9f2aa14fb7123))
* **brain:** keep WikilinkText resolver in sync with entity list changes ([3aeb845](https://github.com/equationalapplications/curated-thoughts/commit/3aeb84598cc1bf7f60c5cfa7e272011904436d83))
* **brain:** render SuggestionMenuController as child of BlockNoteView ([78b336d](https://github.com/equationalapplications/curated-thoughts/commit/78b336df8b634eb85dc306c223d024a3193a4c9d))
* **brain:** return Promise<void> from ensureResolver to satisfy discriminated-union narrowing ([c657fe0](https://github.com/equationalapplications/curated-thoughts/commit/c657fe0c7ea48f9071b2cea9522752193e22d348))
* **ci:** unstick apt-get update on Ubuntu 22.04 runners ([d6bd9b2](https://github.com/equationalapplications/curated-thoughts/commit/d6bd9b2fb36ebb630aa7a03b3183e2eccc29261a))
* **ci:** wrap apt-get update with process-level 5m timeout ([f8fe40e](https://github.com/equationalapplications/curated-thoughts/commit/f8fe40ecaa6f5a6cc69d29a76371dc2a63288c63))
* **health:** label BrainMode feature correctly + gate ConnectionsPanel ([aaded88](https://github.com/equationalapplications/curated-thoughts/commit/aaded881fafbf134a04f185d765dffb74032f025))
* **okf:** capture URLs regardless of protocol casing in # Citations fallback ([c971570](https://github.com/equationalapplications/curated-thoughts/commit/c97157091bc5747563f76de5ae8879d949352bdf))
* **okf:** convert YAML flow text to JSON in v0.2 columns ([92fbab5](https://github.com/equationalapplications/curated-thoughts/commit/92fbab5114f824fa407c216f0af80ad6ae8620ca))
* **okf:** gate LLM_WIKI_PROFILE_V2 import to test builds ([efa1644](https://github.com/equationalapplications/curated-thoughts/commit/efa164404f2efca72072df64194d7327a50bfefc))
* **okf:** profile-aware writer so v0.1 export is genuinely v0.1-shaped ([0eba0c6](https://github.com/equationalapplications/curated-thoughts/commit/0eba0c69bcb20592998929e1b3b389d3d8512e95))
* **okf:** read v0.2 columns on bundle import; update stale phase-7 tests ([8ef1dc5](https://github.com/equationalapplications/curated-thoughts/commit/8ef1dc50de2c1d803c4aba94c1eb7fc6cc49f33a))
* **okf:** require valid lifecycle status when classifying tasks as v0.2 ([b1ea5dc](https://github.com/equationalapplications/curated-thoughts/commit/b1ea5dc6593f58f91c87b827e19588170ad4cc33))
* **okf:** share verified_at parsers between fact and task files ([bd0a0f5](https://github.com/equationalapplications/curated-thoughts/commit/bd0a0f5ed1e7548ff432b44768e21947646bc15f))
* **review:** address Phase 7 fifth review pass ([3088829](https://github.com/equationalapplications/curated-thoughts/commit/308882991a566946ad517f932b3949dbd660ceb1))
* **review:** address Phase 7 fourth CodeRabbit pass ([a89dc5d](https://github.com/equationalapplications/curated-thoughts/commit/a89dc5d15fefa9ba6cc01dc65c394de73e88a0db))
* **review:** address Phase 7 Plan A+B CodeRabbit review follow-ups ([e20b97d](https://github.com/equationalapplications/curated-thoughts/commit/e20b97ddccba1c0013acf5d51e7e1532d079a095)), closes [#34](https://github.com/equationalapplications/curated-thoughts/issues/34)
* **review:** address Phase 7 second CodeRabbit pass ([a9f4dac](https://github.com/equationalapplications/curated-thoughts/commit/a9f4dacf0f3878513502377db70ee589b1ececd1))
* **review:** address Phase 7 third CodeRabbit pass ([87452df](https://github.com/equationalapplications/curated-thoughts/commit/87452df101437b38a3a1e5237b542c05ea036e0d))
* **shell:** split EditorPane doc-load from anchor-highlight ([fb260c4](https://github.com/equationalapplications/curated-thoughts/commit/fb260c486d2a8b550cf25d4d92f322f27323a771))

## [1.16.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.15.0...v1.16.0) (2026-08-18)

### Features

* add activity feed panel and mode rail with error handling ([863dba3](https://github.com/equationalapplications/curated-thoughts/commit/863dba3fd8bce921515645a024c20356ea9204bb))
* **audit:** log MCP/bridge tool calls to curated_agent_log with 90-day pruning ([73406d0](https://github.com/equationalapplications/curated-thoughts/commit/73406d02549a110559be48002ac3d7c9bae73150))
* **errors,review:** background error feed with retry + OS proposal notifications ([92f7b29](https://github.com/equationalapplications/curated-thoughts/commit/92f7b29533e272d991a442c70477424799cb0aaa))
* **maintenance:** write healed events for repaired entities ([3a88f75](https://github.com/equationalapplications/curated-thoughts/commit/3a88f75f3c5b853fc5b751a93962c07bdb6686dc))
* **okf:** write exported event on bundle export ([ed97f4b](https://github.com/equationalapplications/curated-thoughts/commit/ed97f4b35620e18eae7f06f77a7e90afa548d49f))
* **shell:** timeline/tasks modes, live activity feed, nav wiring ([4534cb6](https://github.com/equationalapplications/curated-thoughts/commit/4534cb674a60ca21e680100257c608181c8e7e98))
* **styles:** timeline, tasks, activity feed styles ([5da7636](https://github.com/equationalapplications/curated-thoughts/commit/5da7636f477fa834a51fd066ba44965d82e3fd1f))
* **tasks:** tasks mode grouped by entity with manual create ([3825203](https://github.com/equationalapplications/curated-thoughts/commit/3825203bd1537476fd877140f9c40df12cbe2c24))
* **timeline:** global list_events query + tasks CRUD API with outbox CDC ([98e5cc3](https://github.com/equationalapplications/curated-thoughts/commit/98e5cc35b119b685d0994954b0f0596dacaa675a))
* **ui:** tauri bindings for timeline and tasks ([8dd3d75](https://github.com/equationalapplications/curated-thoughts/commit/8dd3d7538f338fd25a10c72babbd7f6bcd6c00b3))

### Bug Fixes

* add .worktrees to gitignore ([d9833bf](https://github.com/equationalapplications/curated-thoughts/commit/d9833bf11c3eeaa830bf0818d0c3aec03ae6dfb4))
* address code-review findings on Phase 5 ([930f913](https://github.com/equationalapplications/curated-thoughts/commit/930f9133ee77823ce822978bb0bef5c5477e148d))
* address PR review comments for Phase 5 implementation ([e3e4d53](https://github.com/equationalapplications/curated-thoughts/commit/e3e4d5342726c52cbdec0c531a90d11f50d084a8))
* **errorFeed:** refresh snapshot reference so useSyncExternalStore re-renders ([353abff](https://github.com/equationalapplications/curated-thoughts/commit/353abff1bcbe32a9f6038fcdaecebb73cbf2a97c))
* **events:** composite (created_at_ms, id) cursor so same-ms events paginate ([493f4b3](https://github.com/equationalapplications/curated-thoughts/commit/493f4b32ac3b440440821e5afd3f2b0cba873ed8))
* **events:** resolution events use approved/rejected taxonomy per backend spec ([426991d](https://github.com/equationalapplications/curated-thoughts/commit/426991d0d853c14a27e2aee9242dfca98abcaaf1))
* **librarian:** propagate synthesized-event write failures ([0d431cf](https://github.com/equationalapplications/curated-thoughts/commit/0d431cf76481f50f50dec9b744bf5c5f3cd22b69))
* **review:** actually wire inline edited_payload editing (Task 16) ([294f2c3](https://github.com/equationalapplications/curated-thoughts/commit/294f2c39c267c50af4307ccc5d74d718f2fb2296))
* sync Rust DDL with core-llm-wiki 5.5.1 and fix lint errors ([aeeae85](https://github.com/equationalapplications/curated-thoughts/commit/aeeae85247d622412e22a3664725a327a8673cc4))
* **tasks:** address CodeRabbit review on TasksMode ([b541466](https://github.com/equationalapplications/curated-thoughts/commit/b5414665d16e776d817f562b15c3df47cf47131a))

## [1.15.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.14.0...v1.15.0) (2026-07-07)

### Features

* **brain:** add frontend bindings for entity connections and fact CRUD ([ac6c5c8](https://github.com/equationalapplications/curated-thoughts/commit/ac6c5c8d18fb71cb21b04347377f7e6792682855))
* **brain:** composed entity page (header, summary, facts, strips) ([7f4558b](https://github.com/equationalapplications/curated-thoughts/commit/7f4558b25a2ef3d8f58937cb677af88407b974bc))
* **brain:** connections and fact CRUD tauri commands ([0e83b62](https://github.com/equationalapplications/curated-thoughts/commit/0e83b62f18eeeef29caaf8f2dc1651aac8f110b8))
* **brain:** connections panel (backlinks + edges by type) ([cb3de88](https://github.com/equationalapplications/curated-thoughts/commit/cb3de88f634a8f917e51c4423ea98dc8fb932246))
* **brain:** entity connections query (edges + wikilink backlinks) ([e67d33a](https://github.com/equationalapplications/curated-thoughts/commit/e67d33af5e08939c883d5708fe11c0d19bac0fbf))
* **brain:** entity list hook ([ef58aa0](https://github.com/equationalapplications/curated-thoughts/commit/ef58aa03892e0c6eddb5dddd872d82fe8def5bd5))
* **brain:** entity list sidebar with grouping, filter, create ([6cca7ce](https://github.com/equationalapplications/curated-thoughts/commit/6cca7ce7ee3d6b28726e13b0e4e1ea2dd3d265e9))
* **brain:** entity summary section with BlockNote editing ([ab41b1c](https://github.com/equationalapplications/curated-thoughts/commit/ab41b1c3adbe09d6d45d39d6b5dc3c3cd64e8444))
* **brain:** entity-first BrainMode layout ([52cc2af](https://github.com/equationalapplications/curated-thoughts/commit/52cc2af97cbe941f02e0ec243d35559185f99b3d))
* **brain:** fact card with inline edit, archive, source chips ([0364f19](https://github.com/equationalapplications/curated-thoughts/commit/0364f195d694cf17eb5034f02277f32955812114))
* **brain:** fact update and archive with outbox rows ([be3b03b](https://github.com/equationalapplications/curated-thoughts/commit/be3b03bf60567919c0be148e4c336f5c15c254e9))
* **brain:** phase 4 styles and spec status update ([5267159](https://github.com/equationalapplications/curated-thoughts/commit/5267159cf42b2af99b8b988dbc4944852f0dcdb1))
* **brain:** resolve fact source documents from source_ref ([78b3ea6](https://github.com/equationalapplications/curated-thoughts/commit/78b3ea6e1b02f3a3b9c8ba57be221ed2671847ab))
* **brain:** wikilink chip rendering ([a2d33c8](https://github.com/equationalapplications/curated-thoughts/commit/a2d33c8ba278d771096abd777322f45073ad0959))
* **shell:** cross-mode navigation with back/forward history ([5d5b851](https://github.com/equationalapplications/curated-thoughts/commit/5d5b85155d1fff6159df38cdde66950ffe4dffa3))
* **shell:** navigation history hook for cross-mode routing ([1251bcc](https://github.com/equationalapplications/curated-thoughts/commit/1251bcc4a3c693f5abb97e89ad5b5a3867e7cb17))

### Bug Fixes

* address PR [#31](https://github.com/equationalapplications/curated-thoughts/issues/31) review feedback ([82d67a5](https://github.com/equationalapplications/curated-thoughts/commit/82d67a5ff5ed8eda9392f76cac202b1611c25f04))
* **brain:** add entity validation to update/archive_fact ([b9bd02a](https://github.com/equationalapplications/curated-thoughts/commit/b9bd02a4fc2f31be4e13256b264d22c6ec1e7e70))

### Performance Improvements

* **brain:** batch-load endpoint labels to fix N+1 query issue ([e9a0cb5](https://github.com/equationalapplications/curated-thoughts/commit/e9a0cb5e7baaf4dc7d729c85184c64a1ba553995))

## [1.14.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.13.0...v1.14.0) (2026-07-07)

### Features

* **privacy:** enforce three-mode posture with Cloud Bridge gating ([a512051](https://github.com/equationalapplications/curated-thoughts/commit/a512051bfc88c4a893dd1d11ea98da364140016d))

### Bug Fixes

* **privacy:** remove unused refresh callback from usePrivacyMode ([0a57454](https://github.com/equationalapplications/curated-thoughts/commit/0a57454c38688511ca80be634cb24095752c0075))
* **test:** make provider rollback init-failure test runner-independent ([2f16c0f](https://github.com/equationalapplications/curated-thoughts/commit/2f16c0ffc3f62d440d27a68e963a6fd3ec273b36))
* **test:** skip keyring in provider rollback init-failure test ([6a2d0d2](https://github.com/equationalapplications/curated-thoughts/commit/6a2d0d24b4844909b24828199b6ff4f3d7ad7f59))

## [1.13.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.12.0...v1.13.0) (2026-07-06)

### Features

* **okf:** implement profile-v1 bundle import/export end-to-end ([96e97fc](https://github.com/equationalapplications/curated-thoughts/commit/96e97fc70e0e2910912fc62a25346a9664a18f77))

### Bug Fixes

* **okf:** address PR review feedback on bundle fidelity and UX ([91b3176](https://github.com/equationalapplications/curated-thoughts/commit/91b317647917d114b4852f4ed1149c20265abad0))
* **okf:** restore created_at param on import audit event INSERT ([bb5b9bc](https://github.com/equationalapplications/curated-thoughts/commit/bb5b9bc16515c6c23fdf2dd98785ba5ac6c77803))
* **test:** supply NOT NULL wiki fixture columns for MCP integration ([8d2f251](https://github.com/equationalapplications/curated-thoughts/commit/8d2f25114cbd19744fefb2d869da2a2efb86544a))

## [1.12.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.11.1...v1.12.0) (2026-07-06)

### Features

* **review:** Phase 2 slices 3–4 — per-item toggles and entity-aware diff ([f60d019](https://github.com/equationalapplications/curated-thoughts/commit/f60d0199c486272d6f685bac310f46d6cbd1010c))

### Bug Fixes

* **review:** address PR review feedback on diff and approvals ([859eb0d](https://github.com/equationalapplications/curated-thoughts/commit/859eb0db5af308fac369d7ea33a3452b97097f98))

## [1.11.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.11.0...v1.11.1) (2026-07-06)

### Bug Fixes

* **release:** refresh tools lockfile during version bumps ([235ceaf](https://github.com/equationalapplications/curated-thoughts/commit/235ceafb5efd004631b029f1f471785566421b94))

## [1.11.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.10.0...v1.11.0) (2026-07-06)

### Features

* **review:** wire Phase 2 queue to V7 proposal API (Slice 1) ([ace568d](https://github.com/equationalapplications/curated-thoughts/commit/ace568d648a7785f3222b29e63b7720861f09ddb))

### Bug Fixes

* **ci:** scope outbox tests to lib crate to avoid linker OOM ([2625e42](https://github.com/equationalapplications/curated-thoughts/commit/2625e4266308e866f99eef8e391128e9a6eeacf5))
* **ci:** silence rustc warnings in outbox test build ([94cef6f](https://github.com/equationalapplications/curated-thoughts/commit/94cef6f4ab42bc43bab67978b02f79bb3055be5f))
* **review:** address PR review feedback on proposal detail loading ([b5c026a](https://github.com/equationalapplications/curated-thoughts/commit/b5c026a3628371b175cea2c822acea9632128141))
* **review:** handle null proposal detail without duplicate error ([13c88c1](https://github.com/equationalapplications/curated-thoughts/commit/13c88c10940a5dd3b74f31da4568591ea388b8b4))
* **review:** harden V7 proposal desk wiring from review feedback ([a27f70d](https://github.com/equationalapplications/curated-thoughts/commit/a27f70d8eb97ea2daece98fb15955d5afd7b327f))
* **review:** surface queue errors in empty state and clear stale data ([2d10c3f](https://github.com/equationalapplications/curated-thoughts/commit/2d10c3fc28e5d8569cf583c58b59e5d7841bac49))

## [1.10.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.9.0...v1.10.0) (2026-07-06)

### Features

* **api:** add entity CRUD and retire wiki ingest post-V7 ([ff1bef7](https://github.com/equationalapplications/curated-thoughts/commit/ff1bef7c3571663796e5e1b693799273142f204f))
* **api:** add proposal Tauri commands and legacy review shims ([7a3c571](https://github.com/equationalapplications/curated-thoughts/commit/7a3c5710651ffcfdbb169dfa783b3aa9e886b943))
* **db:** add curated proposal store with supersede and evidence hydration ([ad67fbe](https://github.com/equationalapplications/curated-thoughts/commit/ad67fbe6f3fdddb1eb54fd35fcb73c6ea782c3cd))
* **db:** add llm_wiki outbox CDC format matching core-llm-wiki@4.9.0 ([5094a9a](https://github.com/equationalapplications/curated-thoughts/commit/5094a9a4405a5ed64574f77c12a55eb163fd08bb))
* **db:** add resolve_proposal commit path with outbox staging ([19cda50](https://github.com/equationalapplications/curated-thoughts/commit/19cda5083f1cb6356e856231ff58835f21cfdb5c))
* **db:** add V7 OKF schema, DDL compat guard, and migration fixtures ([54c887b](https://github.com/equationalapplications/curated-thoughts/commit/54c887b8c635615f78dfa5ced057cf91859773eb))
* **db:** verify llm_wiki columns at startup against pinned package schema ([1d459a7](https://github.com/equationalapplications/curated-thoughts/commit/1d459a78efc8e4c9c27adb4877157bcd316bf329))
* **librarian:** replace wiki page synthesis with OKF JSON proposals ([8bd1bd1](https://github.com/equationalapplications/curated-thoughts/commit/8bd1bd1104b075696bd710b63a9d10ae60356bc6))
* **review:** ship three-column editorial desk (Phase 2 UX vision) ([c43dddb](https://github.com/equationalapplications/curated-thoughts/commit/c43dddb1ac694af297786186b7769fb00058e881))
* **ui:** replace modals with mode-based shell (Phase 1 UX vision) ([8f9e8c1](https://github.com/equationalapplications/curated-thoughts/commit/8f9e8c129b8fabe49798a8a73471b479e7a2b6d0))

### Bug Fixes

* address CodeRabbit review on spec links and CI setup ([7e114db](https://github.com/equationalapplications/curated-thoughts/commit/7e114dbdf4ae9a421cc12e40019710d613e44eb5))
* **ci:** install node deps before Rust tests for DDL compat guard ([9ec10e7](https://github.com/equationalapplications/curated-thoughts/commit/9ec10e7e73dee12bde2c454726d5e1299d3e5d2e))
* repair syntax errors breaking CI build ([8f2a53f](https://github.com/equationalapplications/curated-thoughts/commit/8f2a53f7c8bfd1c785677f9806e12440c6f603a3))
* **review:** guard readDocument effect against stale page switches ([9d71af2](https://github.com/equationalapplications/curated-thoughts/commit/9d71af201ec367829f11eeb4800ae7b5b0ad3cc3))
* **test:** seed V7 llm_wiki_entries columns in MCP integration test ([d13d366](https://github.com/equationalapplications/curated-thoughts/commit/d13d366b04947033451947e71765bf190a635bb1))

## [1.9.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.8.0...v1.9.0) (2026-07-05)

### Features

* **cloud_bridge:** align desktop bridge with Clanker wire protocol ([ae3f008](https://github.com/equationalapplications/curated-thoughts/commit/ae3f0081a89f6cb6ca8202a0139fff24d734202b))

### Bug Fixes

* **cloud_bridge:** address PR review and flaky no_ping_before_ready test ([fbb6c82](https://github.com/equationalapplications/curated-thoughts/commit/fbb6c82b17e68b2b6a51eba4278f85f0063aadda))
* **cloud_bridge:** refresh liveness only on well-formed frames ([26a59e6](https://github.com/equationalapplications/curated-thoughts/commit/26a59e69e53e256b75b5560429f6d355dcc419c0))

## [1.8.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.7.0...v1.8.0) (2026-07-01)

### Features

* add Clanker cloud bridge for remote vault tool dispatch ([6a834c7](https://github.com/equationalapplications/curated-thoughts/commit/6a834c712571bd839a03e8f5a72b5bc237db9443))

### Bug Fixes

* address Copilot review feedback on cloud bridge PR ([dcfeffa](https://github.com/equationalapplications/curated-thoughts/commit/dcfeffabf7d66dbac7572cd919996e0b5d154974))
* address PR [#21](https://github.com/equationalapplications/curated-thoughts/issues/21) review feedback for cloud bridge hardening ([16e0398](https://github.com/equationalapplications/curated-thoughts/commit/16e03985bfaa6db40535ebf9d097911413fce57e))

## [1.7.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.6.0...v1.7.0) (2026-06-24)

### Features

* **mcp:** add wiki graph tools for Active Librarian memory ([448b392](https://github.com/equationalapplications/curated-thoughts/commit/448b392fc07bc684aa343adf1242dda0d2535cd5))

### Bug Fixes

* **mcp:** address CodeRabbit review on wiki graph tools ([55e2cc7](https://github.com/equationalapplications/curated-thoughts/commit/55e2cc700e86fe9ee37ad7784ff1ec4eeb69523a))
* **mcp:** align wiki_graph scoring and traversal with tieredRead ([7b4195d](https://github.com/equationalapplications/curated-thoughts/commit/7b4195da31411e82a7d40813c16edf4224cd89ea))

## [1.6.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.5.1...v1.6.0) (2026-05-29)

### Features

* **byoi:** complete provider routing, fastembed bootstrap, and sidecar download progress ([c148eef](https://github.com/equationalapplications/curated-thoughts/commit/c148eefe8532ece88fdef0002236a54aa460ce2d))

### Bug Fixes

* **byoi:** make provider config writes safe, protect download paths, and harden sidecar routing ([0c374b3](https://github.com/equationalapplications/curated-thoughts/commit/0c374b314cc98f2d16fa683624ba0d0786522be9))
* improve provider rollback, local embedding routing, and setup accessibility ([7cdf516](https://github.com/equationalapplications/curated-thoughts/commit/7cdf516de0cad221806d44d3407f6847f29178d5))
* pass required WikiBusyError args for provider-not-ready mapping ([328f5b4](https://github.com/equationalapplications/curated-thoughts/commit/328f5b41b3a51096614c284c9a0b046bb3f8918b))
* preserve provider state on rollback failure and normalize docs to pnpm ([5dfc956](https://github.com/equationalapplications/curated-thoughts/commit/5dfc9569278ef5b9878bbcbebe8eba918ba4b228))
* preserve setup completion on skip and stabilize sidecar provider lifecycle ([5493b5a](https://github.com/equationalapplications/curated-thoughts/commit/5493b5a31d2cdc42ad98824106271156fda143ac))
* **release:** support pnpm lockfile in semantic-release config ([ac48a87](https://github.com/equationalapplications/curated-thoughts/commit/ac48a872bd5ca5450c3d2b1cadae5ede6ac28c11))
* **test:** restore CURATED_BRAIN_DIR in folder_rules tests and fix sidecar summary model selection ([132d083](https://github.com/equationalapplications/curated-thoughts/commit/132d083d49385c912ebd0f2031702828067c62ad))

## [1.5.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.5.0...v1.5.1) (2026-05-24)

### Bug Fixes

* **windows:** compare GetConsoleWindow() to null_mut() not 0 ([7bdf905](https://github.com/equationalapplications/curated-thoughts/commit/7bdf905d5188e44d5a5076a7c0af6911bf296a55))

## [1.5.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.4.0...v1.5.0) (2026-05-24)

### Features

* **mcp:** add mcp_server module with vault_semantic_search and vault_related_chunks tools ([046f382](https://github.com/equationalapplications/curated-thoughts/commit/046f38204e1a4071eccae0499d45d914b990753e))
* **mcp:** add mcp-server feature flag with rmcp/schemars optional deps ([07ecdd9](https://github.com/equationalapplications/curated-thoughts/commit/07ecdd9bb5d18388a051f67c35b770111309c70b))
* **mcp:** expose mcp_server module from lib under mcp-server feature ([770435e](https://github.com/equationalapplications/curated-thoughts/commit/770435ef4548ef8087f8247fce89a1dc1dedabad))
* **mcp:** multi-call dispatch — --mcp flag routes to stdio MCP server, GUI hides Windows console at runtime ([9cc0a8d](https://github.com/equationalapplications/curated-thoughts/commit/9cc0a8dc9a9e8e41cde41dd655374e40cb060b0e))
* **settings:** add AgentIntegrationPanel with MCP config snippet ([1836fb1](https://github.com/equationalapplications/curated-thoughts/commit/1836fb11f626a19406f2d8cc98e49afadb88c126))
* **settings:** add get_brain_dir Tauri command for absolute brain dir IPC ([984b212](https://github.com/equationalapplications/curated-thoughts/commit/984b212ded66500500a7b3677fdfa0fbf85ef953))
* **settings:** resolve brainDir via Tauri IPC instead of navigator.platform heuristic ([f4c8336](https://github.com/equationalapplications/curated-thoughts/commit/f4c833635841651f38b75b835f57011ba2272bbf))
* **settings:** wire AgentIntegrationPanel into SettingsModal ([d796fa1](https://github.com/equationalapplications/curated-thoughts/commit/d796fa18e0a523bbae3b9c5fbd609f49ce66c92f))

### Bug Fixes

* **frontend:** resolve TypeScript CI failure in AgentIntegrationPanel test ([09cbee4](https://github.com/equationalapplications/curated-thoughts/commit/09cbee4bda8f72ede0395fc73782ad0c8f7ef722))
* **mcp-server:** rename vault path normalization variable in build_path_candidates ([e95cf82](https://github.com/equationalapplications/curated-thoughts/commit/e95cf8296d7952492471a32443b36e262aa3da01))
* **mcp-server:** validate MCP doc_path input with vault-safe normalization ([792249d](https://github.com/equationalapplications/curated-thoughts/commit/792249de6602a20956ff6f80ba770903a13b6a18))
* **mcp:** address PR review — correct CARGO_BIN_EXE env var name, set_default subscriber guard, remove outbox from MCP mode, gate FreeConsole to release builds ([4c3ce30](https://github.com/equationalapplications/curated-thoughts/commit/4c3ce30e89083c8b956485a1d0cbe813108b862c))
* **mcp:** address PR review — invalid ARIA role, limit clamp, brainDir loading state, CI comment ([23380b0](https://github.com/equationalapplications/curated-thoughts/commit/23380b0b4e28bdc65be189ab9e1c704649aa5455))
* **mcp:** address unresolved MCP review feedback ([ccb841f](https://github.com/equationalapplications/curated-thoughts/commit/ccb841f9699b9ee3c6a44700f2bbd0e041fc1abf))
* **mcp:** guard against empty strip_prefix result in normalize_vault_path ([edf439a](https://github.com/equationalapplications/curated-thoughts/commit/edf439a1951389971f8ccfd7a58bbedda52d7442))
* **mcp:** guard clipboard fallback and tolerate non-UTF8 binary paths ([9f68723](https://github.com/equationalapplications/curated-thoughts/commit/9f687239f0f0625779ee407aeafefa1a75b8c1fd))
* **mcp:** guard SettingsModal async update, use shallow CI checkout, and clarify legacy curated-thoughts-mcp doc ([85e4f69](https://github.com/equationalapplications/curated-thoughts/commit/85e4f69fb16135b39a493e019d6991b12d65bac2))
* **mcp:** handle brain dir errors and tighten MCP path handling ([5a45a3b](https://github.com/equationalapplications/curated-thoughts/commit/5a45a3b5f054922b3803bb6c02219d2c8f3e7fb5))
* **mcp:** harden MCP path validation, isolate blocking DB work, and restore clipboard test state ([c59ba16](https://github.com/equationalapplications/curated-thoughts/commit/c59ba16c859b9f6e9ad1982f290cf4f3f9bdc61a))
* **mcp:** improve clipboard fallback, preserve Windows console, and grant cache permissions in CI ([b86d532](https://github.com/equationalapplications/curated-thoughts/commit/b86d5325decb09f0c1f525ca76b69ea3cba8569e))
* **mcp:** make MCP tracing setup robust when global subscriber already exists ([74b526d](https://github.com/equationalapplications/curated-thoughts/commit/74b526d2834e1bfa130a0fbce8f646ad094d0cf0))
* **mcp:** narrow mutex scope in vault_semantic_search; gate Unix path tests ([7e401c6](https://github.com/equationalapplications/curated-thoughts/commit/7e401c6ac915187c52a946d4cfdbb4c3c91e48de))
* **mcp:** normalize absolute doc paths in vault_related_chunks to vault-relative form ([a1ad206](https://github.com/equationalapplications/curated-thoughts/commit/a1ad20604ce63a1c922212aa82f9d025e2b349ca))
* **mcp:** preserve relative path first for build_path_candidates ([39340ab](https://github.com/equationalapplications/curated-thoughts/commit/39340ab6ba21eb98060ea5ebd6e1b155ee0d6365))
* **mcp:** prevent blocking runtime and harden vault path candidates ([40c9764](https://github.com/equationalapplications/curated-thoughts/commit/40c976417b345ddf3f576937f9a9ab85e5259aec))
* **mcp:** remove redundant vault.join candidate, fix relative-path ordering in build_path_candidates ([f433bc1](https://github.com/equationalapplications/curated-thoughts/commit/f433bc17a60347648dc23b7f6684a4d4db541267))
* **mcp:** resolve binary path and absolute vault path handling ([c0f17e0](https://github.com/equationalapplications/curated-thoughts/commit/c0f17e0424266c1b5041bfdd6913492696f5386f))
* **mcp:** resolve final review feedback and improve clipboard test ([b1742a4](https://github.com/equationalapplications/curated-thoughts/commit/b1742a4188cd8af66a408f4123f68b7486ddd65d))
* **mcp:** resolve PR review feedback for path handling, accessibility, and CI ([0907a0d](https://github.com/equationalapplications/curated-thoughts/commit/0907a0d7b5808c1e6cafd4acc76d76790071ce51))
* **mcp:** tighten path candidate handling and remove stale spec review commentary ([a03d423](https://github.com/equationalapplications/curated-thoughts/commit/a03d423dc42662d9b8150d0983a4de1513dbc168))
* **mcp:** use build_path_candidates + related_chunks_try_paths for vault-layout-agnostic path resolution ([33a544e](https://github.com/equationalapplications/curated-thoughts/commit/33a544ea82a569baacff5b8f33766843931208c2))
* **mcp:** use canonical brain DB parent dir in get_brain_dir and avoid redundant vault canonicalization in build_path_candidates ([41105e3](https://github.com/equationalapplications/curated-thoughts/commit/41105e3dafe22509e429608c579d53b02b26257b))
* **mcp:** use existing vault path normalization in MCP server and scope CI write permissions ([bf1a9d8](https://github.com/equationalapplications/curated-thoughts/commit/bf1a9d8f7c2c0e88fd99e9ba68e6bdc04a44ab33))
* **settings:** guard navigator.clipboard with optional chaining; add clipboard test ([1b3b1cd](https://github.com/equationalapplications/curated-thoughts/commit/1b3b1cd0b95849f8d97d533545eb508b72677f57))
* **settings:** prefer userAgentData.platform over deprecated navigator.platform; document stdout hygiene risk in mcp_server ([d70072d](https://github.com/equationalapplications/curated-thoughts/commit/d70072ddf87e3140c3a2c16280f3acd720d3034e))

## [1.4.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.3.2...v1.4.0) (2026-05-18)

### Features

* **outbox:** add fetch_pending and acknowledge SQLite helpers ([430dec4](https://github.com/equationalapplications/curated-thoughts/commit/430dec49bc4d342720bb069bc1a836889e2ac96b))
* **outbox:** add module skeleton — types, Sink trait, OutboxConfig ([89d6208](https://github.com/equationalapplications/curated-thoughts/commit/89d62087e09b62d6fcbfbbfdb3bead8d884d5a56))
* **outbox:** add PgSink and spawn_postgres_worker with sqlx ([4afe786](https://github.com/equationalapplications/curated-thoughts/commit/4afe7861ae20ad2bab0601645322e40ad3de9787))
* **outbox:** auto-init OutboxWorker in curated-thoughts-mcp from DATABASE_URL ([62451ee](https://github.com/equationalapplications/curated-thoughts/commit/62451ee541f287c0819bad4d187cdb8c23bcfe1f))
* **outbox:** enable outbox in core-llm-wiki config ([1af0843](https://github.com/equationalapplications/curated-thoughts/commit/1af08439c842fcfe432a646bb3a9ba50a52576f3))
* **outbox:** implement OutboxWorker and sync_batch with full test coverage ([1b91d9e](https://github.com/equationalapplications/curated-thoughts/commit/1b91d9e9dc02b64fac1caface9120a94ee9b4a63))
* **outbox:** wire OutboxWorker into Tauri — auto-init from DATABASE_URL, runtime commands ([5c0155d](https://github.com/equationalapplications/curated-thoughts/commit/5c0155da38e3c02ffa6e43c86d8bd1dbd64a007a))

### Bug Fixes

* align Tauri wiki adapter transaction callback with SQLiteAdapter type ([88d138a](https://github.com/equationalapplications/curated-thoughts/commit/88d138a5c3b4a49d4760c2f5f7fe76a5b5f8def4))
* **ci:** skip Postgres tests when DATABASE_URL is empty ([161cfc6](https://github.com/equationalapplications/curated-thoughts/commit/161cfc618429ec827bf217d03b5772175d8bf870)), closes [#10](https://github.com/equationalapplications/curated-thoughts/issues/10)
* **ci:** stabilize Ubuntu Postgres integration tests ([61147d2](https://github.com/equationalapplications/curated-thoughts/commit/61147d27412426a84778150dff8688622072dde1))
* cooperative outbox worker shutdown and restart on vault recovery ([defd5e6](https://github.com/equationalapplications/curated-thoughts/commit/defd5e665b45f0d61bec8ca2de821a0f98cb8032))
* **outbox:** add ::BIGINT cast on synced_at DEFAULT expression for Postgres compatibility ([ac94779](https://github.com/equationalapplications/curated-thoughts/commit/ac94779e7ca606dd42819e8ddc8fc6420f6ada0b))
* **outbox:** add table safety note and ?1..?N binding comment ([d6e3754](https://github.com/equationalapplications/curated-thoughts/commit/d6e375485e7ad5212ddb9aa27bf657892f293829))
* **outbox:** address 3 unresolved Copilot review threads ([f721360](https://github.com/equationalapplications/curated-thoughts/commit/f7213608f649ff863fce82646aa729ce08ba56da))
* **outbox:** address Copilot review — CI, sqlx deps, worker path + validation ([c312995](https://github.com/equationalapplications/curated-thoughts/commit/c31299545c64567cd7effd3bafdccf2f78545935))
* **outbox:** address Copilot review — error propagation, vault lifecycle, retry, cleanup ([42cac63](https://github.com/equationalapplications/curated-thoughts/commit/42cac63854da0c786c137684cc39822ecbca9cfa))
* **outbox:** address Copilot review — transaction atomicity, CI, opt-in outbox, recovery respawn ([31faf37](https://github.com/equationalapplications/curated-thoughts/commit/31faf3769966f1b20989049fdc124228a6e93f42))
* **outbox:** address PR review issues ([c6c0d4a](https://github.com/equationalapplications/curated-thoughts/commit/c6c0d4a58f0a9d0ffdeab0014775154ae53937bd))
* **outbox:** align Sink trait with Prisma adapter spec ([3158287](https://github.com/equationalapplications/curated-thoughts/commit/31582879af4989f47057b4c09aeb5b8f11ce7d38))
* **outbox:** alphabetical mod ordering, sentinel defaults doc comment ([5c4fa41](https://github.com/equationalapplications/curated-thoughts/commit/5c4fa410d0c219b617b4b8faf1dd628dede3f246))
* **outbox:** await worker shutdown on vault switch and normalize DATABASE_URL handling ([03bfbda](https://github.com/equationalapplications/curated-thoughts/commit/03bfbdad8a191dba5aa4971cb8646f2b65d46ae3))
* **outbox:** bound PgSink connect to 10s timeout per attempt ([d0b8d42](https://github.com/equationalapplications/curated-thoughts/commit/d0b8d427c262738d6b3f23b0d99393db61ceeb7d))
* **outbox:** derive SQLite path from live DbState in start_outbox_worker ([d7492b0](https://github.com/equationalapplications/curated-thoughts/commit/d7492b0a90c67aaccd58d47bb5c706ef1fce75d2))
* **outbox:** document run() sleep-first behavior and JoinHandle abort contract ([6bb1881](https://github.com/equationalapplications/curated-thoughts/commit/6bb1881930e265007f3e92dd7fb8c30921480f26))
* **outbox:** emit outbox-worker-started after recovery restart ([28611cd](https://github.com/equationalapplications/curated-thoughts/commit/28611cdb7673e3a7f2d8376240b56c7a76ddf777))
* **outbox:** harden table name validation, improve runtime outbox state, add sqlx macros feature ([6901f86](https://github.com/equationalapplications/curated-thoughts/commit/6901f86a68f9ab6ca921b13937770d9ef7d9b67e))
* **outbox:** make Postgres retry sleep cancelable ([f26f075](https://github.com/equationalapplications/curated-thoughts/commit/f26f075b8e46772da10c0b3352be557a30e1284c))
* **outbox:** preserve runtime outbox config across vault switch and swap wiki instance after setup ([7ca8854](https://github.com/equationalapplications/curated-thoughts/commit/7ca8854adfefeeb8f467464349e2c77b07fe8b1e))
* **outbox:** preserve runtime worker config, cancel promptly, and update frontend wiki provider ([933de14](https://github.com/equationalapplications/curated-thoughts/commit/933de143508e61ecfdb0f0dd23253048ba5467bf))
* **outbox:** report skipped insert failures from sync_batch ([a1944bd](https://github.com/equationalapplications/curated-thoughts/commit/a1944bd99b3f033c9be8f0fba7cd63d0461f0fa4))
* **outbox:** resolve PR review issues ([d04deaa](https://github.com/equationalapplications/curated-thoughts/commit/d04deaa7db74f26ff70a7dc55744658b42e654ba))
* **outbox:** restrict runtime start to configured DATABASE_URL and remove unnecessary sqlx macros feature ([d2466bc](https://github.com/equationalapplications/curated-thoughts/commit/d2466bcef141cdfbfb09317cef7c72d92e8e3b5b))
* **outbox:** serialize env-var tests; emit stopped on total vault-switch failure ([c4ad99e](https://github.com/equationalapplications/curated-thoughts/commit/c4ad99ef00a67cc2f223ff9f41c4461d65575e63))
* **outbox:** stop stale worker on vault switch and remove empty DATABASE_URL from macOS CI ([ce0ecc1](https://github.com/equationalapplications/curated-thoughts/commit/ce0ecc1c7ea55b9e1dd8ca4678b3e9eba7a08f62))
* **outbox:** tolerate missing SQLite outbox table and emit stopped event on SQLite open failure ([2474850](https://github.com/equationalapplications/curated-thoughts/commit/2474850f05096680e44569af22f764d6dcea3037))
* **outbox:** validate DATABASE_URL in MCP, reject invalid on_error values, and sync runtime command docs ([8fffd9d](https://github.com/equationalapplications/curated-thoughts/commit/8fffd9dc88f41736d9fd0d4406fd16330faeab1a))
* resolve PR [#10](https://github.com/equationalapplications/curated-thoughts/issues/10) review comments ([353413f](https://github.com/equationalapplications/curated-thoughts/commit/353413fc4ca4eb8969d88e2c9e33ef40af25fb96))
* **wikiAdapter:** type invoke<void> so execAsync satisfies Promise<void> contract ([64bee1b](https://github.com/equationalapplications/curated-thoughts/commit/64bee1bc2f304322171b3d93b9a8748d1c5acf7e))

## [1.3.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.3.1...v1.3.2) (2026-05-14)

### Bug Fixes

* LRU eviction, listen mock type, and search profiler guard ([c4c3b3c](https://github.com/equationalapplications/curated-thoughts/commit/c4c3b3c0534b50e1587362d03ec9658f0eaa1201))
* normalize legacy event keys in startAutoMaintenance, add partial-payload regression tests, reduce cache lock acquisitions ([af5d36d](https://github.com/equationalapplications/curated-thoughts/commit/af5d36d94fc944c24b79998119ad8dd36f0eff7f))
* **phase4:** address review findings for maintenance, graph, cache, and docs ([36b07fa](https://github.com/equationalapplications/curated-thoughts/commit/36b07faa9c7e2a99f18bbf68b9b79c3cf8e37042))
* **search:** Arc<[f32]> cache storage, isolate eviction tests from global state ([9554956](https://github.com/equationalapplications/curated-thoughts/commit/9554956db9e0419b8e2774868b777e3b23f791d7))

### Performance Improvements

* **search:** drop O(n) retain on cache hits, remove dead helpers ([29c0be0](https://github.com/equationalapplications/curated-thoughts/commit/29c0be0311a4b64cfeda5e4b09ef1bdec3ef574d))

## [1.3.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.3.0...v1.3.1) (2026-05-14)

### Bug Fixes

* **reembed:** remove double pending.fetch_add in run_wiki_reembed ([4c50b46](https://github.com/equationalapplications/curated-thoughts/commit/4c50b465cd4ec60f1604a2b080519132728a8fab))
* **review:** resolve PR [#9](https://github.com/equationalapplications/curated-thoughts/issues/9) review threads and race conditions ([ae4ce21](https://github.com/equationalapplications/curated-thoughts/commit/ae4ce219ecb95a6cf66b34f4c6aa880c55b6a0dd))
* **run_wiki_reembed:** avoid manual ingesting state toggles and rely on pipeline PendingCount ([f5c9614](https://github.com/equationalapplications/curated-thoughts/commit/f5c9614d2e158240341839d5f21e5a434add79d5))
* **search:** plumb entity_id tier through SearchResult; remove score cap ([2b84211](https://github.com/equationalapplications/curated-thoughts/commit/2b84211f608bb1448cdb97e50512e13debbbc48e))

## [1.3.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.2.1...v1.3.0) (2026-05-14)

### Features

* add Connected badge and Structural context divider to SearchResults ([5938654](https://github.com/equationalapplications/curated-thoughts/commit/5938654711e70bc10a140bcbbf772d0df664a37e))
* add get_impact_radius Tauri command ([e40810f](https://github.com/equationalapplications/curated-thoughts/commit/e40810f2229e1b9e7c0412757e50129f8666d890))
* add structural context section and Cascading Violation directive to librarian ([1d7980a](https://github.com/equationalapplications/curated-thoughts/commit/1d7980a340cc816d0d2c9d7aa85589eb3daf614c))
* add tauriGraphAdapter, GraphExpansionOptions, and tieredRead graphExpansion ([93d1e91](https://github.com/equationalapplications/curated-thoughts/commit/93d1e9189c89df51b35e8e5716879a541d8550c9))
* **db:** schema V6 llm_wiki_entries + graph/maintenance integration tests ([d020d01](https://github.com/equationalapplications/curated-thoughts/commit/d020d012976097e20f946c56ddd3cf5aac317940))
* **graph:** recursive CTE callers/callees traversal with diamond deduplication ([9ebac02](https://github.com/equationalapplications/curated-thoughts/commit/9ebac02c8cacd9577facb79ec8a858809e6e1ccc))
* **indexer:** add AstRefUse strategy tag for IMPORTS, fix CTE GROUP BY aggregation ([5fec53a](https://github.com/equationalapplications/curated-thoughts/commit/5fec53a040235fc6203f4f2eb9bf7b9862a5de46))
* **indexer:** Pass 2 reference extraction with AstRef strategy tag ([e19d831](https://github.com/equationalapplications/curated-thoughts/commit/e19d8310849486e779559b2edb0b9f2f73383233))
* **linker:** Pass 3 global resolver with entity-scoped CALLS edge creation ([b4eca97](https://github.com/equationalapplications/curated-thoughts/commit/b4eca97cea0c86478730b8e0ebc36dd99db7c47f))
* register tauriGraphAdapter in createWiki ([292c4f5](https://github.com/equationalapplications/curated-thoughts/commit/292c4f5cc670944eecf62a29fe4f53903b5c9a2a))
* **rust:** add get_workspace_id command for per-vault entity isolation ([f49d72d](https://github.com/equationalapplications/curated-thoughts/commit/f49d72d322d081d5ee73a10a8d6dda5767e10f80))
* **rust:** add run_wiki_heal, run_wiki_prune, run_wiki_reembed maintenance commands ([137f32e](https://github.com/equationalapplications/curated-thoughts/commit/137f32e90a735c8eeca4408819f333f2ec3925c6))
* **rust:** tier-labelled librarian prompt with source metadata and conflict directive ([e1f9b89](https://github.com/equationalapplications/curated-thoughts/commit/e1f9b89cd42aab4684ea53f6464ee7d82d70e5f8))
* **schema:** V5 migration – curated_relationships, defined_symbol, entity_id ([f0d88f5](https://github.com/equationalapplications/curated-thoughts/commit/f0d88f5888cf01f0c6a907af10da8accbf2fc288))
* **ts:** add entityIdForPath helper for three-tier ingestion routing ([6552022](https://github.com/equationalapplications/curated-thoughts/commit/6552022af30eeb955b0cc7be73343b74e30983c8))
* **ts:** add initWorkspaceId, tieredRead, startAutoHeal to wiki.ts ([2fcccfb](https://github.com/equationalapplications/curated-thoughts/commit/2fcccfb36e77009ed6b2e0d806bd43ccdc265310))
* **ts:** add useWikiStatus hook for reactive wiki job state ([8307a32](https://github.com/equationalapplications/curated-thoughts/commit/8307a320e6401b672e3ef102feec3b004de4921e))
* **ui:** add MaintenanceDashboard with Heal, Prune, Re-index controls ([29b3349](https://github.com/equationalapplications/curated-thoughts/commit/29b3349ab2ba8f67c3781625309e0b7805749ba9))
* **ui:** wire MaintenanceDashboard, initWorkspaceId, startAutoHeal into App and SettingsModal ([900dcc2](https://github.com/equationalapplications/curated-thoughts/commit/900dcc237ede819b76d8a549d188fb9b8b41089f))

### Bug Fixes

* address Copilot review issues from PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) ([ace4b70](https://github.com/equationalapplications/curated-thoughts/commit/ace4b701119570333cab4d7fba5fa64c8a98d390))
* backfill V5 entity_id from vault-relative path prefixes instead of documents.tier ([465e82e](https://github.com/equationalapplications/curated-thoughts/commit/465e82e3e4aa868615b893f61140f3d42a617f41))
* canonicalize vault root before passing to pipeline ([ec72d3a](https://github.com/equationalapplications/curated-thoughts/commit/ec72d3a024ef9f61979831ae400b68d026ad493c))
* canonicalize vault root in get_workspace_id and bulk_reindex ([b5000da](https://github.com/equationalapplications/curated-thoughts/commit/b5000dac1509daccf6e6f927d5cb9eda2c3ebfa9))
* exclude .worktree from lint/test and remove duplicate PipelineJob import ([ca581de](https://github.com/equationalapplications/curated-thoughts/commit/ca581de0ae02061b38a48dde93ac086d31dab9e7))
* ignore stale initWorkspaceId results during vault switches ([8cdc533](https://github.com/equationalapplications/curated-thoughts/commit/8cdc5338e2603a4a091c340fbeb3974c51c6b589))
* **indexer:** improve snippet context for method calls and TS imports, remove FK pragma from ingest_file ([54884a9](https://github.com/equationalapplications/curated-thoughts/commit/54884a95a9fcfb642e193f1f6e757229a965e212))
* **indexer:** remove dead delete_doc_relationships, add ref-extractor tests ([ee2176d](https://github.com/equationalapplications/curated-thoughts/commit/ee2176de0189b25128713f82df153892a19c0219))
* **lib:** import PipelineJob unconditionally ([b516549](https://github.com/equationalapplications/curated-thoughts/commit/b516549051a1bba2b0ce8034237a1833058c0c98))
* **librarian:** fallback to tier when entity_id is missing for label selection ([4e11279](https://github.com/equationalapplications/curated-thoughts/commit/4e112793e34e5f70af21e3bfd559322d6d610dfb))
* migrate tier_working entity ids and batch linker execution ([56620c0](https://github.com/equationalapplications/curated-thoughts/commit/56620c0c2abeb85edf73feb34165eba9cc9a29af))
* narrow tieredRead type cast and add graphExpansion forwarding test ([f82b98d](https://github.com/equationalapplications/curated-thoughts/commit/f82b98de2f89368cc20723ebbbfc10649d2a1b89))
* normalize vault root for tier_working workspace IDs in Rust pipeline ([c1176c0](https://github.com/equationalapplications/curated-thoughts/commit/c1176c0d5cbacc0c5bddc851df872030abf53c49))
* **phase2:** address Copilot review issues from PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) (second pass) ([998e7fe](https://github.com/equationalapplications/curated-thoughts/commit/998e7fe476297a7f7fb6299d8a78d8f31a3050f1))
* **phase2:** address third Copilot review pass on PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) ([ec80e80](https://github.com/equationalapplications/curated-thoughts/commit/ec80e805d63799f6928d6c1c727c61cd5800ea86))
* **phase2:** normalize workspace id, separate reembed pending counter, and emit auto-heal status ([a292b35](https://github.com/equationalapplications/curated-thoughts/commit/a292b3591db2f87d80a4fdeea96a4b04c2b452a8))
* **phase2:** route auto-heal through rust status events, map wiki graph roots to chunk ids, and run linker during bulk reindex ([d0b7e5d](https://github.com/equationalapplications/curated-thoughts/commit/d0b7e5d70462ac62e0f280efacdd5580bea0fead))
* **review:** address 2 Copilot review threads from PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) ([2249e68](https://github.com/equationalapplications/curated-thoughts/commit/2249e687f2ad09dab31f21bee784c7d9015b32e3))
* **review:** address 3 remaining open Copilot review threads from PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) ([1adb46a](https://github.com/equationalapplications/curated-thoughts/commit/1adb46a5bdf325586c15117c9bc70fd5b70247e7))
* **review:** address copilot review threads from PR [#7](https://github.com/equationalapplications/curated-thoughts/issues/7) ([2d9d1d0](https://github.com/equationalapplications/curated-thoughts/commit/2d9d1d07315aabec52dde6df147e781e8a2c0e88))
* **rust:** make bulk_reindex vault-root-aware and preserve wiki reembed status result ([5d6592a](https://github.com/equationalapplications/curated-thoughts/commit/5d6592af636a43eabb338dc92b6b33c0540a0c0c))
* **schema:** add unique constraint to curated_relationships, fix entity_id_for_path ([2612b42](https://github.com/equationalapplications/curated-thoughts/commit/2612b42008a3c9c6ac42190b1dcc0cde35ba49f0))
* **schema:** wrap V5 migration in transaction, simplify stale-rel cleanup ([244f073](https://github.com/equationalapplications/curated-thoughts/commit/244f073a861af29fe9274f927b3fb7d81c1ef74a))
* strengthen vault-safe path validation for wiki heal and structural neighbors ([133726a](https://github.com/equationalapplications/curated-thoughts/commit/133726a9f51b2f0b8b323cfdb3b3d12c50ef03c8))
* use stable composite keys in SearchResults ([e46bb66](https://github.com/equationalapplications/curated-thoughts/commit/e46bb668a26703a7f906741faa6e9a7f4dd085d6))
* **wiki:** remove dead listener, generalize ingestion helper ([63efa44](https://github.com/equationalapplications/curated-thoughts/commit/63efa44cacc15c79a088c27e9d46c66e58a5c77e))
* wire pending counter, cleanup, and busy guards ([2db4265](https://github.com/equationalapplications/curated-thoughts/commit/2db4265390c09b60fdd99730836a044c55245520))
* wrap run_linker in transaction for atomic edge rebuild ([961dd13](https://github.com/equationalapplications/curated-thoughts/commit/961dd13064180f05000a10a7571d3d0dffd93561))

## [1.2.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.2.0...v1.2.1) (2026-05-12)

### Bug Fixes

* resolve merge conflicts and address Copilot review feedback ([659abb9](https://github.com/equationalapplications/curated-thoughts/commit/659abb9c998793b55776a3126e632985295be590))

## [1.2.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.1.0...v1.2.0) (2026-05-12)

### Features

* add default_vault_path() returning ~/Curated-Thoughts ([c965621](https://github.com/equationalapplications/curated-thoughts/commit/c965621f561e9a681f6edf5237c54a67943399d2))
* add VaultPanel CSS styles ([b98eecc](https://github.com/equationalapplications/curated-thoughts/commit/b98eecc1e5d7e27dc28a631a3ad47b75ae409b02))

### Bug Fixes

* add core-llm-wiki as direct dependency ([a4a154a](https://github.com/equationalapplications/curated-thoughts/commit/a4a154a18f71f63eeafaa5249cf8cc57e1e2ba3d))
* address PR review feedback ([28e3931](https://github.com/equationalapplications/curated-thoughts/commit/28e3931d1a0c9887e7c6c8634a5d7f7a4127d4ac))
* **ci:** add packageManager field to satisfy pnpm/action-setup@v4 ([e3cbffa](https://github.com/equationalapplications/curated-thoughts/commit/e3cbffad5530b8b6d77018aef1c7758b9ddb17e7))
* configure cargo binaries to fix multiplatform builds ([5a383b1](https://github.com/equationalapplications/curated-thoughts/commit/5a383b1851a71f01042c85b2977498ec91767c68))
* default vault initialization — only persist vault path if all directories created successfully ([1cb35d8](https://github.com/equationalapplications/curated-thoughts/commit/1cb35d85d5facfe7e9785eb76efa2a440e66a756))
* **deps:** downgrade eslint to v9 to resolve peer dependency conflict ([18d614f](https://github.com/equationalapplications/curated-thoughts/commit/18d614f511a7c6725671f0500f893eb155e0a8e8))
* fallback vault subdirs + --features dev-tools in bin doc comments ([62b290e](https://github.com/equationalapplications/curated-thoughts/commit/62b290e18e17c23e3129b77232c1424dc49d1c7c))
* remove duplicate test_default_vault_path_ends_with_curated_thoughts ([0543de5](https://github.com/equationalapplications/curated-thoughts/commit/0543de52557a5dc89398cad08e2cbb334268984e))
* remove package-lock.json and add vault recovery fallback ([03506a1](https://github.com/equationalapplications/curated-thoughts/commit/03506a1bf938b650e6be80d67fb0de12163ea80b))
* remove stray quote in embed_scifact parse_preset usage string ([17b7785](https://github.com/equationalapplications/curated-thoughts/commit/17b7785e93e25a75bcecfc9eaca67fce900b575e))
* workflows use pnpm, add rust cache, optimize build ([6dfa1e5](https://github.com/equationalapplications/curated-thoughts/commit/6dfa1e546aa877d9176f09c40e7a1b49f665dac4))

## [1.1.0](https://github.com/equationalapplications/curated-thoughts/compare/v1.0.4...v1.1.0) (2026-05-12)

### Features

* default vault path and settings vault switching ([780c6a0](https://github.com/equationalapplications/curated-thoughts/commit/780c6a02f001984c059ad6bc331e9f43dba51b77))

### Bug Fixes

* address PR review — spec, search state, atomic DB clear ([82a8415](https://github.com/equationalapplications/curated-thoughts/commit/82a8415ec7f49654906c45a23b7c0c153306b930))
* dialog restore prompt and watcher after vault switch ([92f4876](https://github.com/equationalapplications/curated-thoughts/commit/92f4876c0d5e752605f23d97195b84e3066552c5))
* guard same-vault switch and tidy notify import ([4325892](https://github.com/equationalapplications/curated-thoughts/commit/4325892d315521fce8cca6fa33e683838c35630f))
* restore prompt uses yes/no/cancel for plugin-dialog types ([6bd022a](https://github.com/equationalapplications/curated-thoughts/commit/6bd022ab239e96354364c52f210c14908361eea4))
* **tauri:** shorten locks in watcher start and full reindex ([2d3c53a](https://github.com/equationalapplications/curated-thoughts/commit/2d3c53abe52d024a2d82a69ed6a3f171bab7cd95))
* **tauri:** skip stub cleanup when recovery leaves stub DB open ([35beb4b](https://github.com/equationalapplications/curated-thoughts/commit/35beb4b51de1d10bbcab6f6449c76e73d4c5d0f6))
* **tauri:** validate vault path before DB backup ([6b76652](https://github.com/equationalapplications/curated-thoughts/commit/6b766520745fc663aa39cf7ee058321a2b0f6d13))
* use default_config_path in app startup ([572e955](https://github.com/equationalapplications/curated-thoughts/commit/572e95598f2e41afc2168185ba2f02d4bdb5ef58))
* vault backup dialog roles and switch_vault recovery ([e75d989](https://github.com/equationalapplications/curated-thoughts/commit/e75d9893a5b041d526101c197c3c660794ef3e55))
* vault path fallbacks, search stale guard, test app pipeline ([01842b4](https://github.com/equationalapplications/curated-thoughts/commit/01842b456bb995cbb77dccbcd48142bead18626a))
* vault switch UX, path validation, and SQLite sidecars ([d42cd0b](https://github.com/equationalapplications/curated-thoughts/commit/d42cd0b726b5b3ba519d537c72c4b3f1bb39334c))
* vault test mock and WAL-safe brain.db backup ([e1e89c7](https://github.com/equationalapplications/curated-thoughts/commit/e1e89c74a9bd29f8b3716e22b6dcc2f0f3c51920))
* **vault:** stub cleanup, validate backup path, align config on switch error ([3757f13](https://github.com/equationalapplications/curated-thoughts/commit/3757f136e02ee08a7485569046591bb0c95e40a7))

## [1.0.4](https://github.com/equationalapplications/curated-thoughts/compare/v1.0.3...v1.0.4) (2026-05-10)

### Bug Fixes

* trigger release to validate tauri-action build pipeline ([2f22577](https://github.com/equationalapplications/curated-thoughts/commit/2f2257718a5dc9586585ef7a12e34f6e32e27d9c))

## [1.0.3](https://github.com/equationalapplications/curated-thoughts/compare/v1.0.2...v1.0.3) (2026-05-10)

### Bug Fixes

* **build:** give dev-tools feature an optional dep so Tauri skips those bins ([abba76f](https://github.com/equationalapplications/curated-thoughts/commit/abba76f1e8a2e251226772cce37ffa39ca763332))

## [1.0.2](https://github.com/equationalapplications/curated-thoughts/compare/v1.0.1...v1.0.2) (2026-05-10)

### Bug Fixes

* **build:** gate utility bins behind required-features so Tauri skips them ([aac5b41](https://github.com/equationalapplications/curated-thoughts/commit/aac5b410067c38d55527306f82f2f0091dee6c88))

## [1.0.1](https://github.com/equationalapplications/curated-thoughts/compare/v1.0.0...v1.0.1) (2026-05-10)

### Bug Fixes

* **tauri:** set default-run for release builds ([4a6c77c](https://github.com/equationalapplications/curated-thoughts/commit/4a6c77c8c720aa74feb365004494bf00db761525))

## 1.0.0 (2026-05-10)

### Features

* add 3-panel app shell and wire setup gate in App.tsx ([afed95a](https://github.com/equationalapplications/curated-thoughts/commit/afed95a9044fbeba257421a00619a8e7bf2dc53e))
* add 4-step setup wizard with Ollama install and vault picker ([4c1bf11](https://github.com/equationalapplications/curated-thoughts/commit/4c1bf11d8c13ed2240b841ea912ff758a322d5bf))
* add background pipeline worker (ingest/delete jobs) ([b8dd0a2](https://github.com/equationalapplications/curated-thoughts/commit/b8dd0a2ab46a3bf9f6d8c03ffc1956dd212bd2fd))
* add DB query helpers for ingestion pipeline ([b5f088e](https://github.com/equationalapplications/curated-thoughts/commit/b5f088edd360ec98f7be71bd26b024e019703a4a))
* add embeddings table via migration V2 ([4806509](https://github.com/equationalapplications/curated-thoughts/commit/480650904354874ccf0a715d8605e5578b957680))
* add FastEmbed embedder wrapping AllMiniLML6V2 (384-dim) ([5041da4](https://github.com/equationalapplications/curated-thoughts/commit/5041da4bc538ccc801f28f7ce634ca8fb883a00e))
* add folder rules CRUD Tauri commands ([4aa095a](https://github.com/equationalapplications/curated-thoughts/commit/4aa095a9c2be65deb15e9f071e548cd706570826))
* add FolderTree with live vault file listing ([fb5b29e](https://github.com/equationalapplications/curated-thoughts/commit/fb5b29e535b0868356dc3417273e1c8c819302ea))
* add indexing status badge to sidebar (polls every 2s) ([58267bb](https://github.com/equationalapplications/curated-thoughts/commit/58267bbc2e600780ae26f73ed601da969da134e4))
* add librarian module — Ollama-powered wiki summary generation ([cec3f46](https://github.com/equationalapplications/curated-thoughts/commit/cec3f46ee7f86624fa3c931c2ffcb3daa4ba4919))
* add list_vault_files and read_document Tauri commands ([cc26dd5](https://github.com/equationalapplications/curated-thoughts/commit/cc26dd58ef7d1465215a4f37cd15dfacb41f07b8))
* add model management panel to settings (pull new model + list installed) ([8438ba4](https://github.com/equationalapplications/curated-thoughts/commit/8438ba4f43926cccb663af79cf1df6f3915e64e5))
* add model selection step with editable input pre-filled with recommended model ([83dd968](https://github.com/equationalapplications/curated-thoughts/commit/83dd968c8be1a85d141dd6aed2415274bf351520))
* add notify-based file watcher with Added/Modified/Deleted events ([92c7ce4](https://github.com/equationalapplications/curated-thoughts/commit/92c7ce49c620e8bc6feb6263c62f51fe34a9dee7))
* add Ollama detection and model pull with streaming progress ([f03f9d1](https://github.com/equationalapplications/curated-thoughts/commit/f03f9d1c6e598f4a948f41553a299c89c9a553e4))
* add SearchResult type, invoke wrappers, useSearch and useRelatedChunks hooks ([e172689](https://github.com/equationalapplications/curated-thoughts/commit/e1726895debd64d798f4c3d5aa31b0f969cd22aa))
* add SearchResults component and wire search into Sidebar ([6a58035](https://github.com/equationalapplications/curated-thoughts/commit/6a580358e514a9ddc0a20ae6a358cd0faba5f9a5))
* add semantic search and related-chunks Rust module ([24b1b4b](https://github.com/equationalapplications/curated-thoughts/commit/24b1b4bd378eff2da4d4691922ec6b33f703c2f9))
* add SHA-256 hashing utility for change detection ([0f0df17](https://github.com/equationalapplications/curated-thoughts/commit/0f0df1767461bf15c9c31d197f4d9350fd5b44b8))
* add SQLite connection with V1 schema migration ([5350508](https://github.com/equationalapplications/curated-thoughts/commit/5350508a87b92da8fc20212a4c59f3db8b16b7c5))
* add typed Tauri bridge, event listeners, and useSetupStatus hook ([a089d57](https://github.com/equationalapplications/curated-thoughts/commit/a089d575818efa4f997bd5870499a84678be9985))
* add vault config persistence with get/set ([fe2c1c9](https://github.com/equationalapplications/curated-thoughts/commit/fe2c1c950d9ffeb11e0ff38e6e68fecc729aec52))
* add word-based text chunker with 500-word chunks and 50-word overlap ([b2c988c](https://github.com/equationalapplications/curated-thoughts/commit/b2c988ccc7143df9a2c97132810fd18a937e1ff1))
* auto-open Ollama download page and poll for installation ([54d3f68](https://github.com/equationalapplications/curated-thoughts/commit/54d3f683cc230e156dae0da95c05f3c7c158494e))
* auto-select model based on RAM (0.5b/1b/3b) ([d10fdb3](https://github.com/equationalapplications/curated-thoughts/commit/d10fdb3ec35e776dca85008f767bc2e84151a98d))
* BlockNote editor in EditorPane (read-only source, editable wiki) ([b64c287](https://github.com/equationalapplications/curated-thoughts/commit/b64c2878fe3e5298e0be825f73dfd81a1a4f0301))
* bootstrap vault subdirs on set; restrict watcher ingestion to documents/ ([c0fbb5d](https://github.com/equationalapplications/curated-thoughts/commit/c0fbb5d70ab69a83bf9f8660379d082dbc3c0e7f))
* chunk metadata, MCP hints, CI frontend ([196f2f2](https://github.com/equationalapplications/curated-thoughts/commit/196f2f2421b04f0a367b260596b0d42e502460b0))
* **chunker:** AstSymbol chunking via tree-sitter ([bb706e2](https://github.com/equationalapplications/curated-thoughts/commit/bb706e2e232b0ffd0f6ff12d9c98805bc313f748))
* **chunker:** autodetect strategy by extension ([b0ef54c](https://github.com/equationalapplications/curated-thoughts/commit/b0ef54c7030c27a93ac058afc0b117d226173edf))
* convert PDF/DOCX via pandoc before chunking ([ad12054](https://github.com/equationalapplications/curated-thoughts/commit/ad120548f89f0256d9258f4200dab5884676f688))
* **db:** add MIGRATION_V4 chunk metadata columns ([0b70046](https://github.com/equationalapplications/curated-thoughts/commit/0b70046a76163cd6c4955f0e4ef4deeb29b74204))
* deletion cleanup (shadow copy + orphan wiki pages) + errors.log ([54ebfbb](https://github.com/equationalapplications/curated-thoughts/commit/54ebfbb05fdb6b5cb62aec1b6c709d003bee3e82))
* expose search_vault and get_related_chunks as Tauri commands ([f825978](https://github.com/equationalapplications/curated-thoughts/commit/f825978fd2a4de539ba55fa617eb969c2663bce1))
* **infra:** bulk reindex CLI and search profiling tools ([c284006](https://github.com/equationalapplications/curated-thoughts/commit/c284006c0e829e9961d85e556db86f0b202c41fc))
* integrate @equationalapplications/react-llm-wiki v3 with Tauri SQLite adapter ([6e26207](https://github.com/equationalapplications/curated-thoughts/commit/6e26207b71ada075b9b036ae972fddaa1e33b518))
* librarian respects folder_rules mode (index skips, auto_approve writes directly) ([c770816](https://github.com/equationalapplications/curated-thoughts/commit/c7708166e74ceefe8bf656bb604dd1abf14d0870))
* **mcp:** stdio vault_semantic_search and vault_related_chunks ([ee7cee1](https://github.com/equationalapplications/curated-thoughts/commit/ee7cee16e0dc136bddcf0cdbdd1b7a839bb8ce67))
* PDF/DOCX native extraction, drag-drop import, file delete, index reconciliation ([58d01d1](https://github.com/equationalapplications/curated-thoughts/commit/58d01d163728b280d92a9bca3083f8b2a179b9d0))
* **pipeline:** embed ingests via Ollama from EmbedProfile ([57da850](https://github.com/equationalapplications/curated-thoughts/commit/57da850cf714696117ea7c62fcdc2fcf745f045e))
* **rag:** V4 chunk metadata, Ollama embeds, search spans ([63855f4](https://github.com/equationalapplications/curated-thoughts/commit/63855f47ed0642571ff13bd70bd9be0f0b434647))
* **retrieval:** shared brain path resolution and search façade ([c543b72](https://github.com/equationalapplications/curated-thoughts/commit/c543b720d58892dce586b7ede46432ab0e08a45f))
* review modal loads actual proposed content from .brain/proposed/ ([f60b62c](https://github.com/equationalapplications/curated-thoughts/commit/f60b62ce14234b507fcf1180ceaf42d18b8e1571))
* review queue UI — badge opens modal to approve/reject proposed wiki pages ([b2aa1a9](https://github.com/equationalapplications/curated-thoughts/commit/b2aa1a9fc25014cfc4f13e8bfa200bd1e29d2b3b))
* run librarian after ingest; add review queue Tauri commands ([68be4ee](https://github.com/equationalapplications/curated-thoughts/commit/68be4ee0dbb3040c952956f0bb9e3107c79f237e))
* **safe_path:** canonicalize-and-contain path helper with unit tests ([7084d0b](https://github.com/equationalapplications/curated-thoughts/commit/7084d0bd8da699a565a45c510f084e261cfbff16))
* **safe_path:** module skeleton with SafePathError and PathMode ([4b89c0c](https://github.com/equationalapplications/curated-thoughts/commit/4b89c0cd306dd7485c8cd9220d5c8bf25247e66f))
* scaffold Tauri 2.x project with React TypeScript template ([25d5f29](https://github.com/equationalapplications/curated-thoughts/commit/25d5f29b81507ad2cbf9468ee5627880b06b766f))
* settings panel with folder rules (index/summarize/synthesize + auto-approve) ([1f652a5](https://github.com/equationalapplications/curated-thoughts/commit/1f652a53b36a2736a0ccb3e22ded95ca848349ce))
* **test:** expose make_test_app and PipelineWorker for integration tests ([aa883dc](https://github.com/equationalapplications/curated-thoughts/commit/aa883dc88a556a9e1aea72e043908b1b7ee5880b))
* wire all Rust modules and Tauri commands into lib.rs ([b58b0a2](https://github.com/equationalapplications/curated-thoughts/commit/b58b0a23755c2cdbc6ab686eb933a6fe7604a73a))
* wire pipeline into app — watcher events feed ingestion worker ([aa37241](https://github.com/equationalapplications/curated-thoughts/commit/aa3724199bf3ccf4ea56d2a1fa4a55a257a2b10f))
* wire RelatedNotes with cosine-similar chunks and selectedDoc state ([4442764](https://github.com/equationalapplications/curated-thoughts/commit/44427644435a281b885002d11a0c84e5899bd8c5))

### Bug Fixes

* add Cargo.lock verification and workflow_run fork guard ([01dce1f](https://github.com/equationalapplications/curated-thoughts/commit/01dce1f2e82b9cf8219661f80e4b3ccdaa0cc920))
* add error handling to version update script ([2336311](https://github.com/equationalapplications/curated-thoughts/commit/23363115c8ed0310de292900a0c766c65ceb223b))
* add orphaned status to wiki_pages; add save_wiki_page command; bootstrap .brain/converted/ ([6eaf0f2](https://github.com/equationalapplications/curated-thoughts/commit/6eaf0f260f0500a6814ebec02c5f86abfde249e3))
* address Copilot review (paths, watcher, drop UI, MayCreate) ([e48fcbb](https://github.com/equationalapplications/curated-thoughts/commit/e48fcbb86e6d737d1bb5062e45f073484bfe4dd1)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* address final PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([eae4f1f](https://github.com/equationalapplications/curated-thoughts/commit/eae4f1f9103160a4f5848b94d00f926b2e5d410c))
* address final PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([500b649](https://github.com/equationalapplications/curated-thoughts/commit/500b649184e2b79ce150fa96792aaae34bfdfd7b))
* address final PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([92a4056](https://github.com/equationalapplications/curated-thoughts/commit/92a40561c2e37d99504e623fb9edd84a8e86d4f8))
* address final PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([81b3a84](https://github.com/equationalapplications/curated-thoughts/commit/81b3a84d69b388f420576a7c28f6b2ef0fc2a36e))
* address final round of PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([ac8e861](https://github.com/equationalapplications/curated-thoughts/commit/ac8e8618848cbf1dfe5c5b37d278934165244410))
* address PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([be952d0](https://github.com/equationalapplications/curated-thoughts/commit/be952d07328f5809e058e97e7da5130f910a2941))
* address PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([9c12690](https://github.com/equationalapplications/curated-thoughts/commit/9c126901bbad87e67409b239f24b85ad6bb3e621))
* address PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) security and reliability review feedback ([830cb22](https://github.com/equationalapplications/curated-thoughts/commit/830cb22c4c3578e6ac787fe1b93029e5a5d00063))
* address PR review issues for watcher idempotency, path canonicalization, and drop batch error handling ([d0daf00](https://github.com/equationalapplications/curated-thoughts/commit/d0daf0034eb8c15154c947b03fe9170f8bb0faa2))
* address PR2 review (symlink assertions, spec rollout) ([4634f5e](https://github.com/equationalapplications/curated-thoughts/commit/4634f5e8643c176a73b27f852010a83499ba7bc7))
* address second round PR [#3](https://github.com/equationalapplications/curated-thoughts/issues/3) review feedback ([fc83435](https://github.com/equationalapplications/curated-thoughts/commit/fc83435e226dbe5534210c9b753bbba9711d898f))
* auto-start Ollama server when installed but not running ([f73bfe0](https://github.com/equationalapplications/curated-thoughts/commit/f73bfe084f4f7ffcbd8a249900cd90668cfc0e7d))
* bump tauri 2.11.1 (CVE origin confusion), TS 6.0.3, react 19.2.6 ([f588e4b](https://github.com/equationalapplications/curated-thoughts/commit/f588e4b012f752a4af16ca3e26e7416e7cb13826))
* **ci:** satisfy clippy items_after_test_module ([fbd1b6f](https://github.com/equationalapplications/curated-thoughts/commit/fbd1b6fc68014d897d0cba4f5f35a57fde961fd1)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* close remaining PR security review threads ([70159cb](https://github.com/equationalapplications/curated-thoughts/commit/70159cb3f4925bdb29c9d6d99f3dff742ccce2b3))
* correct npm trusted publishing reference link ([461a310](https://github.com/equationalapplications/curated-thoughts/commit/461a310b0a17b059ae4dc943347a588c5dad0271))
* correct OIDC trusted publishing instructions ([c24c5ab](https://github.com/equationalapplications/curated-thoughts/commit/c24c5abc4fd7ea215eed4702c2006a16a2ba3d96))
* correct plugin order and GitHub token usage in release workflow ([722bafc](https://github.com/equationalapplications/curated-thoughts/commit/722bafc4c0cea07ca9e88eeb3f40a2070cf1bb68))
* derive vault root from job path, not db_path ([7e1b753](https://github.com/equationalapplications/curated-thoughts/commit/7e1b753ab1d53857b9b77f8ca9925572b324229c))
* detect Ollama via path search; suppress foundation dead-code warnings ([9082cee](https://github.com/equationalapplications/curated-thoughts/commit/9082cee0d27806fe658ca9a8e010e14773dbc0f3))
* drain events in watcher delete test; remove protocol-asset feature ([123abcb](https://github.com/equationalapplications/curated-thoughts/commit/123abcbab3b3f5631fad94cd741fb4a92415c6cb))
* eliminate TOCTOU race in MayCreate path writes and copies ([b25e635](https://github.com/equationalapplications/curated-thoughts/commit/b25e635e8ca3bf9d44792d94efdb1d010ccd00df))
* enable FK pragma on pipeline connection; lower chunk size to 180 words for AllMiniLML6V2 ([8236c02](https://github.com/equationalapplications/curated-thoughts/commit/8236c02ca078bd5286b71daa3b8d3675755753dc))
* exclude test files from tsc build to fix blank app window ([aac4f6f](https://github.com/equationalapplications/curated-thoughts/commit/aac4f6f1330d114c3cf393548df9d684d4a7e9f0))
* offload drop-copy to thread, fix drag unlisten leak ([b2df671](https://github.com/equationalapplications/curated-thoughts/commit/b2df6716a06a949e9ca4abf9638c6b16d61d4092)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **plan:** add symlink-escape filter for allowed_canonical ([b4020c5](https://github.com/equationalapplications/curated-thoughts/commit/b4020c51f276f48521385f8d42feda11c66b3938))
* **plan:** prepend wiki/ prefix in approve_wiki_page migration ([0c32d40](https://github.com/equationalapplications/curated-thoughts/commit/0c32d40dd6ee2a5c8f28cc1fdccbb3bcd9a7b5be))
* **plan:** use VaultConfigState not caller-provided vault_path ([a95ea13](https://github.com/equationalapplications/curated-thoughts/commit/a95ea137ef850726c90784a21649af1a9fb70689))
* **release:** add conventionalcommits preset and doc accuracy ([6beeeed](https://github.com/equationalapplications/curated-thoughts/commit/6beeeed38d2661f2c94a4a783d25a0dcb9a2362a))
* remove incorrect OIDC token usage from build workflow ([1fea81a](https://github.com/equationalapplications/curated-thoughts/commit/1fea81a7059c654597e7ae51cdecf9e4e28c7a6b))
* replace semantic-release-cargo with custom version script ([5e7bfc8](https://github.com/equationalapplications/curated-thoughts/commit/5e7bfc852576a333eb84e0ee014c3b31c40ec912))
* **safe_path:** allocate temp file with create_new retry loop ([79edee8](https://github.com/equationalapplications/curated-thoughts/commit/79edee8e8f7fc9b2941f01bed15181ef4c64423b)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **safe_path:** preserve permissions on atomic write/copy ([32536da](https://github.com/equationalapplications/curated-thoughts/commit/32536da84a01d053d5aaf48563d7bbcae4295efb))
* **spec:** forbid vault_path as command parameter ([d88ae45](https://github.com/equationalapplications/curated-thoughts/commit/d88ae45a6d04f2c759830658eb10b8052ab212b0))
* **spec:** harden MCP retrieval plan per security review ([e093efe](https://github.com/equationalapplications/curated-thoughts/commit/e093efe1221400f6182c654af10ff2ec4c948e9b)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2) [#1](https://github.com/equationalapplications/curated-thoughts/issues/1) [#4](https://github.com/equationalapplications/curated-thoughts/issues/4) [#7](https://github.com/equationalapplications/curated-thoughts/issues/7)
* **tauri:** add NotARegularFile for MayCreate targets ([98e9e61](https://github.com/equationalapplications/curated-thoughts/commit/98e9e61f55026d5283314fd7936255458933c48e)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **tauri:** address bug bot path-contract and validation feedback ([808276a](https://github.com/equationalapplications/curated-thoughts/commit/808276af3749b2f8d7e8b7b19509c95839cd462e)), closes [#1](https://github.com/equationalapplications/curated-thoughts/issues/1)
* **tauri:** address Copilot path-security review round 2 ([0013301](https://github.com/equationalapplications/curated-thoughts/commit/00133015f038d14e6f0ff8a10f904f42111af83c))
* **tauri:** address Copilot path-security review round 3 ([1c6acd5](https://github.com/equationalapplications/curated-thoughts/commit/1c6acd51616aa04da483859c432ddd80a930a94b))
* **tauri:** address Copilot path-security review round 4 ([663ac96](https://github.com/equationalapplications/curated-thoughts/commit/663ac9642337ba741e1eb8e0fd4a52c05615fa96))
* **tauri:** address Copilot review path + proposed path edge cases ([2a5ac7a](https://github.com/equationalapplications/curated-thoughts/commit/2a5ac7a3818e39b1aa0e4eb7bbf8c24c3ca96d7e))
* **tauri:** address Copilot security review feedback ([cb232d4](https://github.com/equationalapplications/curated-thoughts/commit/cb232d49e4c983971101762c12882d882a52ab7e))
* **tauri:** address final Copilot security review feedback ([47c6713](https://github.com/equationalapplications/curated-thoughts/commit/47c67134ef498411c23fe70daa31f15a6a6b238b))
* **tauri:** allow get_related_chunks when doc file missing on disk ([cefcf73](https://github.com/equationalapplications/curated-thoughts/commit/cefcf73ac723a92259bf90c2c33ef9df7993165e))
* **tauri:** avoid overwriting on OS file drops ([19b99e5](https://github.com/equationalapplications/curated-thoughts/commit/19b99e5311130259d608820b74c766f7d593db4c)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **tauri:** close delete_vault_file path-traversal (Vuln 3) ([c49b356](https://github.com/equationalapplications/curated-thoughts/commit/c49b35614446e2cc142ae83587d801230656a9ed))
* **tauri:** close save_wiki_page path-traversal (Vuln 1) ([a4ecdff](https://github.com/equationalapplications/curated-thoughts/commit/a4ecdff68ce011cdf7f707fe654584a8a082f87b))
* **tauri:** harden vault path normalization for symlinks ([a285bc7](https://github.com/equationalapplications/curated-thoughts/commit/a285bc790b5fb71f91bcdafd8cc5f6560ba8409d))
* **tauri:** keep trying drop suffixes on non-file collisions ([e98b8cf](https://github.com/equationalapplications/curated-thoughts/commit/e98b8cf57f70be80216b5feca81d5508dbdb3224))
* **tauri:** mutex watcher gate and vault path normalization ([233399a](https://github.com/equationalapplications/curated-thoughts/commit/233399ab7e54f2b89b457efaaf47ec883e708483)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **tauri:** normalize path separators for cross-platform wiki operations ([d27058f](https://github.com/equationalapplications/curated-thoughts/commit/d27058fb1e57f5ddfecc3a3d0698d06a909a8299))
* **tauri:** probe perms via symlink_metadata in safe_write_bytes ([0854337](https://github.com/equationalapplications/curated-thoughts/commit/08543376681db031b0d4a46d6997060cca4ed292)), closes [#2](https://github.com/equationalapplications/curated-thoughts/issues/2)
* **tauri:** return symlink path from MustExist for delete semantics ([5fb4211](https://github.com/equationalapplications/curated-thoughts/commit/5fb421117702782da6699465f91fd68dc98774bc))
* **tauri:** route read_document through safe_vault_path ([b8c4220](https://github.com/equationalapplications/curated-thoughts/commit/b8c4220867f16480ae726f912b5636707438cd1c))
* **tauri:** try multiple path keys for related chunks lookup ([17d9f2c](https://github.com/equationalapplications/curated-thoughts/commit/17d9f2c354315bab3efce0ca9777682216e0fef8))
* **tauri:** validate approve_wiki_page page_path through safe helper ([24fda34](https://github.com/equationalapplications/curated-thoughts/commit/24fda344a5f03726e9325dcd3d6cc1d9b96d14a0))
* **tauri:** validate copy_to_vault destination through safe helper ([4a5f161](https://github.com/equationalapplications/curated-thoughts/commit/4a5f1612299edf0a966611a09339f198a68a8599))
* **tauri:** validate get_proposed_content path through safe helper ([5c3d6cd](https://github.com/equationalapplications/curated-thoughts/commit/5c3d6cd0ea8b51fd28e752fbc19491500bbc0958))
* tighten proposed-content errors and vault path matching ([c23713c](https://github.com/equationalapplications/curated-thoughts/commit/c23713cec8086bf758089c6d2b25d223b9e04af9))
* **ui:** wiki detection uses vault-relative first segment ([89b2636](https://github.com/equationalapplications/curated-thoughts/commit/89b2636424897f779367f38655cf79cbbb9cb54b))
* upload artifacts on workflow_dispatch manual builds ([506576b](https://github.com/equationalapplications/curated-thoughts/commit/506576b265d18dd30f7987cd6193a01db9d570c2))
* use head_branch instead of head_sha to avoid detached HEAD ([d9a49c6](https://github.com/equationalapplications/curated-thoughts/commit/d9a49c6afc68936cce08548ff78a860c3eafbccf))
* **vault:** ensure MayCreate parent is directory ([b36f748](https://github.com/equationalapplications/curated-thoughts/commit/b36f7481ba086207592ae3e44f56dd53a5d157c2))
* **watcher:** enqueue normalized canonical paths ([ac7a555](https://github.com/equationalapplications/curated-thoughts/commit/ac7a5553fc373cb9fd428081be4016e45d63332a))
* wiki isWiki + MustExist regular-file guard ([0509e09](https://github.com/equationalapplications/curated-thoughts/commit/0509e09b8169721a5580824ec214f6086ebcfe8a))
* wrap schema migrations in atomic transaction ([d5a8c86](https://github.com/equationalapplications/curated-thoughts/commit/d5a8c865379022524bac48c072d6e1d1413d12ac))
