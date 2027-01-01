# D-729 — Giving a player the difference in poison counters

Read [CR 122.1, 704.5c](d096-player-counters.md),
[CR 608.2h](608-resolution.md),
[a player's own amount](d115-for-each.md) and
[replacement effects](614-616-replacement-prevention.md).

* Choose a legal player. A condition comparing the number they
  have at resolution does not limit the initial target choice.
* On resolution use that player's current counters. If fewer than
  the stated number, give them the positive difference as one
  counter event. Otherwise do nothing. The result cannot be negative.
* The event can be replaced, including adding twice as many.
  State-based actions are checked after resolution.

Forge PoisonEffect gives or removes counters according to the sign of
its amount. For this conditional instruction, require matching player,
kind, lower-than comparison and subtraction from the same bound.

The [Phyrexia release notes](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes)
confirm this order for Vraska.
