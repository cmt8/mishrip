# D-721 — A battlefield damage source with additional restrictions

Read [CR 113.7a, 608.2h](d597-destroy-dealer.md),
[CR 614, 615](614-616-replacement-prevention.md) and
[the damage source](d269-prevention-actions.md).

* Check the source of damage as damage would be dealt. A creature
  a player controls is a permanent, distinct from a creature spell
  that player controls or a card in another zone.
* Attributes such as creature type, artifact type and controller
  must all match the same source. Use its last information if an
  ability deals damage after its source leaves the battlefield.
* A damage multiplier applies once per affected event, including
  noncombat damage. A qualifying prevention can prevent just damage
  to the stated recipient. Ordinary ordering still applies.

Forge ValidSource uses inZoneBattlefield as a conjunctive property,
whether it appears alone or after a controller or type test.
