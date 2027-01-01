# D-458 — Replacing life loss during the controller's turn

Comprehensive Rules effective November 6, 2026.
[CR 118.11](d130-exile-costs.md),
[CR 119.2–5, 120.3a–b](d104-life-this-turn.md),
[CR 119.8](d111-modes-and-life.md),
[CR 120.4c](d096-player-counters.md),
[CR 614.1a, 614.5, 616.1](614-616-replacement-prevention.md)
and [Forge replacement fields](../forge/triggers-statics-replacements-keywords.md).

- Restrict the replacement to life an opponent would lose during
  the controller's turn. Check the source's current controller.
  Apply each eligible replacement once. Affected players order
  competing effects. A forbidden loss cannot be replaced.
- Damage can produce a life loss. Finish damage replacements
  and prevention first. Modify the resulting life loss before
  committing the batch. Leave the damage amount unchanged
  for lifelink, commander damage and damage triggers. Infect
  to a player produces poison instead of a life loss.
- Include paying life and losing life to reach a specified
  total. Check affordability against the stated payment.
  A replacement may increase the life actually lost during
  payment without changing which cost was satisfied.
- Record the modified loss for life totals, per-turn history
  and life-loss triggers. A doubled loss is still one event.

Invented games in `tests/forge_life_loss_replacement.rs`.
