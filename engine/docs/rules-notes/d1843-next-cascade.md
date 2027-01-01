# D-1843 Give the mana recipient’s next spell cascade

CR 605.1a, 106.3 and 608.2d. A targeted mana-producing ability uses the
stack. The targeted player chooses the color and receives both the mana
and the grant. Removing the source later does not undo the instruction.

CR 601.2a, 601.2i, 611.2c, 613.1f and [702.85](d171-cascade.md).
The next spell cast by that recipient gains a separate cascade trigger
for each grant. Apply them in the layer view of the actual spell,
including previews. An earlier cast by someone else does not consume
these grants. A zero-mana spell does. Applying the grants does not
require using the mana from the ability. Consume them before any cast
from cascade can recur. Any unused instructions expire at cleanup.

The player view and clients show the pending count without revealing
cards. The pending payment state retains its earlier serialized field
and record shape. The new grant requires a single player target for
both instructions, a stack-wide caster filter and a matching expiry.
