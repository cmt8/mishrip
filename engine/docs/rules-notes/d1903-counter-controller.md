# D-1903. The controller of a creature receiving counters

[CR 122.6, 603.2c, 603.3a, 608.2h, 704.5f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt). The card's two alternatives refer to a single permanent.

* Placing several counters of the specified kind on one creature in a single event triggers once. Placing them on two creatures can trigger twice. Counter placement includes a creature entering with the counters.
* Compare the creature's controller to the ability controller when applying the instruction. Keep the original battlefield object. A later control change before resolution matters. If it left the battlefield, use the last controller it had there.
* Read that comparison once. Draw only on the matching branch. Otherwise the controller of the creature loses life. Neither player is targeted. Losing the ability's source does not remove a trigger that is already on the stack.
