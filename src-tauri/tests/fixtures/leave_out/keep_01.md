# Shared cargo target dir

On this workstation every cargo command must run with CARGO_TARGET_DIR pointed at the .cargo-shared-target folder inside the repository root, otherwise the build recompiles the whole dependency graph from scratch and wastes twenty minutes.
