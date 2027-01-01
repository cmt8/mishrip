# D-964. An opponent excludes a card from an immediate offer

[CR 101.4, 400.7, 406.3, 601.3e, 608.2d, 608.2f–g, 712.8b–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-740](d740-exile-nonlands.md)
and [DigUntil, ChoosePlayer, ChooseCard and Play](../forge/effects.md).

- Exile cards in simultaneous rounds, stopping each library at
  the first nonland card that actually reaches exile or when no
  card remains. Each exiled card is public.
- The controller chooses an opponent during resolution. That
  opponent must exclude a nonland if possible. This is a choice
  among exiled cards, not a target or a casting decision. A card
  without a legal spell can still be excluded.
- The offer concerns all other cards exiled this way. Include
  skipped land cards when checking spell faces, even though the
  script's list of found cards omits lands. A modal card with a
  land front can have a castable spell back. Excluding a nonland
  card removes every face of that specific card from the offer.
- Allow the controller to cast up to the stated number without
  paying mana costs. Additional costs still apply. Check legal
  spells again after each cast and grant no priority until the
  resolving ability finishes. Leave uncast cards in exile.
