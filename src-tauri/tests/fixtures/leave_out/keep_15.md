# Guidance cap refuses

Guidance text has a hard cap of two thousand UTF-16 code units counted per value and again on the assembled total. Over-cap text is refused outright with a guidance_too_long diagnostic; it is never truncated.
