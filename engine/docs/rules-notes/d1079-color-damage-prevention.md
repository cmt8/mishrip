# D-1079 Temporary prevention from sources of named colors

[CR 611.2a, 611.2c, 615, 702.11 and 800.4a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The spell gives the current permanents hexproof. The prevention rule
  checks the recipient's type and controller when damage would be dealt.
  A later creature can benefit from the prevention without hexproof.
  Check colors on each actual source. Multicolored sources need only
  match one of the colors. The prevention doesn't protect the player.
* [Forge Effect](../forge/effects.md) and the pinned
  `EffectEffect.resolve` set the granted replacement's active zone to
  Command after parsing it. This is specific to the temporary effect
  object, independent of ordinary battlefield abilities or emblems.
* Accept `ExileOnLost` only for a rule on creatures you control.
  Once the player leaves they can no longer control a creature, so
  there's no effect on remaining players. The engine has no separate
  effect card to exile. Other scopes and durations stay blocked.
* See `forge_color_damage_prevention` for timing, source colors,
  controller, recipient and expiration tests.
