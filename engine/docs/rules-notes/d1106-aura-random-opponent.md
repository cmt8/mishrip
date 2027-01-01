# D-1106 — Cast triggers on a player Aura and random reattachment

[CR 303.4j, 400.7, 601.2i, 603.2, 608.2c, 701.3b–c, 702.16, 706](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Use the enchanted player at the spell-cast event. The caster in that event is “that player” when damage is dealt, even if the Aura has moved or left. The ability’s controller rolls and deals damage through the normal damage event. Copies put on the stack without casting do not qualify.

Then choose randomly among the controller’s opponents other than the player the Aura currently enchants. Multiple pending triggers can therefore damage the same caster and move the Aura more than once. This reads “another” relative to the attachment at the time it is changed. The [Adventures in the Forgotten Realms release notes](https://magic.wizards.com/en/news/feature/adventures-forgotten-realms-release-notes-2021-07-09) confirm it stays on a sole opponent, without explicitly covering pending triggers.

The random choice does not target. Protection can prevent the subsequent attachment, in which case the Aura stays where it was. Only a successful move gives the same Aura a new timestamp.

[D-250](d250-reviewed-imports.md) applies to the pinned Maddening Hex input. Its damage link references the Aura’s host instead of the triggering caster. Substitute the event reference only when the entire source and independent Oracle wording match.
