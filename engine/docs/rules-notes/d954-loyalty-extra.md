# D-954. Extra loyalty activations this turn

[CR 602.2, 603.4, 606.3, 609.4, 611.2c, 613.11](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06), [Magic 2015 release notes](https://magic.wizards.com/en/news/feature/magic-2015-core-set-release-notes-2014-07-07)
and [D-953](d953-loyalty-twice.md).

- Track which player activated a planeswalker's loyalty ability.
  Check the permanent's types then. Later type changes, control
  changes and zone moves do not change that history. Copies on the
  stack do not contribute. An intervening condition is checked both
  at the beginning of the end step and when the trigger resolves.
- An extra permission to ignore previous activations applies to
  every planeswalker the player controls, even one that arrives after
  the permission resolves. It remains in force if the source leaves.
  It does not waive timing rules or costs.
- Each resolution grants an independent extra use per planeswalker.
  Use the normal limit first, including any current twice permission.
  Track extra uses by activating player and object, separately from
  the ordinary count across all players. A previously used twice
  permission does not spend a later grant.
