# D-459 — One or more opponents' creatures attack you and go unblocked

Comprehensive Rules effective November 6, 2026.
[CR 509.1h, 509.3g, 603.2](603-triggered-abilities.md),
[CR 508.1b and 508.4](d308-attack-declaration-checks.md),
[CR 608.2h](608.2h-its-controller-that-player.md),
[CR 613.1b](303-auras-613-control.md),
[CR 400.7](d112-zone-change-triggers.md) and
[Forge blocker events](../forge/triggers-statics-replacements-keywords.md).

- Check at the conclusion of declaring blockers. An opponent
  must have one or more unblocked attackers attacking the
  ability's controller as a player. Exclude attacks on their
  planeswalker or on another player. Creatures that entered
  attacking also qualify. A blocked creature losing its
  blockers later cannot qualify.
- This watches one event for the whole group. Retain the
  attacking player as the recipient of the instructions even
  if an attacker leaves before the ability resolves.
- Draw first. Apply control of the original permanent in layer
  two with a new timestamp and no duration. Untap it separately.
  If that permanent left the battlefield, the draws still happen
  and its new object receives no control or untap effect.

Invented games in `tests/forge_unblocked_attacks.rs`.
