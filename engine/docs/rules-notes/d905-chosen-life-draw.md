# D-905 Choose how much life to pay as a draw trigger resolves

See [CR 107.3f, 118.3, 118.5, 118.12, 119.4, 608.2d](d536-life-to-draw.md)
and [CR 119.9, 121.2, 603.2–3](d593-life-gain-payment.md).

- Choose whether to pay when the ability resolves. For an
  unspecified amount, zero is legal and the player's current
  life total is the upper bound. If life can't change, only
  zero is legal. Paying the entire total can leave the player
  with zero life until the next state-based action check.
- A payment tied to an actual life gain uses that exact amount.
  Each gain has its own trigger. Do not recalculate after
  intervening life changes.
- Draw the chosen or fixed number one card at a time after paying.
  Leaving the battlefield does not cancel the waiting ability.
