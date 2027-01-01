# D-455 — A targeted opponent may draw and draws outside that player's turn

Comprehensive Rules effective November 6, 2026.
[CR 115, 608.2b–d](608-resolution.md),
[CR 121.1–2](d195-draws-and-hand-counts.md),
[CR 603.2, 603.4–5](603-triggered-abilities.md),
[CR 603.2g and once-per-turn wording](d112-zone-change-triggers.md) and
[Forge Draw](../forge/effects.md).

- An opponent named as a target is chosen when the ability
  goes on the stack. If all targets become illegal, none of
  its instructions happen. If the opponent remains legal,
  carry out earlier instructions before asking that opponent
  whether to draw. Only the deciding player sees the choice.
- A separate “if it isn't that player's turn” comparison
  concerns the player who drew, not the controller of the
  trigger. In multiplayer, both of those players may be
  opponents of the active player. Use the original drawer
  for the check even when resolving later.
- A replaced draw that never happens supplies no event.
  Checking the condition precedes applying a trigger limit.
  A once-per-turn limit on an ability covers all opponents
  and clears on the next turn.

Invented games in `tests/forge_opponent_draws.rs`.
