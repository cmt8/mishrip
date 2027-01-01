# D-1621 Mana abilities that make each player lose life or check the city's blessing

See [mana side effects](d528-opponents-gain-life.md) and the
[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 605.1a, 605.3b, 119.3 and 117.5. No player is targeted.
  Produce the mana, then apply each player's life loss in one batch.
  Individual prohibitions still matter. A resulting trigger waits
  until the game would next give priority.
- CR 119.4 and 601.2g–h. Losing life is an effect, so an activation
  can be legal even at low life. If a later cost requires a life
  payment, reserve enough life after the activation.
- CR 702.131. Recheck the city's blessing at resolution. Once
  acquired, that designation lasts for the rest of the game.
  The planner may omit this penalty once its controller has it.

Tests in `crates/harness/tests/forge_mana_life_loss.rs`.
