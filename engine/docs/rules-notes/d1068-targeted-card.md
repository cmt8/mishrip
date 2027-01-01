# D-1068 Follow a single card target across instructions in one mode

See [CR 700.2 and 601.2b](d111-modes-and-life.md),
[CR 608.2b–c](608-resolution.md), [D-212](d212-parent-target.md)
and [Forge's defined objects](../forge/script-format.md).

TargetedCard refers to cards targeted in a chain, including later
links. With one permanent target and no later link, its meaning is
unambiguous. Do not ask for a second target. A different mode's
player target cannot become the recipient of the bonus.

Resolve chosen modes in printed order. A land count in a later
mode sees lands returned by the earlier mode. If one target has
become illegal, other legal targets and independent instructions
still resolve.
