# D-587 — Attacking a player tied for the highest life total

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.pdf)
CR 702.105a–b, [508.1, 508.4](d128-attackers.md),
[603.4](603-triggered-abilities.md),
[500.8–10](d194-extra-phases.md),
[122.1](122-counters.md),
[603.10a](d276-delayed-death.md),
[608.2h](d308-attack-declaration-checks.md)
and [2023 release notes](https://magic.wizards.com/en/news/feature/commander-masters-release-notes).

- Dethrone asks at declaration whether the creature attacks a
  player whose life total is at least as high as every player
  still in the game. Include the attacking player in that
  comparison. A planeswalker is not its controller. A creature
  put onto the battlefield attacking was not declared.
- Each instance triggers separately. A later change to life
  totals does not undo dethrone. Resolution puts the counter on
  the same object if it remains on the battlefield.
- A separate ability watching the first attack this turn with
  an intervening condition about which player is attacked checks
  that condition again on resolution. Test the ongoing attack,
  including removal from combat. A departing permanent uses
  the destination of its last attack. A later attack on the leader
  cannot become the first attack if the first one failed.
- A grant of the keyword is an additional independent triggered
  ability. When a creature with a counter dies, use its last
  battlefield type for a creature restriction, even if the
  script names a card and the text specifically says creature.

Invented games in `tests/forge_attacking_a_life_leader.rs`.
