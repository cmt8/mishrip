# D-644. Repeatable modes with a pawprint budget

See [CR 601.2b–c and 700.2d,i](601-casting-602-activating-605-mana.md)
and [repeatable modes](d484-repeat-modes.md).

Announce the entire combination before choosing its targets. Each
occurrence consumes the printed number of pawprints for that mode.
The total can be any amount from zero through the specified limit.
This is not an additional mana cost. Ignore no pawprint values and
offer no invalid or over-budget combinations. A choice of no modes
still results in casting and resolving a spell.

Use printed order, grouping repeated instances together. Each has
independent targets, even when the same target is legal for all of
them. Choices that are not targets are made as each instruction
resolves. Recalculate amounts at that point, including changes made
by earlier instances. A copy retains the original selection.

This implementation handles plain sorceries and instants with a
fixed allowance of up to five pawprints and two through five modes.
Both the allowance and each positive printed weight are required.
Variable allowances, other costs per mode, restrictions on repetitions
and mode counts altered during casting are separate mechanisms.
