# D-1122 — Discarding an entire hand during resolution

CR 118.3, 118.11–12, 608.2c–d, 701.9a and 702.35a. See
[Perplex, ruling of 2005-10-01](https://mtg.wtf/card/rav/217/Perplex),
[Moonveil Regent, ruling of 2021-09-24](https://mtg.wtf/card/mid/149/Moonveil-Regent)
and [Forge cost syntax](../forge/script-format.md).

* A triggered “you may discard your hand. If you do, ...” and an
  “unless ... discards their hand” both present an optional payment
  on resolution. The former pays for the following effect, while
  the latter prevents the specified effect.
* Paying discards every card currently in the payer's hand at once.
  Both supported Forge spellings denote the entire hand, even if
  empty. A player can pay without ever choosing specific cards.
* Replacing an individual discard does not undo payment. A madness
  trigger waits until the spell or ability finishes resolving. The
  subsequent draw is mandatory once the player has paid.

Tests in `forge_discard_hand_payment` exercise acceptance, refusal,
empty hands, changes before resolution and a discard replacement.
