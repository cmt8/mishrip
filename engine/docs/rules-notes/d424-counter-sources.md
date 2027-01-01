# D-424 — The player putting counters

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [122](122-counters.md), [damage results](d096-player-counters.md) and
[counter replacement effects](614-doublers-603.2d-additional-triggers.md).

* CR 109.5, 608.2c and 701.34a. Check the player performing the
  instruction separately from its recipient. For example, when you
  proliferate on an opponent and one of their permanents, you give
  both the new counters. Check each kind separately.
* CR 120.3b,d,g. The controller of a damage source gives poison
  counters for infect or toxic, or puts -1/-1 counters on creatures
  for infect or wither.
* CR 122.6a, 614.12. Use the controller of an entering permanent
  when an effect doesn't identify a different player putting the
  counters. Check the permanent as it will exist on the battlefield.
* CR 107.7, 614.5, 614.16, 616. A replacement that cares who puts
  counters also applies to costs such as adding loyalty. Further
  replacements that need an effect may then apply. The affected
  player or permanent's controller chooses the order. Keep checking
  for positive amounts and previously unused replacements.

Forge ReplaceAddCounter.java checks ValidObject against the affected
entity and ValidSource against the player in the counter table.
ReplaceCounterEffect.java changes the matching count of each kind.
Its ChooseCounter branches on multiple placing players in one event.
Here a proposed placement always has a single placing player.
