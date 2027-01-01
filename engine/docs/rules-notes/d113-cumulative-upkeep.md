# Cumulative upkeep (D-113)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_cumulative_upkeep.rs`.

> **702.24a** Cumulative upkeep is a triggered ability that imposes an increasing cost on a
> permanent. “Cumulative upkeep [cost]” means “At the beginning of your upkeep, if this
> permanent is on the battlefield, put an age counter on this permanent. Then you may pay
> [cost] for each age counter on it. If you don’t, sacrifice it.” If [cost] has choices
> associated with it, each choice is made separately for each age counter, then either the
> entire set of costs is paid, or none of them is paid. Partial payments aren’t allowed.

> **702.24b** If a permanent has multiple instances of cumulative upkeep, each triggers
> separately. However, the age counters are not connected to any particular ability; each
> cumulative upkeep ability will count the total number of age counters on the permanent at
> the time that ability resolves.

> **603.4.** A triggered ability may read “When/Whenever/At [trigger event], if [condition],
> [effect].” … If the ability triggers, it checks the stated condition again as it resolves.
> If the condition isn’t true at that time, the ability is removed from the stack and does
> nothing. …

> **122.1.** A counter is a marker placed on an object or player that modifies its
> characteristics and/or interacts with a rule, ability, or effect. … Counters with the same
> name or description are interchangeable.

> **614.1a** Effects that use the word “instead” are replacement effects. …

> **118.3.** A player can’t pay a cost without having the necessary resources to pay it fully.
> …

> **119.4.** If a cost or effect allows a player to pay an amount of life greater than 0, the
> player may do so only if their life total is greater than or equal to the amount of the
> payment. …

Reading:
- One triggered ability at the beginning of its controller's upkeep. "If this permanent is on
  the battlefield" is an intervening "if": the ability triggers from the battlefield, and does
  nothing if the permanent has left by the time it resolves.
- The age counter is put on by the resolving ability, an ordinary counter: replacement effects
  that change how many counters are put (614.1a) apply to it.
- The cost is counted as the ability resolves (702.24b: "at the time that ability resolves"),
  after the counter: [cost] once for each age counter, paid in full or not at all (118.3; a
  life cost is that much life, 119.4). Not paid: sacrificed.
- "If [cost] has choices associated with it, each choice is made separately for each age
  counter": costs with choices (sacrifice a land, discard a card, …) are not built.
