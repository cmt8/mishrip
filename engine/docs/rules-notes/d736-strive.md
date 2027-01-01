# D-736 — Strive

[Journey into Nyx release notes](https://magic.wizards.com/en/news/feature/release-notes-2014-04-23)
and [CR 115.3, 118.9d, 601.2b–h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

Strive is an ability word introducing a cost increase. Choose any
number of distinct targets, including none. Only targets beyond
the first add to the cost. Forge's CardFactoryUtil builds a
RaiseCost effect and CostAdjustment counts these targets.

Start from the base or alternative cost. Add one full unit for
each extra target before applying reductions, including when the
base spell is cast without paying its mana cost. Keep the printed
mana value unchanged. The target choice must permit legal payment,
including colored requirements and life charged for each target.
Lock in this price before mana abilities can remove targets.

Spell copies preserve the target count and require no new payment.
An illegal target at resolution does not cause any refund. See
[variable targets](d192-variable-targets.md) and the existing
target life pricing for the projection of one choice at a time.
