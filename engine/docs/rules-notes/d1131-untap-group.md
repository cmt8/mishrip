# D-1131 Count a player's own untap-step group

[CR 502.3–4, 603.2c, 603.10, 701.26b](d215-untap-triggers.md),
[other players' untaps](d196-untap-others.md),
[CR 122.1d, 614.6](d134-untap.md),
[Forge UntapAll](../forge/triggers-statics-replacements-keywords.md).

- The active player determines which of their permanents untap.
  Keep the controllers from that determination. Other players may
  untap permanents at the same time due to static abilities.
  Those are separate players' untaps.
- Only count actual changes from tapped to untapped. Removing
  a stun counter instead contributes nothing. One or more changes
  by the active player make one trigger, which uses the abilities
  present after the event and records the group size.
- No player receives priority in this step. Use the recorded size
  when the ability resolves even if some of the permanents are
  tapped again or have left the battlefield.
- Forge's Untap phase groups changes by player. TriggerUntapAll
  filters the map with ValidPlayer and ValidCards before providing
  the amount. Accept only the active player's own step and the
  unrestricted permanent filter.

Invented games in `tests/forge_untap_group.rs`.
