# Target size pruning

When the shared target directory grows past 24 GB the operator prunes stale incremental artifacts before the next full chain instead of waiting for the disk to fill and stop the gates.
