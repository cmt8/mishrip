# D-2190 — Preserve the original single-recipient counter representation

[D-2186](d2186-optional-counter-recipients.md) continues to use
the CR 608.2d choice during resolution. The stable serializer
writes a tag for a skipped field, including a field omitted by
the JSON serializer. Adding an optional limit to an existing
variant would therefore alter the hash of the old instruction.
Keep the original declaration unchanged and append separate
variants for the multi-recipient instruction and pending choice.
See [D-007](../decisions.md#d-007-stable-hashing-for-golden-tests-m0).
