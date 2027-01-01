# D-144 — Ability words and graveyard counts

Use the [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and these existing extracts.

- [CR 207.2c](d110-mana-riders.md) treats ability words as labels.
  Follow the printed conditions and the script fields implementing
  them. Threshold asks for at least seven cards in your graveyard.
  Delirium asks for at least four different card types among cards
  there. Metalcraft checks control of at least three artifacts.
  Hellbent requires an empty hand.
- [CR 700.4, 608.2i and 111.7](d100-this-turn.md) determine whether a
  creature died this turn. Morbid checks an event, so moving the card
  again cannot undo the death. Tokens die too. A replacement sending
  a creature elsewhere instead of to the graveyard prevents its death.
- Under CR 205.2a, 205.3 and 205.4a, count each card type once. A
  legendary artifact creature contributes two card types. Kindred
  is a card type. For permanent types only, CR 110.4 restricts the
  count to artifact, battle, creature, enchantment, land and planeswalker.
  [CR 111.6](614-doublers-603.2d-additional-triggers.md) excludes tokens
  from card counts even before the next state-based actions.
- CR 201.2 and 202.3 distinguish the number of different names and
  mana values from the total mana value of those cards. As in
  [D-135](d135-counting.md), a nameless object supplies no name.
  Count X off the stack as zero. Count each matching card once,
  even if it matches more than one alternative.
- [CR 613.1 and 613.8a](613-layers.md) require using a current view
  of cards including type-changing effects in graveyards, and
  considering the dependency of an effect on other type changes.
  [CR 603.4](603-triggered-abilities.md) checks an intervening if
  at the event and on resolution. [CR 608.2c and 608.2h](608-resolution.md)
  check each conditional instruction when it is reached.

[Forge script format §§2, 6](../forge/script-format.md) and
[trigger fields](../forge/triggers-statics-replacements-keywords.md)
distinguish activation restrictions, trigger conditions, conditional
instructions and expressions. Forge AbilityUtils.xCount uses the
creature entries to the graveyard from the battlefield for Morbid.
Its countCardTypesFromList takes the union of the cards' core types.

[CR 601.2f, 602.5 and 605.3](601-casting-602-activating-605-mana.md)
also apply these counts when determining cost reductions and during
mana payment. The player must be able to activate the mana ability
when they use it.
