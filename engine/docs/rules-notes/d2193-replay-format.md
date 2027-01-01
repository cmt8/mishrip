# D-2193 — Replay format and compatibility checks

This is a host-side file format decision. The pure game state,
response validation, game rules and stable hash algorithm remain
unchanged. See [D-007](../decisions.md#d-007-stable-hashing-for-golden-tests-m0),
[the replay ID guard](d2191-replay-variant-ids.md) and the
[legacy fixture](d2192-legacy-replay-fixture.md).

The file saved by the desktop app and CLI is a replay. Version 1
is the historical, unversioned JSON with the rules date, seed,
responses and optional setup. Missing setup continues to mean
the original M0 game. Previously saved files have no checkpoint,
so validation can check only the rules version, setup and legality
of the responses, not whether the ending state drifted.

Version 2 adds a format number separate from the Comprehensive
Rules date. The checkpoint contains the response count, rolling
event hash and state hash at that decision. A pause is a valid
endpoint even when the game is unfinished. The hashes catch drift
in the rules catalog, engine or setup, including some changes that
still permit every recorded choice. They do not authenticate files.

Check version and setup before building a game. Reject incompatible
rules dates, malformed checkpoints, illegal responses, responses
after game end and checkpoint mismatches. Loading a failed file
must leave any existing session in place. The transient
`save_json` and `load_json` helpers continue to round-trip
raw engine states for tests. They do not define the game file
format.
