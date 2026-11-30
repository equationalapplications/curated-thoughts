# Settings json never echoes text

The json output of ct librarian set prints each guidance entry's length, source and hash. It never prints the guidance text itself, because diagnostics and settings surfaces must not leak configured prose.
