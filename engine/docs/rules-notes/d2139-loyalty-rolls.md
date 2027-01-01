# D-2139 — Loyalty die rolls and extra activations of one ability

[CR 113.7a, 115.10, 122, 400.7, 514.2, 606.3, 608.2c–d,h,
609.3, 706](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Unfinity release notes](https://magic.wizards.com/en/news/feature/unfinity-release-notes-2022-10-07).

- The initial loyalty activation has its own timing, cost and per-object
  limit. Loyalty changes in a die result are effects. Add or remove as
  many counters as possible and carry out the rest of that row. State
  actions wait until the ability has finished.
- Returning a qualifying graveyard card and choosing a creature or player
  are mandatory if possible, chosen on resolution. Neither is a target.
  Shroud, hexproof and ward do not restrict a damage choice. Apply normal
  damage prevention and replacement effects. Measure source counters
  before the following removal, with last known information if needed.
- Additional activations last only through this turn. A grant belongs to
  the resolving player, the same source object and that loyalty ability,
  including its donor identity. It leaves timing, costs and independent
  activation restrictions intact. Each new grant adds to the balance.
  After ordinary uses spend a matching narrow grant before a general
  additional use so other abilities remain available.
- Unused balances expire at cleanup. Save them only while present. The
  extra skipped player field changes D-007 state hashes, so compare event
  traces independently.
