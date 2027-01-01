# D-1379 — Additional death triggers on a bearer and its controller’s emblems

[CR 603.2c–d, 603.10a](603-triggered-abilities.md) and
[CR 114.2–4, 301.5f, 509.1c, 700.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

The Equipment grants its bearer a static ability. “You” refers to the
bearer's controller, including when the Equipment has a different controller.
This multiplier can apply to abilities of the actual bearer or of emblems
that player owns in the command zone. It does not apply to a different
permanent, to the Equipment's own triggers or to a delayed trigger created
earlier. A creature must have moved from the battlefield to a graveyard.
For one group trigger, count the multiplier once if any qualifying creature
died in the group. Multiple multipliers add independently.

For a trigger that looks back, check the static ability and controller before
the entire event. This includes an Equipment leaving simultaneously with
the dying creature while its bearer remains. Retain the existing immutable
layered view for this batch. The ordinary after-event view still supplies
entry triggers.

The additional combat requirement on an attacking bearer asks for at least
one legal blocker if possible. Use the existing maximum-requirements
declaration solver. It does not force every blocker to block this attacker.
