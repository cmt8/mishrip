# D-853 Name the recipient of damage when scaling it or sizing tokens

[CR 120.9, 510.2, 603.2c](603-triggered-abilities.md) and
[CR 111.3](d206-sized-tokens.md) cover effects that create a token
whose size is the damage dealt to a player. At each simultaneous
damage event group only qualifying damage by recipient. The resulting
amount is fixed for each trigger. Other sources, even ones dealing
damage to the same player in that step, do not contribute. Separate
combat damage steps are separate events.

[CR 120.4 and 614.5](d121-damage.md) govern replacement of damage.
An opponent-only multiplier checks the recipient in relation to the
controller of the replacement effect. When it applies, the source
and recipient do not change. The modified damage is the amount
seen by subsequent damage triggers.
