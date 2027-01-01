# D-2194 — Confine legacy replay defaults to older recordings

[D-2193](d2193-replay-format.md) must distinguish a missing
current setup from a legacy file that implicitly chose M0 or
a default precon order. The engine supports two through eight
players. The precon builder repeats its four-seat order if
more than four people play. Repeated decks are valid. Check
every recorded deck index before the builder can wrap it.

Keep endpoint checks behind the complete playback path. A valid
recording can have zero responses, pause during a decision or
end with the game. Reject an illegal answer or any extra answer
after game end. For a historical stream the engine can check
legality but has no prior checkpoint to compare. Current saves
must reproduce both hashes. This is file validation only. No
game rule changes.
