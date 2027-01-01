# D-308 — Which creatures attacked

Comprehensive Rules, November 6, 2026. See
[declaring attackers](d128-attackers.md),
[planeswalkers and removal from combat](306-planeswalkers.md),
[extra combat phases](d194-extra-phases.md),
[resolution](608-resolution.md) and the
[Core Set 2021 release notes](https://magic.wizards.com/en/news/feature/core-set-2021-and-jumpstart-release-notes-2020-06-20).

- CR 508.1b,k,m, 508.3, 508.4. A player attack triggers once for
  the entire declaration meeting the condition. A creature put
  onto the battlefield attacking is absent from this declaration,
  even if it was attacking before the attackers were declared.
- CR 603.4, 608.2a,h, 400.7. A test of which of those creatures
  are attacking you or your planeswalkers uses only the declared
  objects. Check the condition again as the trigger resolves.
  Count a creature that left the battlefield according to what
  it was attacking just before leaving. A creature removed from
  combat while staying on the battlefield no longer counts.
- CR 506.4, 506.4c, 702.26b. Changing control or phasing out
  removes a creature from combat. If an attacked planeswalker is
  removed from combat, an attacker still present remains attacking
  but is no longer attacking a player or planeswalker.
- CR 608.2c,i. A later instruction asking whether any of those
  creatures attacked you directly uses the declaration as made.
  A departure or removal from combat does not undo an attack.
  Attacking your planeswalker does not count as attacking you.
- CR 500.8, 506.1, 508.1m, 107.1b. The first combat includes one
  without attackers. Test a declaration's combined power at that
  declaration, including negative values. A later change in power
  cannot alter it.
- CR 603.5, 608.2d. A "may" instruction to turn a
  [face-down creature](d209-manifest.md) face up is a choice
  made as the ability resolves.

Forge evidence in [trigger fields](../forge/triggers-statics-replacements-keywords.md)
and [filters](../forge/script-format.md). Invented games in
`tests/forge_attack_declaration_checks.rs`.
