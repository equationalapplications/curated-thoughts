# Linker headroom reservation

The wrapper that serializes gate runs reserves roughly 2.9 GB of extra memory headroom for the final src-tauri link step, because the linker is the single largest memory consumer in the whole chain.
