# D-610 — Pay for an attacker facing a particular defender

Comprehensive Rules effective November 6, 2026.
[CR 508.1, 508.5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.pdf#page=84),
[CR 603.2c, 603.4](603-triggered-abilities.md),
[CR 608.2h](d603-damage-controller.md),
[Commander Masters release notes](https://media.wizards.com/2023/downloads/CMM_Release_Notes/EN_MTGCMM_ReleaseNotes_20230616.pdf#page=59)
and [Forge Attacks](../forge/triggers-statics-replacements-keywords.md).

- Each opposing creature declared as an attacker generates
  a separate event. An attacking creature put onto the battlefield
  was never declared and does not qualify.
- Check which player defends against this creature when it
  attacks and again on resolution. An attack on a planeswalker
  refers to that planeswalker's controller. A battle would refer
  to its protector. If the attacker leaves combat, use its last
  defending player. The engine's combat options currently allow
  attacks on players and planeswalkers.
- On resolution ask that creature's controller whether to pay
  for this attack. Use the attacker’s current controller, or the
  last known controller if it left the battlefield. A change of
  controller can change the payer without changing the defender.
  A declined payment creates a token before blockers are declared.

Invented games in `tests/forge_defending_player.rs`.
