# D-292 — Optional targets before another instruction

Rules effective November 6, 2026. See [CR 115.3 and 608.2b](d113-several-targets.md),
[CR 601.2c–d and 602.2b](601-casting-602-activating-605-mana.md),
[dividing an amount](d174-division.md), [copying choices](707-copies.md)
and [checking other targets](d280-targeting.md).

* Each instance of the word “target” defines its own set. Stop
  picking for an optional set without suppressing later sets.
  Different sets can have the same target. Within one set each
  choice must be distinct.
* Keep each chosen target linked to its own instruction. No object
  or player is targeted by a skipped slot. Only actual targets
  count for triggers, divisions, copies and resolution legality.
* A copy keeps both the chosen counts and the division among
  recipients. Changing targets does not reopen skipped slots.
  Resolve normally if no target was chosen or at least one of the
  chosen targets is legal. Otherwise the entire spell or ability
  fails to resolve. A missing target never absorbs a different
  instruction's target.
