# D-1845 Optional top-card reveal after scrying on attack

CR 508.4, 603.2 and 608.2c. A single attack declaration starts the instruction sequence. Scrying is private. Decide whether to reveal before checking the top card for creature type. A revealed creature must enter if possible. Choose whom or what it attacks under the ordinary attacking-entry rules. The entrant was never declared as an attacker.

CR 611.2 and 614.6. A revealed noncreature and a creature prevented from entering stay on top. End the reveal and remember only the object that actually entered. Each following grant checks the controller's current permanents once, including the new attacker. The grants expire at the start of that player's next turn.

The importer checks the fixed scry, one public card, mandatory creature selection, tapped attacking destination, individual subtype checks, grant durations and cleanup together. It rejects missing bindings, different quantities, arbitrary grant shapes and cycles.

`forge_scry_attacking` covers the private/optional boundary, save and resume, defender changes, independent post-entry conditions, duration, decline, failed entry, noncreatures and malformed scripts.
