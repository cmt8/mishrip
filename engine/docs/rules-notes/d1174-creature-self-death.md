# D-1174 Treat a creature’s own printed death trigger as a self reference

[CR 700.4, 700.7, 603.6c, 603.10a and 704.5d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) (2026-11-06). The phrase “this creature” identifies one object even if its type changes. When a token goes from the battlefield to a graveyard, its own ability can trigger using its last controller. The trigger survives the token ceasing to exist. An exile does not qualify.

Require the single `Creature.Self` filter, a battlefield-to-graveyard trigger on a creature, and matching self-reference in both rules text and trigger description. Other qualifiers must be recognized independently. The token uses an ordinary counter instruction. Its recipients are selected at resolution by subtype and controller. See `forge_token_death`.
