# D-1599 Grant warp to permanent cards in hand

See [warp](d211-warp.md) and [CR 400.7g, 601.3, 608.3g, 613.1, 702.185,
707.2 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- Check the matching face as part of proposing a spell. A type or color
  change before layer 6 can change which cards receive the grant. A card
  matching multiple branches receives this grant once.
- Only cards in the player’s hand qualify. Ordinary timing, additional
  costs and casting restrictions apply. A land face cannot be cast.
- The ability used to cast the card continues to apply on the stack
  (CR 400.7g). Removing the grantor after that point does not prevent the
  delayed trigger. A spell copy retains the alternative-cost choice but
  does not copy an ability granted by a continuous effect in hand.
- On resolution the original spell sets up the usual warp delayed
  trigger. The owner may cast the same exiled object only on a later
  turn through that permission.

Tests in `crates/harness/tests/forge_granted_warp.rs`.
