# D-485. As this enters, choose between two named options

[CR 607.2f, 614.1c, 614.12, 603.2d, 613.1f, 707.2 and 400.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
govern the choice and the resulting abilities. Apply the mandatory
replacement during entry under the incoming controller. The choice is
public and belongs to that permanent. An existing copy effect does not
copy the original choice. A new copy entering with the same text makes
its own choice. Changing control later does not repeat the choice.
Reentry creates a new object.

Only the printed pair's linked abilities can consult the chosen word.
Grant the corresponding ability in layer 6 using the existing static
ability path. An additional trigger from such a grant must really be
present at the time of the event. Never create an extra stack object for
an as-enters choice. Do not interpret Forge's dummy actions as effects,
or promote generic choices on resolution to as-enters choices.

In the pinned Forge source, AbilityUtils.applyAbilityTextChangeEffects
and applyDescriptionTextChangeEffects preserve text with LockInText.
Here the labels are literal choice words. Accept that marker only with
the value True on the choice or its linked self-grant.
