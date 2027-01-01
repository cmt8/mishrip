# D-279 — Destination of a countered spell

Effective 2026-11-06, [CR 701.6](d107-counter-ability.md),
[608.2b, 608.2c](608-resolution.md),
[614.15, 616.1a](614-616-replacement-prevention.md),
[702.34a](118.9-alternative-costs.md),
[903.9a–b](903-commander.md) and [707.10](707-spell-copies.md).

* Countering a spell cancels it and normally puts it in its
  owner's graveyard. A countering instruction that replaces
  its own move applies that change first. Perform one move to
  the specified zone. There is no intermediate graveyard visit.
* Propose the modified move with the counter cause intact.
  Other applicable replacements still work. For example,
  flashback can change a return to hand into exile, and an owner
  can opt for the command zone in place of hand or library.
* Recheck targets as resolution starts. An illegal sole target
  stops the spell resolving, including any independent draw.
  If that target is legal but can't be countered, leave it on
  the stack, emit no counter event and continue the instructions.
  A paid “unless” cost also avoids countering and its destination.
* [Forge Counter](../forge/effects.md) can specify a fixed
  destination for a spell. A countered ability simply leaves
  the stack, and a spell copy doesn't leave a card in a new zone.
  This translation excludes taking control of a countered
  permanent spell and destination choices.
