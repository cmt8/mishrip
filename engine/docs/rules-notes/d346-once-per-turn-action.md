# D-346 — Optional actions limited to once each turn

Comprehensive Rules, November 6, 2026. See
[CR 603.2h, 603.3a and 603.5](603-triggered-abilities.md),
[turn limits](d112-zone-change-triggers.md),
[Modern Horizons 2 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-2-release-notes-2021-06-04)
and [Lost Caverns of Ixalan release notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes).

- CR 603.2h, 603.5. The trigger is eligible while the source's
  controller has not chosen the indicated action this turn.
  Declining, or countering the ability, leaves the option open.
- CR 603.2c–d, 608.2c. Multiple instances can trigger and wait on
  the stack. Once the player accepts, further instances resolve
  without the option. Record the choice before performing the
  instruction so the resulting events cannot trigger it again.
- CR 113.2c, 400.7. Keep each object's printed ability independent.
  A second copy of the permanent has its own allowance. A change
  of controller leaves each player's choices distinct.
- CR 707.10. An ability copied on the stack still uses its
  source and decision maker. Its resolution is another opportunity
  to choose only while the action remains available.

See [Forge trigger fields](../forge/triggers-statics-replacements-keywords.md)
under `ResolvedLimit`. Invented games in `tests/forge_once_actions.rs`.
