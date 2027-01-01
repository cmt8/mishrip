# D-2211 — Recognize a matching spell-controller reference

See [CR 112.2, 115.1, 608.2h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [damage to the controller of a targeting spell](d2201-targeting-spells.md).

* The object that triggered this ability is the targeting spell.
  The recipient of the damage is that spell's controller, who
  need not control the permanent dealing the damage.
* If the generated rules already use the same explicit reference
  to the spell's controller, that reference is accounted for.
  Keep checking other unmatched references. A damage instruction
  naming the trigger controller alone is insufficient.
