# D-235 — Plot

Rules effective November 6, 2026. [CR 702.170a–f and 116](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[priority](117-priority-101.4-apnap.md),
[alternative costs](118.9-alternative-costs.md),
[casting restrictions](d109-cast-and-activation-rules.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_plot.rs`.

- CR 702.170a,b,e, 116, 117.3c. During a main phase of the player's
  turn, with priority and the stack empty, that player may plot from
  hand. Exile the card face up, pay the plot cost and mark the card
  plotted. No spell or ability goes on the stack. The action does not
  choose spell targets or require permission to cast. The player gets
  priority again after state checks and triggered abilities.
- CR 702.170d, 400.7. Only that object in exile is plotted. On a later
  turn its owner may cast it without paying its mana cost, again only at
  sorcery timing, even for an instant. This permission does not depend
  on retaining the ability in exile. The spell is cast normally in all
  other respects, including any additional costs or prohibitions. No
  second alternative cost can be chosen. X in the mana cost is zero
  when paid this way (CR 107.3b).
- CR 702.170c,f. Other effects may plot a card or let it be plotted
  outside the hand. These are separate effects from the keyword and
  remain unsupported here.
- CR 603.2, 603.3a. An ability of the exiled card triggered by its
  becoming plotted waits until the special action is complete. Its
  owner controls it and chooses any targets as it goes on the stack.
