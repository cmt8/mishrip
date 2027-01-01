# D-1668. Targeting creatures with equal toughness

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 115.3, 115.7a–e, 601.2c, 608.2b and the [Fallout release notes, p. 46](https://media.wizards.com/2024/downloads/PIP_Release_Notes/EN_MTGPIP_Release%20Notes_20240108.pdf#page=46).

- The caster may choose zero or more distinct creatures. The first choice restricts further choices to the same current toughness. The stack keeps the actual choices, not a fixed toughness number.
- When choosing new targets for a copy, the count stays fixed. Inspect the possible final group. A player may leave illegal targets unchanged. A changed target must be legal and must still permit completion of the remaining legal choices. A one-slot redirection keeps all other choices fixed.
- On resolution, first determine which creatures are individually legal. If their current toughness values disagree, the spell fails to resolve. One surviving legal target meets the condition even if its toughness has changed. No original targets is different from losing all of them.
