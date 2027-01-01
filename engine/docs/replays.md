# Replay compatibility

A replay stores the game setup, seed and ordered responses. The engine
reconstructs a game from the beginning and validates each answer against
the next decision. A recording may end with a decision still pending.

| File format | How to recognize it | Checks at the saved position |
| --- | --- | --- |
| 1 | No format number, or `format_version: 1` | Legal answers under V1. There are no recorded hashes to compare. |
| 2 | `format_version: 2` | V1 decisions, exact response count, event hash and state hash. |
| 3 | `format_version: 3` | Same checks, plus a required `checkpoint.decision_version` of `V1`, `V2` or `V3`. |

Every format also identifies the Comprehensive Rules date. The harness
rejects an unsupported file version, mismatched rules date, invalid
setup, illegal response or failed checkpoint before a client continues.
Only format 1 can omit the setup or rely on the original precon order.

Use [Replay::from_json](../crates/harness/src/replay.rs) to read the file.
`run_replay` returns the validated endpoint and event stream.
`Replay::verified_start` checks the whole recording and returns its
starting state for clients that need to rebuild seat-specific history.
`Replay::save` writes format 3 and preserves the game's decision version.

## Decision versions

The [game configuration](../crates/engine-core/src/config.rs) selects the
questions asked by the engine. New games use V3. Loading a saved game or
a replay preserves the recorded version. A save without a version uses V1.

| Version | Simultaneous graveyard arrivals |
| --- | --- |
| V1 | Keep the original instruction-specific choices. Multiple battlefield departures retain arrival order. |
| V2 | Also ask owners to order simultaneous departures from the battlefield, including merged components. |
| V3 | Ask once per affected owner for all sources in the same batch, including mill, discard and surveil. Only cards that reach the graveyard after replacements take part. |

V3 also corrects final reveals under CR 406.3, 702.143f and 708.9.
An ordinary face-down card in exile stays private when its owner leaves
or the game ends. The V1 and V2 internal logs still include historical
reveals for hash verification. Use `EventView` and `PlayerView` for
players and spectators in all versions. Engine truth is private.

The file format and the decision version evolve independently. A format 3
replay can use any of these versions. V2 and V3 include the decision
version in the state hash even when the game never asks a graveyard
question. V1 keeps its original byte sequence. Compare card
evidence from the same rules date, decision version, catalog and seeds.
A decision version covers the documented differences. It cannot restore
removed card data or every behavior of an old build.

### Redirected attacks in older saves

[D-2559](rules-notes/d2559-attacking-player.md) records the last
destination when an attacker leaves after being redirected to or
from a permanent. Old saves can infer a changed defending player
but can lack the new permanent's identity. A replay from the
beginning can therefore produce a different state hash during that
combat or different damage afterward. Keep an original recording
and its matching build when comparing those positions. No choice
or response format changed.

### Moving Auras to a player

[D-2564](rules-notes/d2564-moving-player-auras.md) fixes an omitted
choice in effects such as Ardenn's. In an old recording where the
target was a player and a controlled Aura could legally move there,
the first difference is now a `ChoosePlayerAuras` question at
resolution. Earlier builds skipped the move. A new game can reach
the old outcome by choosing zero, but that answer is missing from
old recordings. Keep the matching build to verify those recordings.
Permanent targets and players with no applicable Auras keep their
original sequence of decisions.

## Changing a saved type

* Append enum variants. Their declaration indexes are part of the
  event and state hashes. Keep existing serialized names and field order.
* A derived `skip_serializing_if` writes a skip marker even if the field
  is absent from JSON. For new optional state on an existing engine or
  card record, use [the extension writer](../crates/card-model/src/serialization.rs)
  and a deserialization default. Preserve every earlier field in wire
  order. Predicates in the writer mean **include** the field.
* The [inventory](../crates/engine-core/tests/data/replay-ids.txt)
  uses `?` for fields with old skip markers and `+` for extensions.
  Review changes to predicates, custom serializers and field types
  with round trips and prior hash fixtures. The inventory checks
  positions and names.
* If a rule introduces a new question into an existing stream, compare
  the first different decision and the preceding events. Preserve a
  compatible path for recorded answers or report the incompatibility.

Run these checks from the workspace root.

```sh
cargo test --locked -p engine-core --test replay_ids
cargo test --locked -p harness --test golden --test replay_compatibility
```

After reviewing additions, run the explicit inventory update and inspect
its diff.

```sh
cargo test --locked -p engine-core --test replay_ids -- --ignored --exact append_new_ids
git diff -- crates/engine-core/tests/data/replay-ids.txt
```

The harness's `bless` command regenerates only the current reference
games. The archived V1 and V2 games and the raw legacy recording are
independent fixtures. Review any changed hashes before accepting new expectations.
