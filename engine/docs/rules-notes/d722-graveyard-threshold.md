# D-722 — One graveyard target, two return destinations

Read [CR 608.2b–h](d141-monarch.md),
[CR 202.3e](d190-mana-value-filters.md) and
[counter types](d096-player-counters.md).

* A target requirement on a graveyard card does not inherit an
  instruction's later mana value comparison. Announce one qualifying
  card even if that comparison is currently false.
* At resolution first check target legality. If it remains legal,
  compare the target's mana value in the graveyard with the stated
  count at that time. An X in the card's cost counts as zero.
* The complementary comparison can yield only one destination.
  After the comparison, run replacements on the chosen move. A
  redirected move does not cause another attempt at the other zone.

Forge uses paired ChangeZone records with ConditionDefined Targeted,
a shared comparison amount and opposite cmcLE and cmcGT tests.
