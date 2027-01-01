# D-1188 Outlaw and non-outlaw filters

See [CR 205.3, 608.2b, 700.12, 700.12a, 702.41 and 702.73](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Forge card properties](../forge/script-format.md).

- An object qualifies if it has at least one of the Assassin, Mercenary, Pirate, Rogue and Warlock types. A single object with several of those types counts once. The term itself is not a creature type.
- Apply the other parts of the selector independently. A kindred noncreature permanent with one of those subtypes counts as an outlaw you control. A restriction to outlaw creatures also requires the creature card type. In a graveyard, inspect the card in that zone.
- Use current characteristics, including changeling and granted types. At resolution, recheck a target that was required to be a non-outlaw creature. An acquired qualifying type can make it illegal.
- Affinity for outlaws counts matching permanents the caster controls when determining total cost. The parser declines additional subtype requirements it cannot represent as an intersection.
- The escape cost of a newly supported graveyard card lacks a second black mana symbol in the pinned script. Check the complete source and independent wording before correcting the field at import. Pay the result as a normal escape cost (CR 118.9, 702.138a).
