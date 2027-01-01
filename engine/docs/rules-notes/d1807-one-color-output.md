# D-1807 Producing a counted amount of one chosen color

See [CR 106.1, 106.7, 601.2g, 605.1a and 605.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [counted mana abilities](d102-what-mana-abilities-make.md).

- In the pinned Forge ManaEffect, Combo makes one color choice per
  iteration of Amount. Each gives the number of units produced by
  one choice. The default is one iteration. All of its units have
  that one color. The existing Amount-only form continues to let
  the player choose each unit independently.
- Compute the amount as the ability resolves. Respect the count's
  filters, including other permanents controlled by the player.
  The payment planner must find a real route with a single color
  for the entire yield.
- Accept a fixed positive or supported counted Each value with
  one Combo choice among ordinary colors. Reject repeated choices,
  duplicate entries, other mana types and unstable counts.
