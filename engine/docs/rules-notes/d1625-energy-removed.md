# D-1625 Count energy paid or lost this turn

See [CR 107.14, 118.3 and 122.1](d096-player-counters.md)
and [energy activations](d952-energy-activation.md).

- Paying energy removes energy counters. A loss without a payment
  also counts. Use the number actually removed, never an attempted
  excess or another kind of counter. Gaining energy again does not
  cancel an earlier payment.
- A restriction checks the activating player's history when the
  ability is announced (CR 602.2). This includes earlier removals
  before the permanent entered. A cost reduction checks the caster's
  count while determining the total cost (CR 601.2f).
- Reset the count for each player at the beginning of each turn,
  including extra turns. Save it with other public turn counts.

Tests in `crates/harness/tests/forge_energy_history.rs`.
