# Watermark stops re-ingest

Ingesting the same deposit a second time adds zero rows because the document watermark still matches, not because identifiers repeat; fact identifiers are random on every run.
