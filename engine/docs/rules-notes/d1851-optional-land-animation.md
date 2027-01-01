# D-1851 Optional animation after a targeted untap

CR 608.2b–d and 609.3. An illegal sole target stops the entire ability. Untap a legal target if possible. Even an already untapped land may become a creature when its controller resolves the instruction.

CR 611.2a and 613. Apply the type, keyword and base power and toughness changes together. Preserve existing land types and end this animation during cleanup. The translator requires a single mandatory untap of the same target and the final, temporary animation.

`forge_optional_land_animation` covers both choices, a saved decision, target departure, duration and unsupported follow-ups. It also checks a separate loyalty ability's optional hand or graveyard entry with a mana value limit determined from the current land count and counters applied as the creature enters.
