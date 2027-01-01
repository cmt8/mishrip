# D-1091 — Searching by the current colors of permanents

[CR 105.2, 202.2, 205.4, 608.2c–d, 701.23, 701.24, 701.54](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [D-475](d475-ring.md).

- Evaluate the battlefield filter at the search instruction. A
  creature just designated as a Ring-bearer is legendary now.
  The former bearer may no longer be legendary.
- Compare the current colors of each qualifying permanent against
  the colors of the card in the library. Any shared color suffices.
  Colorless objects share no color, even with each other. Mana
  production and Commander color identity do not supply colors.
- A quality-restricted search may find nothing. Search and shuffle
  even without a qualifying permanent. Reveal only the card found.
  The library contents stay private under the ordinary search rules.
