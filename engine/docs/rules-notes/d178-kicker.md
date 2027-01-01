# D-178 — Kicker

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [additional costs](d172-optional-costs.md), [copies of spells](707-spell-copies.md)
and [resolution](608-resolution.md).

- CR 702.33a–d, 601.2b, 601.2f–h. Kicker is an optional additional
  cost. A spell becomes kicked when the choice to pay is announced.
  Its mana value is unaffected. Two independent kicker costs and
  multikicker involve separate decisions.
- CR 702.33e–g, 607. Kicker checks are linked to the kicker ability
  on that object. A target required only by a kicked instruction
  must be chosen only for a kicked spell.
- CR 400.7, 400.7d, 603.6a, 614.12. The permanent a spell becomes
  can use casting decisions both as it enters and in its enters
  triggers. Once it leaves, the next object does not inherit them.
- CR 111.13, 707.2, 707.10, 707.10f. A spell copy has the same decisions,
  including kicker. A copy of a permanent spell becomes a token on
  resolution. Copying a permanent already on the battlefield does
  not copy the original spell's kicker choice.
- CR 603.4, 608.2b–c. Kicker is a fact about the spell. A triggered
  ability that refers to it is independent of the permanent lasting
  until resolution. Recheck target legality before applying any
  conditional effects.

Forge uses Kicker with a cost, a self test on the enters event, a
Count expression selecting two integer amounts, or a Kicked condition
on an instruction. See `crates/harness/tests/forge_kicker.rs`.
