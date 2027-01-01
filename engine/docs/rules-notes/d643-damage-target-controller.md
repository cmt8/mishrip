# D-643. Damage to one player and their permanents

See [CR 115.1, 120.3–4, 608.2b, 608.2h, 615.1 and 704.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [damage to a controller](d603-damage-controller.md).

The spell or ability has exactly one player target. Check its legality
before resolution. Select the permanents by current controller and type
when applying the instruction. The permanents are not targets, so
hexproof does not spare them. A creature planeswalker qualifies only
once. Use the same source for all the damage and propose it in one
batch. Apply individual prevention and replacement effects, and wait
for the normal state-based action check before removing lethal objects.

In Forge's `DamageAllEffect.resolve`, the first targeted player
restricts the permanent list by controller before the card filter
is applied. This also covers a plain creature/planeswalker filter
with no explicit controller suffix. Handle the single-player forms
with fixed printed damage here. Keep other targets and scopes closed.
