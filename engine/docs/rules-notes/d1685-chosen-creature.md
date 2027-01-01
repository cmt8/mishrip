# D-1685. A chosen creature and a departure trigger

Checked 2026-12-28 against [the 2026-11-06 rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) CR 101.3, 113.7a, 400.7, 603.6c, 603.10a, 607.2d, 607.5, 608.2d, 611.2c, 701.27, 800.4a and [release notes](https://magic.wizards.com/en/news/feature/final-fantasy-release-notes). The [2025-06-06 card ruling](https://magery.com/mtg/fin/zenos-yae-galvus-shinryu-transcendent-rival-384) addresses the empty choice.

- Choosing a creature an opponent controls during resolution is mandatory when possible. It does not target. Without an eligible creature, skip only that choice. The modifier still affects all creatures other than the source.
- Record the choice on the source permanent for the linked ability. The modifier from this resolution excludes only the source and this resolution's choice. Lock its affected set in at resolution. Each copy of the ability can make its own choice.
- A linked departure trigger tracks the chosen object through controller and type changes. Leaving and returning creates a new object. Detect departure from the pre-event state even if both permanents leave together or the chosen permanent leaves with its owner.
- A transform instruction can only affect the original, still-present permanent, and only if it hasn't already transformed since the ability triggered.
