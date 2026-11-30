# Walker skips brain state

The vault walker and file watcher never descend into a dot-brain directory, so runtime state such as ingest error logs and proposal staging never re-enters the pipeline as source material.
