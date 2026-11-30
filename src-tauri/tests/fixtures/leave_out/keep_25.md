# Duplicate detection counts rows

The re-ingest duplicate check counts rows rather than fact texts, so two distinct deposits that happen to yield identical fact strings still create what the check sees as separate rows.
