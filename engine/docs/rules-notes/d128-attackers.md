# D-128 — declarations of attackers

Comprehensive Rules effective 2026-11-06. Excerpts from [attackers](306-planeswalkers.md),
[attacking triggers](508-701-attack-triggers-keyword-actions.md), [entering attacking](d107-enters-attacking.md),
[triggered abilities](603-triggered-abilities.md), [resolution](608-resolution.md)
and [zone changes](400-hidden-information.md). See also [CR 508.3b–e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Tests in `crates/harness/tests/forge_attackers.rs`.

> 508.1b If the defending player controls any planeswalkers, is the protector of any battles, or the game allows the active player to attack multiple other players, the active player announces which player, planeswalker, or battle each of the chosen creatures is attacking.

> 508.1k Each chosen creature still controlled by the active player becomes an attacking creature. …

> 508.1m Any abilities that trigger on attackers being declared trigger.

> 508.3a An ability that reads “Whenever [a creature] attacks, . . .” triggers if that
> creature is declared as an attacker. Similarly, “Whenever [a creature] attacks [a player,
> planeswalker, or battle], . . .” triggers if that creature is declared as an attacker
> attacking that player or permanent. Such abilities won’t trigger if a creature is put onto
> the battlefield attacking.

> 508.4. … Such creatures are “attacking” but, for the purposes of trigger events and effects, they never “attacked.” …

> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.

A trigger for a creature attacking can fire for each attacking creature. A
trigger for a player attacking, or for a player or planeswalker being attacked
by one or more creatures, looks for a matching declaration (508.3b–e).
Distinguish an attack against a player from an attack against that player's
planeswalker. The defending player for either is that player (508.5).

> 603.4. … If the ability triggers, it checks the stated condition again as it resolves. … (The word “if” has only its normal English meaning anywhere else in the text of a card; this rule only applies to an “if” that immediately follows a trigger condition.)

> 608.2i Some effects look back in time and require information about previous game states and actions rather than considering the current game state. If such an effect requires information from the game about an object or group of objects, and that effect is not taking any actions on those objects, they don’t need to be currently in the zone they were in at the time of that previous game state or action, nor do they need to currently meet the criteria described in the action, as long as they did so at the specified time. This is an exception to 608.2h.

> 400.7. An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. …

- “Attacks while you control …” and “this and at least two other creatures
  attack” qualify the event itself. Later removal of an artifact or a fellow
  attacker cannot change the event. A live intervening “if you control …”
  must still be true when the ability resolves.
- “If you attacked with creatures with total power … this combat” refers
  to a completed declaration. Its truth cannot change before resolution.
  Use the sum of those declared creatures' powers, including negative power
  and continuous effects then. Ignore earlier tokens put into combat attacking.
- For “you attacked this turn” and “for each creature you attacked with
  this turn”, retain the different objects declared by that player. Removing
  one from combat, changing its type or control, or losing the creature
  doesn't undo the attack (see the example after 608.2i). A creature
  declared twice remains one object. A creature that leaves and returns
  can be another. Clear the record for a new turn.

Forge's `AbilityUtils` counts distinct game objects for `Count$AttackersDeclared`.
`WrappedAbility` skips a resolution check for `NoResolvingCheck`. See
[the Forge trigger notes](../forge/triggers-statics-replacements-keywords.md).

[CR 107.1b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
requires negative game values to contribute to a calculation or comparison.
Sum signed powers before converting a result into a nonnegative game amount.
For instance, creatures with power 4, 2 and −1 total 5.

Some raid abilities return their own card from a graveyard.
From [where abilities function](702.29-cycling-113.6-ability-zones.md):

> 113.6m An ability whose cost or effect specifies that it moves the object it’s on out of a particular zone functions only in that zone, unless its trigger condition or a previous part of its cost or effect specifies that the object is put into that zone or, if the object is an Aura, that the object it enchants leaves the battlefield. …

Use the graveyard object where the ability was activated. This isn't a target.
If the card leaves the graveyard and comes back before resolution it's another
object, so even a second activation can return it only once (400.7).

For the Oracle cross-check, [CR 308.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
gives Kindred cards creature subtypes. “Goblins” can include noncreature
permanents, whereas “Goblin creatures” excludes them.
