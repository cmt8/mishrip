# D-177 — Entwine

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [mode selection](d111-modes-and-life.md), [additional payments](d172-optional-costs.md)
and [resolution](608-resolution.md).

- CR 702.42a, 700.2a, 601.2b. Entwine permits choosing all modes by
  announcing an additional cost. The normal mode count is still available.
  Every selected mode must be legal, including its required targets.
- CR 601.2c, 115.3. Targets are chosen after modes. A permanent
  satisfying separate instances of the word target may be chosen for both.
- CR 601.2f–h. Include entwine in the total cost. Make the actual
  payments after announcing targets and activating mana abilities.
- CR 702.42b, 608.2b, 707.10. Resolve selected modes in printed order.
  Check for illegal targets across the entire spell. Copies keep both
  the selected modes and the original decision to pay.

Forge describes this with a Charm ability and an Entwine keyword cost.
Tests in `crates/harness/tests/forge_entwine.rs` cover fixed normal mode
counts, including choosing two of four.
