# D-1489. Add one card to a draw instruction at low hand size

[CR 121.2a–c, 614.5, 616.1g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Edge of Eternities release notes](https://magic.wizards.com/en/news/feature/edge-of-eternities-release-notes).

- Evaluate the controller’s hand as the instruction would happen. Modify the whole nonempty instruction once. Individual draws in a multiple-card instruction are processed after the group replacements.
- A single draw can be subject to both this and other applicable replacements. When several apply, the affected player chooses their order. An applied effect cannot replace the event again, including the resulting draws.
- Draw instructions in sequence have independent histories. A card draw limit still applies to each draw. Different players drawing from the same instruction have separate draw events.
- Preserve exact large draw counts and the compact representation for exponentially many draws.
