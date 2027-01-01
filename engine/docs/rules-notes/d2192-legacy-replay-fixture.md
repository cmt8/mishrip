# D-2192 — A frozen replay from the original format

The scripted M0 vanilla deck is self-contained. Seed 1 exercises
the original decisions including cleanup discard. Use its existing
event and state hashes from the 04c635f baseline in [the golden
games](../../crates/harness/tests/golden/games.txt). The test
reads fixed responses recorded by the pre-versioned writer.
It does not ask a new agent to produce a matching sequence.

An unfinished game is a valid save. Restore the older implicit
M0 setup, replay only a prefix, round-trip the suspended game
through the state serializer, then apply the remaining responses.
Both routes must produce identical events and state. The
[enum guard](d2191-replay-variant-ids.md) checks declaration
compatibility beyond this game's concrete path. No game rules
change.
