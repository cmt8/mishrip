# D-648. A spell matches a number chosen as a permanent enters

See [entry choices](614.12a-607.2d-chosen-type-color.md) and
[CR 107.1, 107.3, 202.3e, 208.3, 601.2i, 603.2, 607.2d and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

The entering controller chooses one integer in the printed inclusive
range. Keep this public choice on that particular permanent. Zero
is a valid number when the lower bound is zero. Never infer a value
for an unmade, secret, random or unbounded choice.

Test the opponent's spell at the casting event, using its actual face,
the value of X announced on the stack, and the power and toughness
it has there. A spell with neither characteristic does not have a
power or toughness of zero. Count a match only once even if several
values agree. Copying a spell directly on the stack does not cast it.
The triggering player is the caster. Countering the spell or removing
the observing permanent later cannot undo the trigger.
