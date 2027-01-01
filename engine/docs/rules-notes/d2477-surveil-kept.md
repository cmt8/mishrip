# D-2477. A surveil result counts the cards put back on top

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the [Starving Revenant release notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes).

- CR 701.25a–c. The controller chooses the graveyard group and orders the remainder on top. Capture the size of that remainder in the actual surveil plan, including additional looked-at cards and short libraries. A card redirected on its way to the graveyard does not enter the top group.
- CR 608.2c, 608.2f, 121.2, 119.3, 614.6. Finish the surveil and its zone changes before the continuation. Draw once for each card kept, then lose life based on the same quantity. Replacing a draw can change what is drawn without changing the amount of life lost.
- CR 603.4, 704.4. Evaluate a graveyard threshold at each actual draw, after any cards moved during the surveil. Check an intervening condition again on resolution. Each resulting trigger waits for the original ability to finish before going on the stack.
- Bind the result to a single untargeted continuation. The importer requires a self-entry trigger, a positive fixed surveil number and the exact local draw, scaled life loss and cleanup sequence. No remembered identities are exposed or preserved beyond this instruction.
