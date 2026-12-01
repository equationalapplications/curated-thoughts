# Set write path

Per the lane 2 spec section D, the command must write through the brain config writer, never by raw JSON edit, and must reuse the validated folder key helper for prefixes.
