# Measuring card support

Use the same local Forge and Scryfall snapshots for both sides of a comparison.
The report is built by the headless harness. Scenario construction stays behind the
`engine-core/test-support` development feature. No client or live game needs it.

| Column | What a pass establishes |
| --- | --- |
| `compilation` | The script was accepted by the compiler and cross-checked against the bulk data. A blocked or missing script remains in the denominator. |
| `replay` | On **both** seeds the selected physical card generated a cast or land-play event and the replay agreed through the end of the play. |
| `interaction` | A separate scripted game on the cached card passed the specific assertion named in that row. |

A cast can be countered or lose its targets. These outcomes can pass the replay
check. A passing interaction checks only the stated behavior. `untested` means
the report has no named case for that card. The workspace also has mechanic
tests using invented cards, which do not count as named cases here.

## Run locally

Fetch missing inputs once with `cargo run --release -p harness -- fetch-forge`
and `cargo run --release -p harness -- fetch-bulk`. After that the report runs
offline. The commands below write CSV to standard output and totals to standard
error. The default range ends at rank 5,000. Eligibility and rank gaps come
from the local Commander-legal Scryfall snapshot.

```sh
mkdir -p target/coverage
cargo run --locked --release -p harness --example card-evidence -- --top 10000 > target/coverage/evidence.csv
cargo run --locked --release -p harness --example card-evidence -- --from 1 --top 5000 --strict > target/coverage/top-5000.csv
cargo run --locked --release -p harness --example card-evidence -- --card "Swords to Plowshares"
cargo run --locked --release -p harness --example card-evidence -- --checks --strict
```

`--card` accepts a name even outside the Commander ranking. It has no rank
column value. `--checks` selects every registered case and fails if any check
does not run. Both use the same front-face and interchangeable-printing lookup
as the ranked export. Use `harness forge-coverage --verify-ranked 5000` for
the separate check that every eligible name resolves in one combined catalog.

A divergence, invariant failure, rejected answer, decision limit, panic or
failed assertion makes the command fail after reporting the affected rows.
An empty selection fails. By default blocked cards and incomplete plays are
reported as gaps. `--strict` additionally requires every selected card to
compile and complete both plays. It does not require a named case for every card.

## How the probe works

The two seeds are derived from the primary script name so a rank change cannot
change a card's games. The probe starts in the main phase and tries alternate
positions for spells that need an attacker, a spell on the stack or another
specific context. A fourth-turn position exercises early-turn restrictions.
Two other positions put the selected card in its owner's graveyard or
provide a planeswalker for spells that need one. The ordinary priority
menu must actually offer the selected instance for casting.
Only an unavailable or cancelled play permits a retry.
A scripted scenario supplies the board and mana. A seeded test agent answers
remaining choices using the acting player's view. The replay receives exactly
the same responses.

The probe tracks the requested card instance across zone changes. It compares
the full event list and pending decision at every step, checks invariants on
both games and compares state and event hashes at checkpoints and at the end.
It reloads a JSON copy before the play, after the first decision and every
31 decisions thereafter. It stops on empty-stack priority after the play,
game end, or 512 decisions. The CSV includes both seeds, positions, decision
and event counts, the CR date, the [decision version](replays.md) and
final hashes. This measures a bounded play in a
constructed position. It cannot establish deck legality, all modes, all
targets, all combinations or a full match in any format.

## Add a check

Extend [the case table](../crates/harness/examples/card-evidence/interactions.rs)
with a subject, a precise description and an assertion on the resulting game.
Use the cached definition, keep the scenario small, and check only an outcome
the test can observe. For plays involving several decisions, use `Case::play`
and supply the extra catalog entries and a scripted game. See the
[graveyard cast and cost checks](../crates/harness/examples/card-evidence/interactions/mechanics.rs)
and [day/night checks](../crates/harness/examples/card-evidence/interactions/games.rs).
The game receives a two-player scenario and the subject name. Place the subject
in its starting zone, exercise it through the decision API and assert the relevant
effects. The shared runner then checks priority, an empty stack and state invariants.

The example tests run the entire table with
`cargo test --locked -p harness --example card-evidence`. To run only synthetic
tests without the caches, add `-- --skip cached_interactions_and_plays`.
