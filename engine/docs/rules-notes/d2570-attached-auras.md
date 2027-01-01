# D-2570. Protection exceptions for attached Auras

[CR 303.4, 613.1, 702.16, 704.5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
A protection grant can spare one Aura or all Auras from the
state-based action that would otherwise remove them. The exception
belongs to that one grant. Another independent instance of the same
protection can still dislodge an Aura. Damage, blocking, targeting,
Equipment and attempts to attach a new Aura all obey the ordinary
protection rules.

Use the same layer-six protection keywords and the existing
intersection of permitted attachment IDs. For a grant sparing all
Auras, consider all Auras on this host in the current layer walk,
regardless of controller. CR 702.16p is a separate, fixed snapshot
for cards specifying objects already attached when protection began.

A grant tied to colors of permanents its source's controller controls
uses current battlefield colors from layer five and the Aura's current
controller. It exempts only its own source. A single quality can be
shared with a second protection grant. It has to satisfy both grants
to stay attached.
