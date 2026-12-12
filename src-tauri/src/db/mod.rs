pub mod areas_check;
pub mod areas_rename;
pub mod areas_set;
pub mod breaker;
pub mod bundle_apply;
pub mod bundle_io;
pub mod chunk_hash;
pub mod commit;
pub mod connection;
pub mod connections;
pub mod contradiction;
pub mod contradiction_read;
pub mod ddl_compat;
pub mod drafts;
pub mod edge_purge;
pub mod entities;
pub mod entity_gate;
pub mod entry_outbox_payload;
pub mod events;
pub mod evidence_reanchor;
pub mod evidence_regrade;
pub mod evidence_repair;
pub mod kind_retag;
pub mod merge_duplicates;
pub mod migration;
pub mod okf_ddl;
pub mod okf_migration;
pub mod ontology_repair;
pub mod ontology_set;
pub mod outbox_format;
pub mod proposals;
pub mod proposals_review;
pub mod queries;
pub mod queue;
pub mod quote_match;
pub mod reconcile;
pub mod redirect_scan;
pub mod restore_sync;
pub mod review_shim;
pub mod schema;
pub mod schema_guard;
pub mod stated_ledger;
pub mod tasks;
pub mod tier_switch_clear;
pub mod wiki_forget;
pub mod wisdom;

#[cfg(test)]
mod breaker_tests;
#[cfg(test)]
mod switch_pin_tests;
#[cfg(test)]
pub(crate) mod test_support;

pub use connection::AppDb;
pub use queries::*;
