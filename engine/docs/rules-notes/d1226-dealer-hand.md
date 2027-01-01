# D-1226. Exile from a damage source controller's hand

[CR 110.2a, 118.9, 120.9, 305.4, 400.7j, 406.3, 603.2,
608.2c and g–h, 712.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See also [D-603](d603-damage-controller.md).

- The trigger belongs to the permanent dealt damage. Group damage by
  source. Use the dealer's current controller as the trigger resolves,
  or its last known information if the source has left. This works for
  a spell or a sacrificed permanent as well as a surviving permanent.
- Exile a random card only from that player's hand. The rest of the
  hand stays private. Use the public object in exile for the next
  instruction. An empty hand supplies no object.
- Test for a land in exile before offering casts. A land may enter
  under the trigger controller's control. This is a put, so land
  play timing and per-turn allowances are irrelevant. Declining
  does not open the other branch.
- For a nonland card, that controller may instead cast a legal spell
  face immediately without its mana cost. Normal casting prohibitions
  and additional costs still apply. A declined card stays in exile.
