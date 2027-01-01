# D-548 — Inline battlefield counts

Rules effective November 6, 2026. See
[resolution](608-resolution.md) and
[Forge numeric expressions](../forge/script-format.md).

* CR 608.2c, 608.2h. Evaluate a count at the instruction that
  uses it. Earlier instructions can change which permanents
  qualify. A trigger on casting a permanent spell counts at
  resolution on the battlefield, excluding the spell on the stack.
* CR 109.2, 613.1. Apply the complete selector to permanents
  as they currently exist, including changes of control and color.

Forge AbilityUtils.calculateAmount treats an expression containing
a dollar sign as a literal expression rather than an SVar name.
The same Count expression parser handles either spelling.
