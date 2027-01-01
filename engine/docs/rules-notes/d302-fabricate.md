# D-302 — Fabricate

[CR 702.123, effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [enter triggers](603-triggered-abilities.md), [choices during
resolution](608-resolution.md), [counter placements](122-counters.md)
and [creation events](d113-created-tokens.md).
Tests in `crates/harness/tests/forge_fabricate.rs`.

- CR 702.123a–b, 603.6a. Each instance generates its own enters
  trigger, including instances granted to the permanent as it enters.
- CR 608.2d, 702.123a. As that trigger resolves, its controller
  may put the stated number of +1/+1 counters on the source permanent.
  Otherwise that player creates the same number of 1/1 colorless
  Servo artifact creature tokens. No split is available.
- CR 400.7, 608.2b,d. This choice does not target. If the permanent
  is gone, putting counters on it is impossible, so the tokens are
  mandatory. A change of control still allows the original trigger
  controller to choose either action.
- CR 614.1a, 122.6. Resolve only the chosen event through replacement,
  including effects changing the number of counters or tokens.
