# Never whole-file rustfmt

Whole-tree cargo fmt --check is intentionally red in this repository because of historic drift. Format only the hunks you touch; running cargo fmt across a whole file produces a noisy diff reviewers must reject.
