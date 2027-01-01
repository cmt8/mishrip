# D-1826 Use a sacrifice trigger’s last known mana value

[CR 202.3, 400.7, 603.10a, 608.2h, 609.4b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[D-526](d526-remembered-mana.md) and [D-613](d613-next-end-step.md).

- A sacrifice event identifies one departing permanent. Use the last
  known characteristics of that permanent even if a replacement changed
  its destination or the source left before the ability resolved.
  A normal death does not count as a sacrifice. A group event has no
  single sacrificed permanent to measure.
- Choose the target when the triggered ability goes on the stack. Exile
  that many cards from that player's library, or as many as possible.
  The controller receives permission to play those specific objects and
  to spend mana as though it were any type to cast those spells. Normal
  timing, land limits and other spending restrictions continue to apply.
- The permission ends as the controller's next end step begins. Creating
  the permission during that step carries it past cleanup.
  See `forge_sacrifice_exile_play` for replacement, source removal,
  timing, zero mana value, public visibility and save/resume checks.
