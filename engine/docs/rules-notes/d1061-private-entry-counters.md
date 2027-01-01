# D-1061 Conditional entry counters from a private library look

See [CR 202.3, 400.7 and 608.2](608-resolution.md),
[CR 122.6](122-counters.md), [D-753](d753-dig-battlefield.md) and
[CR 614.12](614-616-replacement-prevention.md).

A player may put a creature card from among the cards they looked at
onto the battlefield. The mana value test refers to that card, before
entry. Counters prescribed by the instruction are part of its entry
and can be modified by replacement effects. They are additional to
any counters native to the creature. A card that never enters cannot
get those counters.

Forge temporarily puts the selection on top and runs one of a pair of
ChangeZone links. Collapse the pair only for matching strict upper
and inclusive lower tests. Nothing is publicly revealed before entry.
The private decision is the same for a miss and a decline.
