# D-1017 — Resolve a named comparison when choosing modes

CR 700.2, 700.2a and 601.2b fix modes during announcement. CR 903.3d
checks control of a commander on the battlefield. Later changes to control
cannot alter the number of modes chosen. With multiple modes their targets
are announced in order, independently for each occurrence of the word
target (CR 601.2c, 115.3). A single X can set the effects of both modes
or the number of optional targets of one mode (CR 107.3, 608.2c).

Forge allows the maximum number of modes to be a named SVar holding the
same comparison as an inline maximum. Resolve a single reference when the
definition starts with Count$Compare. Apply all existing validation of the
comparison, both branches and the lower bound. Reject indirect chains,
cycles and other quantities.
