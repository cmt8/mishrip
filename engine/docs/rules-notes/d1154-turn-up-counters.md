# D-1154 Applying counters while turning a permanent face up

See [CR 708.8 and 708.11](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[face-down spells](d203-face-down.md) and [turn-up triggers](d205-turn-up-triggers.md).

* CR 614.1e, 708.11. Use the abilities the permanent would have
  face up, including effects that remove abilities. Apply those
  replacements as part of turning face up. A face-down instant
  or sorcery that cannot turn up gets no counters.
* CR 708.8. Keep existing counters and effects. Turning face up
  does not repeat any entry replacement.
* CR 614.16, 702.37b. The ordinary placement replacements can
  affect counters put there by this effect. A megamorph counter
  requires actual payment of that special action cost.
* CR 603.10, 704.4. Finish the placement before detecting
  turn-up triggers. A 0/0 can survive turning face up without
  an intervening toughness check.

Accept an unconditional self replacement putting +1/+1 counters
on this permanent, with a fixed amount or a simple battlefield
count. See `forge_turn_up_counters.rs`.
