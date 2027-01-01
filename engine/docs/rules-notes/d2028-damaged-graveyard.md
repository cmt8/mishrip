# D-2028 Exile up to the damage dealt from that player's graveyard

See the [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[damage recipient targets](d988-event-graveyard-targets.md), and
[variable targeting](d1343-variable-graveyard-returns.md).

- CR 603.2, 603.3d, 601.2c. Use the player who received damage and
  the amount actually dealt to that player. Choose zero or more
  distinct cards in that graveyard when putting the ability on the
  stack, up to that amount.
- CR 608.2b–c, 614.6, 400.7. Exile legal targets together and count
  only cards that made it to exile. A card in a new graveyard object
  cannot be substituted for the old target. Count creature and
  noncreature cards among these new objects separately.
- CR 113.7a, 119.3, 122.1a, 609.3. Put the counted counters on the
  source, then gain the counted life. If the original permanent is
  gone, that does not stop exile or life gain. All chosen targets
  becoming illegal prevents the entire ability from resolving.

Tests in `crates/harness/tests/forge_damaged_graveyard.rs`.
