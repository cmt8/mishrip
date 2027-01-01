# D-275 — Players attacked this turn and each player's last turn

Comprehensive Rules effective November 6, 2026. See the extracts for
[declaring attackers and looking back](d128-attackers.md),
[destinations](d270-attack-destinations.md),
[untapping](d179-untap-static.md), [life](d111-modes-and-life.md),
[extra turns](d189-extra-turns.md) and [losing the game](d193-game-end.md).
Tests in `crates/harness/tests/forge_attack_history.rs`.

- CR 508.1b–d,k, 508.4, 608.2i. Record only successful declarations.
  Attacking a player and attacking their planeswalker are distinct.
  A creature put onto the battlefield attacking has attacked neither.
  Neither dealing damage nor becoming blocked changes this record.
  Each further declaration tests that creature's earlier opponents.
- CR 400.7, 608.2i. Track a creature by its object ID across changes of
  control, phasing and copied characteristics. Leaving and returning
  gives it a new identity. A resolving ability still looks up its own
  source's history after that source has left.
- CR 500.7, 502.3, 508.1c. Preserve the declarations from each player's
  last completed turn separately, including turns with no attackers.
  An extra turn counts. Other players' turns don't displace that
  player's history. Use the creature's current controller to choose the
  record for an untap restriction or attack prohibition.
- CR 101.4, 119.3, 603.4, 104.3e, 800.4. A combat damage trigger can
  give its controller and the damaged player an equal amount of life
  in one batch. Apply an intervening life test again on resolution.
  An instruction making attacked players lose the game uses the
  players still in the game at that point, once each.
