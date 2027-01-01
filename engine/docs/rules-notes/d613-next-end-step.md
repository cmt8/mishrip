# D-613 — Permission to play exiled cards until your next end step

Comprehensive Rules effective November 6, 2026.
[CR 500.4, 514.2, 611.2a](611.2-lasting-effects-615-prevention.md),
[CR 305.1–3, 400.7, 601.2](d103-play-permission.md),
[CR 513.1–2, 603.2b](603-triggered-abilities.md),
[Forge Effect](../forge/effects.md).

- The permission applies only to the identified cards in exile
  and only to the player given permission. Leaving that zone
  creates a new object that cannot use the permission.
- Until the player's next end step means the next time that
  player begins an end step, including the current turn if
  the step has yet to begin. An opponent's end step does not
  end it. A permission created during the relevant end step
  lasts past that turn's cleanup.
- End the permission before end-step triggers resolve and
  players receive priority. Playing a card while the permission
  is live still follows the usual timing, costs and land limits.

Invented games in `tests/forge_next_end_step.rs`.
