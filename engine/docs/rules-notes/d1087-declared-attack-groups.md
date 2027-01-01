# D-1087 Changing the creatures named by an attack declaration

[CR 400.7, 508.1m, 508.3, 508.4, 603.2c, 611.2c and 702.26b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

An attack declaration and a group of creatures attacking one destination
are different events. A planeswalker and its controller are two distinct
destinations. A battle doesn't qualify as either, even if its protector
is an opponent. The attacking player may be a third player.

The threshold for a declaration is fixed when the creatures attack. A
creature subsequently removed from combat is still part of that group if
it remains on the battlefield. A creature put onto the battlefield
attacking never joined the declaration. A permanent that left and returned
is a different object. Use the captured IDs throughout trigger ordering,
save/restore and resolution. No targets are chosen.

During trigger ordering and on the stack, show only current battlefield
members of a recognized attack group. Never publish a generic remembered
set, which might include cards from hidden zones.

Require a standalone, fixed, until-end-of-turn modification with no
competing remembered set. See `forge_declared_attack_groups`.

CR 603.3d, 601.2c and [D-552](d552-opponent-targets.md) also apply
when an attack listener shares a card with a goad instruction. Block
an optional per-opponent target list if the text requires a target
for each opponent.
