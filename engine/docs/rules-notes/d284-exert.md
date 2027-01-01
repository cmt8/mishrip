# D-284 — Exerting a creature as an optional attack cost

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [attack costs](508.1g-j-509.1d-f-costs-to-attack.md),
[declared attackers](d128-attackers.md) and
[phasing and the next untap](d134-untap.md).
Tests in `crates/harness/tests/forge_exert.rs`.

- CR 701.43a–c. Exert a permanent only on the battlefield. It need
  not be tapped, and it can be exerted more than once. Each such
  choice prevents untapping during the next untap step of the
  **player who exerted it**. Repeating this before the step still
  affects only that step.
- CR 502.3, 614.10, 702.26f, 400.7. A skipped step cannot consume the
  restriction. In an actual step the duration expires even when the
  object is phased out, already untapped, or under someone else's
  control. Another effect offering an untap in that very step cannot
  override the prohibition. Moving out and back creates a new object.
- CR 701.43d, 508.1f–k, 508.4. Offer the optional cost for the
  creatures actually chosen after tapping attackers and before paying
  the total cost. Vigilance doesn't prevent exertion. Never offer it
  for creatures entering combat already attacking.
- CR 607.2h, 603.2–3. Associate each optional cost with its own
  triggered ability. An ordinary ability watching exertion triggers
  independently. Choose targets when those triggers go on the stack,
  after the declaration, with the usual APNAP and ordering choices.
  A printed restriction on exerting again this turn checks all
  previous exertions of the same object, independently of control.
