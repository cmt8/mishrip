# D-142 — Comparing quantities for an ability

Use the [Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the existing extracts below.

- CR 103.4, [103.4c and 903.7](903-commander.md) define starting life.
  Use the game's starting life even when a scenario begins midgame.
  [CR 119.2–5](d104-life-this-turn.md) change current life. CR 107.1b
  uses signed totals in comparisons. Compare in a wider integer type,
  including for twice the current life versus the starting life.
- [CR 102.3](d115-for-each.md) and [CR 800.4](d104-life-this-turn.md)
  restrict comparisons against an opponent to other players still in
  the game. Compare each opponent separately. A player with the largest
  hand need not be the one with the most life or creatures. [CR 402](402-305-401.5-rules-about-players.md)
  makes hand size distinct from the identities of cards in hand.
- [CR 602.5](601-casting-602-activating-605-mana.md) asks about an
  activation restriction on activation. [CR 603.4](603-triggered-abilities.md)
  checks an intervening if at the event and again on resolution. A static
  condition is evaluated in the current layer walk under [CR 611.3a and
  613.1](613-layers.md).
- [CR 608.2b, 608.2c and 608.2h](d119-object-conditions.md) check
  legality at resolution and read information when the instruction
  needs it. A condition on one instruction does not gate the following
  instructions. Branches check the condition once before either branch.
  Compare the current target's mana value or toughness to the appropriate
  count at that point. Do not assume a zero value for an illegal target.
  [CR 202.3e](601-casting-602-activating-605-mana.md) includes a chosen
  value for X on the stack, unlike the calculation for a permanent.
  [CR 400.7](d119-object-conditions.md) prevents matching a target to
  the card it became.

Forge AbilityUtils.xCount reads YourStartingLife from the player's
initial life and YourLifeTotal from the player's present life.
AbilityUtils.playerXProperty uses the hand size for CardsInHand.
See [the expression grammar](../forge/script-format.md) for arithmetic
suffixes and comparisons.
