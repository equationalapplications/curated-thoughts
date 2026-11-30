# Config write counter

Every successful config write bumps a small counter stored inside the file itself, kept purely for support diagnostics so a corrupted config can reveal how many times it was rewritten.
