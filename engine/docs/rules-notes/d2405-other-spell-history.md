# D-2405 — Counting other spells cast this turn

[CR 400.7, 601.2i, 608.2h–i, 707.10, 707.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Outlaws of Thunder Junction notes on Lock and Load and Thunder Salvo](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes)
and [Strixhaven notes on Show of Confidence](https://magic.wizards.com/en/news/feature/strixhaven-school-mages-and-commander-2021-edition-release-notes-2021-04-16).

- Measure cast history when that instruction resolves. Spells cast
  in response, spells still on the stack, spells that resolved and
  spells that were countered all qualify. Filter by original caster
  and characteristics captured as the spell became cast.
- Exclude exactly the source spell's cast. A second spell with the
  same name qualifies, including a new cast of the same physical card.
  Keep the original spell's identity for its own cast trigger.
- A spell copy placed directly on the stack contributes no cast.
  When it resolves, it can count the original spell. A copy of a
  card that was actually cast has its own cast event to exclude.
