# D-1224. Optional waterbend as an additional cost

[CR 118.8, 118.9d, 302.6, 601.2b and f–h, 611.2a, 701.67a–c,
702.51, 702.126 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See also [D-758](d758-waterbend.md).

- Announce an optional additional cost as the spell is cast.
  Determine one total including that cost and all increases, then
  apply reductions. An alternative cost or permission to cast without
  paying the mana cost still allows the additional cost.
- Only generic mana up to the waterbend component may be paid by
  tapping untapped artifacts and creatures the payer controls.
  No other generic mana, colored symbols or mana ability costs
  qualify. Summoning sickness does not prohibit those taps. A
  permanent also usable for mana, convoke or improvise can pay by
  tapping only once. Finish mana abilities before direct payments.
- The paid branch applies even with no taps and on copies of that
  spell. A copy is never asked for another payment. An unlimited
  hand size for the rest of the game persists after resolution and
  across turns. No maximum applies in cleanup.
- Forge [script format](../forge/script-format.md) distinguishes
  optional generic costs from kicker and reads the paid branch of
  their conditional expression first. For ChangeZoneAll with no
  player specified, all graveyards are scanned. Filtering to your
  own cards leaves your graveyard alone, including its shuffle when
  empty. See [effects](../forge/effects.md).
