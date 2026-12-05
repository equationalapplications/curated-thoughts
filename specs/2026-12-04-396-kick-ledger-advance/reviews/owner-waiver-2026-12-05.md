**Owner ruling 2026-12-05 (waiver, INTENT two-machine benchmark gate for #396):**
The #396 two-machine benchmark gate is **WAIVED**, recorded here and in the PR
body per INTENT's waiver convention. Grounds (owner-dictated):

1. **Brain-local scope.** #396 touches only local post-ingest deposit-ledger
   cursor state — no outbox/cross-machine sync protocol surface, and no change
   to chunking, embedding, or LLM extraction hot paths the two-machine ingest
   benchmark exists to guard.
2. **External infra blocker tracked separately.** macbook-01's Ollama
   LaunchAgent is offline (#415 / kanban `t_49005a62`); holding a verified
   bugfix on unrelated remote-host ops leaves the deposit-ledger bug live on
   `main` for zero diagnostic gain. Once macbook-01 is back up, the next
   routine two-machine benchmark run covers `main` inclusive of #396 (noted on
   #415 and kanban `t_49005a62`).
