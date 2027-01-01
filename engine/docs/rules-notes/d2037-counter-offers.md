# D-2037 Any player may pay to counter the spell

See [CR 101.4, 118.12, 119.4, 603.3, 608.2d, 609.3 and 701.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
the [life payment ruling](https://mtg.wtf/card/sld/1859/Temporal-Extortion)
and the [discard ruling](https://mtg.wtf/card/plc/77/Phantasmagorian)
dated February 1, 2007.

- The cast trigger resolves above its spell. Offer the payment
  starting with the active player and proceeding in turn order,
  including the caster. Pay when accepting. Each payment attempts
  to counter that spell immediately. Remaining players still get
  their decisions even when the spell has already been countered.
- Life is measured as the choice arrives. Half rounds up. A
  player can pay exactly their life total, and zero life can
  always be paid. State-based actions wait for resolution.
- A prohibited payment cannot be made. Apply the restrictions on
  [opposing sacrifices](d1476-opposing-sacrifices.md) to an optional
  sacrifice caused by the trigger (see the
  [release notes](https://media.wizards.com/2024/downloads/INR_Release_Notes_hzvmSd7KJG/EN_MTGINR_ReleaseNotes_20240903.pdf#page=59)).
  A successful payment stands even
  if the spell cannot be countered.

Tests in `crates/harness/tests/forge_counter_offers.rs`.
