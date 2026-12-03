# T3 cycle 4 (delta over rev 3→4) — findings and controller dispositions

Reviewer: opus/low delta, session b6179e59-4390-488e-9fba-1087a029b750, $0.24 of $2 cap, 3 turns.
Verdict: **APPROVE WITH NITS.** All cycle-3 findings confirmed fixed. Two new nits, both folded in rev 5.

## Dispositions

- **Nit 1 (REAL).** Non-Strict behavior of `outbox_is_configured` was undefined by the rev-4 wording. W8.4 item 3 now states it explicitly: Ephemeral/Connected keep today's handle-liveness rule unchanged (finished handle → false); the config-keyed rule exists ONLY in the Strict-gated state. AC8.6 carries both clauses.
- **Nit 2 (REAL — verified `lib.rs:425-429`: `configured_database_url()` reads the process env).** "Vault has a configured `DATABASE_URL`" reworded to the actual source: process env via `configured_database_url()` — so AC8.6's precondition is set up correctly.

## Changed text since your last review (rev 4 → rev 5)

- W8.4 item 3 (non-Strict clause + env-source wording — NEW text).
- AC8.6 (rewritten with both clauses).
- Front-matter status line (rev 5).
