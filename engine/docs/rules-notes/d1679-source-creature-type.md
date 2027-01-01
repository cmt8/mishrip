# D-1679. Count creatures sharing a type with the source

Checked 2026-12-28 against the [2026-11-06 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), CR 118.12, 205.3m, 603.6a, 608.2h and 702.73a. See [D-380](d380-triggering-creature-types.md).

- A trigger on this permanent entering or attacking has the source itself as its one subject. In that case a comparison with the source can use the same live or last known characteristics. Exclude that object for “other” even if it matches several types.
- The count uses the other creatures controlled by the resolving ability's controller when the instruction is applied. A creature sharing more than one type counts once.
- Choosing the optional draw commits the player to the following instruction even if there are zero matching creatures. Declining it skips both instructions.
