# Config writes are mediated

Brain configuration is written only through the config writer abstraction, never by editing the config file as raw JSON, so validation, salvage and schema ordering all stay in one code path.
