# D-2493. Count opponents controlling fewer matching permanents

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 102.2–3, 800.4. In a free-for-all each other player still in the game is a potential opponent. Start every seat at zero, including players controlling no matching objects. Count each qualifying opponent once and exclude ties.
- CR 608.2h, 613.1. When the instruction is reached, compare current counts of matching permanents under each player’s control. Use the battlefield as modified by continuous effects. The source itself can count if still present and matching.
- CR 121.2. Multiply the opponent count by the indicated factor before starting the individual draws. Do not recalculate between draws.
- CR 715.2b and 715.4. For a Saga the count for one chapter is independent of the events and counts in earlier chapters. Use the ordinary chapter and final sacrifice rules.

- [Forge DrawEffect](../forge/effects.md#3-draw--3566-cards-3869-lines--draweffect) uses NumCardsDesc only for display. The numerical operand remains NumCards.
