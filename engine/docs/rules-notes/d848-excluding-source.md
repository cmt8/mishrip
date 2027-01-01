# D-848 A delayed modifier that excludes its source

See [delayed abilities (CR 603.7b,d–e)](d106-reflexive-and-lasting-triggers.md),
[resolution (CR 608.2c)](608-resolution.md), [CR 704](704-sba.md)
and [lasting effects (CR 611.2c)](611.2-lasting-effects-615-prevention.md).

* A modifier lasting until end of turn affects the set of
  permanents matching when it resolves. A later modifier
  chooses its set anew. They accumulate until cleanup.
* State-based actions wait for the entry ability to finish.
  If that ability first reduces toughness and then creates a
  listener, it can see a creature with zero toughness die.
  Each death triggers once, including simultaneous deaths,
  the source's own death and a token's move to the graveyard.
* The delayed ability keeps the original source, even after it
  leaves. It excludes exactly that object, not another creature
  with the same name. It can begin even if the source has left.
  Returning that card makes a new object (CR 400.7).

In Forge, RememberObjects Self and the negative IsRemembered
filter serve only to exclude the source from the modifier.
They do not require a permanent to remain on the battlefield.
