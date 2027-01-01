# D-151 — Granting exalted and watching for the first life gain or loss

CR effective November 6, 2026. Excerpts from the checked-in [keyword and
combat rules](702-evasion-protection-keywords-701-actions.md), [abilities
granted to objects](113-abilities-given.md), [attack history](d128-attackers.md),
[phasing](d108-phasing.md), [copies](707-copies.md), [life history](d104-life-this-turn.md) and
[trigger rules](603-triggered-abilities.md). Tests in
`crates/harness/tests/forge_exalted_life.rs`.

> 702.83a Exalted is a triggered ability. “Exalted” means “Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.”

> 506.5. A creature attacks alone if it’s the only creature declared as an attacker during the declare attackers step. A creature is attacking alone if it’s attacking but no other creatures are. […]

> 508.4. […] Such creatures are “attacking” but, for the purposes of trigger events and effects, they never “attacked.” […]

> 113.2c […] An object may also be granted additional abilities by a spell or ability. If an object has multiple instances of the same ability, each instance functions independently. […]

> 113.7a Once activated or triggered, an ability exists on the stack independently of its source. […]

> 707.10b A copy of an ability has the same source as the original ability. […]

> 603.7c A delayed triggered ability that refers to a particular object still affects it even if the object changes characteristics. However, if that object is no longer in the zone it’s expected to be in at the time the delayed triggered ability resolves, the ability won’t affect it. […]

Use the existing declaration-time attack event. A second attacker leaving
or a token entering attacking does not change who attacked alone. Every
instance of exalted has the permanent it was granted to as its source,
including a noncreature permanent. Resolution affects only the creature
that attacked, if that object is still present. The trigger continues to
exist if the granting effect or source disappears.

> 119.9. Some triggered abilities are written, “Whenever [a player] gains life, . . . .” Such abilities are treated as though they are written, “Whenever a source causes [a player] to gain life, . . . .” If a player gains 0 life, no life gain event has occurred, and these abilities won’t trigger.

> 119.4. […] If a player pays life, the payment is subtracted from their life total; in other words, the player loses that much life.

> 120.3a Damage dealt to a player by a source without infect causes that player to lose that much life.

> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.

> 603.2g An ability triggers only if its trigger event actually occurs. An event that’s prevented or replaced won’t trigger anything.

> 603.10. Normally, objects that exist immediately after an event are checked to see if the event matched any trigger conditions, and continuous effects that exist at that time are used to determine what the trigger conditions are and what the objects involved in the event look like. […]

The first gain and the first loss each turn are independent facts about
each player. Inspect the life record before a simultaneous batch and the
actual changes it produced. Only one can be first for each player and sign.
This test applies even when an ability was just granted or the permanent
only recently entered. It differs from a limit on how often one ability
can trigger. The triggers here can identify the player. Expressions asking
for the amount of a simultaneous first event remain unsupported.
