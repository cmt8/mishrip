# D-388 — The entrant's controller may tap it

Comprehensive Rules effective November 6, 2026.
[CR 603.2c and 603.6a](603-triggered-abilities.md),
[CR 118.3, 118.12–12a](601-casting-602-activating-605-mana.md),
[CR 302.6](d087-tap-costs.md), [CR 608.2d](608-resolution.md)
and [Forge costs](../forge/script-format.md) §3.

- When a matching permanent enters untapped, remember which
  player controlled it at entry. An artifact creature counts once
  for a trigger watching artifacts or creatures. A tapped entrant
  never triggers this ability.
- On resolution the original player may tap that permanent as a
  cost. Only the identified object can be tapped, even if it now
  has a different type or controller. This instruction does not
  restrict it to a permanent the player still controls. The
  creature's own tap symbol is not involved, so a new creature
  can pay.
- A permanent already tapped, phased out or no longer present
  cannot pay. No substitute can be chosen. If there is no player
  to ask, no payment possible, or the player declines, carry out
  the instruction for nonpayment. Otherwise record the payment
  as a tap for a cost. Resolve each trigger independently.

Invented games in `tests/forge_tap_entrant.rs`.
