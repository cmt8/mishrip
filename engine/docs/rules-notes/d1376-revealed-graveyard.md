# D-1376 — Count revealed cards reaching the graveyard

[CR 608.2c, 608.2h, 609.3, 614.6 and 701.20](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Reveal as many of the specified number as are available. The controller
chooses any number of the eligible cards, including none, for their hand.
Put the rest into their graveyard. No draw or mill instruction occurs.
Measure the graveyard result after replacement effects before creating
the tokens. Cards already there and cards exiled instead do not count.

Forge's Dig can remember its whole revealed group. Keep both sets of moves
in the same resolution-local note for a following graveyard count. Restrict
this importer to a public reveal from your library into hand and graveyard
with a single token reward and final cleanup. Other Dig chains retain
their existing first-destination semantics for RememberChanged.
