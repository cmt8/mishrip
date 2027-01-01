# D-2180 — Triggered mana for each permanent of a creature type

CR 106.12a, 605.1b and 605.4a (2026-11-06). Tapping a land to
activate a mana ability can trigger an Aura's mana ability even if
it will ultimately add no mana. The triggered ability resolves
after payment and resolution of the original ability. The
recipient is the land's controller, potentially a different
player from the Aura's controller.

CR 205.3m, 608.2h, 702.73 and 109.2. Count all battlefield
permanents with the named creature type, including Kindred
permanents, changelings and opponents' permanents. Recount on
resolution, so a permanent sacrificed for the activated ability
is no longer included. During planning track each contributor
as a separate dependency. A zero count produces no mana.

See [triggered mana abilities](d102-what-mana-abilities-make.md),
[Forge mana effects](../forge/effects.md) and the
[land Aura example](https://mtg.wtf/card/ons/255/Elvish-Guidance).
Require a single known creature type with no other filters or
arithmetic and a single fixed kind of mana.
