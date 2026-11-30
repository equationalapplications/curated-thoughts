# Byte gate inputs are checked-in goldens

The byte-identity suite compares golden files checked into the tools crate rather than snapshots generated at run time, so a golden drift is caught by review before any gate runs.
