# Disk pre-flight

Check that at least 30 GB are free before launching a heavy cargo chain; the shared target directory grows past 20 GB during a full test suite and an exhausted disk shows up as an linker Bus error rather than a clean ENOSPC message.
