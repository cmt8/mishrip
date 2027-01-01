# D-2203 — Dice for mana spent on an activation

Use [CR 106.3–6, 601.2h–i, 602.2b, 603.2c, 706.1–6 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[mana sources](d509-mana-sources.md), [dice](d181-roll-dice.md)
and the [Fallout release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-fallout-release-notes).

* Count individual units of mana spent to activate this ability from
  sources with the indicated type. Count several units from one source,
  including a source sacrificed when producing mana. Do not count mana
  still in the pool or mana used on other costs.
* Keep the count with the paid activation, even if the source leaves.
  An activated ability copy was never activated and has no mana
  payment. A copied triggered ability can still refer to the same
  triggering event.
* Roll the base dice and additional dice as one event. The roll by
  itself has no effect beyond the normal replacements and triggers.
  Each qualifying die triggers separately, even when several are rolled
  at once. Use that particular die's modified result in its branch.
  Without a restriction on sides, all numbered dice qualify.
* Forge's TotalManaSpent in AbilityUtils counts the paying mana of
  the root ability by source. RollDiceEffect defaults to a d6.
  TriggerRolledDie supplies the die result for Result.
