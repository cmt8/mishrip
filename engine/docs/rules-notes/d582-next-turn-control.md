# D-582 — Control lasting through your next turn

Comprehensive Rules effective November 6, 2026.
[CR 611.2a–c, 400.7](d216-pump-duration.md),
[CR 613.1b, 302.6](303-auras-613-control.md),
[CR 500.7, 614.10](d441-extra-turn-skips.md),
[CR 514.2](d372-until-cleanup.md) and
[Forge GainControl](../forge/effects.md).

- Gain control on resolution in layer 2. The permanent remains tapped.
  Its previous controller keeps the mana from any preceding activation.
  A control change neither changes zones nor creates a new permanent.
  The ability need not target a permanent identified by an event.
- Control of the one permanent lasts independently of the source.
  A permanent that left the battlefield and returned has become a
  different object. A later control effect takes precedence according
  to its own timestamp. Ending an earlier effect does not undo a later one.
- For a duration through the end of your next turn, record the player
  who controlled the resolving ability. Keep the effect through the
  current cleanup. The next turn that player actually starts, including
  an extra turn, keeps the effect through the end step and loses it
  in cleanup. A skipped turn never starts and does not end the change.

Invented games in `tests/forge_next_turn_control.rs`.
