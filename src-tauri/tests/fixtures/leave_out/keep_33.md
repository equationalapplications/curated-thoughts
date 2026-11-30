# MCP surface over stdio only in scripts

Scripted sidecar clients reach the MCP surface over stdio, while the desktop UI talks to the same tool structs in-process, so the protocol handler has exactly two transports and no socket.
