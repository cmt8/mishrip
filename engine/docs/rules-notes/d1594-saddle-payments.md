# D-1594 Remembering which creatures saddled each permanent

CR effective 2026-11-06. See [saddle](d1355-saddle.md), [sacrifice
amounts](d164-sacrifice-amounts.md), and [casting and activating](601-casting-602-activating-605-mana.md).

- CR 702.171, 602.2b. Tapping a creature for this cost saddles the
  specific object. The designation on the mount waits for resolution.
  Riders can saddle more than one permanent, and several riders can
  saddle the same permanent. Keep distinct public object identities.
- CR 400.7, 514.2, 702.26. A new object cannot take the place of
  rider or mount. Changing controller does not remove this history.
  Clear it at cleanup, including on phased-out permanents.
- CR 113.7a, 601.2c, 608.2b. A target can be any creature that
  saddled this particular source. Losing that creature makes that
  target illegal. The ability can still resolve after its source leaves.
- CR 118.12, 701.21, 608.2h. A sacrifice on resolution is optional
  and requires a creature the payer can actually sacrifice. Declining or
  being unable to pay skips both instructions. Use its last actual power,
  independent of its saddle contribution, clamping a negative count to
  zero (CR 107.1b). Draw before picking up to that many lands privately
  from the resulting hand. Put the chosen lands onto the field tapped.

Tests in `crates/harness/tests/forge_saddle_payments.rs`.
