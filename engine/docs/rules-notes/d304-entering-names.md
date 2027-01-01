# D-304 — Intervening name checks on entering creatures

[Wizards, Ravnica Allegiance release notes, Guardian Project](https://magic.wizards.com/en/news/feature/ravnica-allegiance-release-notes-2019-01-16).
See also [names](d135-counting.md), [triggered abilities](603-triggered-abilities.md),
[resolution](608-resolution.md) and [reviewed import corrections](d250-reviewed-imports.md).
Tests in `crates/harness/tests/forge_entering_names.rs`.

- CR 201.2a, 603.4, 608.2a. Compare names when the creature enters
  and when the trigger resolves. Another creature controlled by
  the trigger's controller, including a token, or a creature card in
  that player's graveyard with the same name defeats the condition.
  An object without a name shares no name with another.
- CR 603.6a, 608.2h, 400.7. Simultaneous entrants see one another.
  Use the triggering object's current name or, if it left, its last
  known name. Its card in the graveyard or a new permanent it became
  can match the old creature's name. Never compare an object to itself.
- CR 108.1. The pinned Forge properties YourGraveyard and
  OtherYourBattlefield check all objects in the respective sets.
  The reviewed input instead pairs a trigger check and resolution
  check of the same expression. Use the narrower creature scope only
  with explicit agreement of the trigger description and Oracle.
