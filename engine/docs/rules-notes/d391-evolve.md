# D-391 — Evolve and intervening size comparisons

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [triggering](603-triggered-abilities.md), [resolution](608-resolution.md)
and [counters](122-counters.md). Paraphrases follow.

* CR 702.100a,c–d. Each instance of evolve separately watches for
  another creature entering under the source controller's control.
  Compare power to power and toughness to toughness. Either greater
  characteristic suffices. Equality isn't greater. A creature and a
  noncreature permanent don't satisfy this comparison.
* CR 603.4 and 608.2a,h. Check both when triggering and on resolution.
  Either comparison can succeed at each check. Continuous effects,
  counters, and even another evolve trigger can change the result.
  If the entrant has left, use the characteristics it last had on the
  battlefield. Control of the entrant is a trigger criterion only.
* CR 400.7, 603.6a and 613.1. Simultaneous entrants see the abilities
  and characteristics they have after entering. Only the original
  source object receives the counter, and replacement effects can
  modify its placement. A later incarnation isn't that source.
* CR 702.100b. A distinct event watching for evolution requires
  attribution of actual counters to this resolving ability. Keep
  that watcher separate from an ordinary counter trigger.

Forge CardFactoryUtil.java emits a ChangesZone trigger and PutCounter
instruction for each Evolve keyword. Trigger.java also checks both
characteristics for the same Condition on other enters triggers.
