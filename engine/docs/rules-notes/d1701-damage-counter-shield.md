# D-1701. Counter placement after an attempted prevention

See [CR 120.4, 608.2b, 611.2a, 615.5, 615.12 and
616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and [the 2025-06-06 card ruling](https://mtg.wtf/card/fic/19/Gatta-and-Luzzu).

- The entering permanent's triggered ability targets a creature its
  controller controls. If legal on resolution, the effect covers that
  object for the rest of the turn regardless of the source's survival.
- Prevent damage and add counters immediately afterward, before state-based
  actions. A reference to the damage amount applies even to unpreventable
  damage. A reference to damage actually prevented would behave differently.
- The reviewed script's plain prevention flag omits the mandatory follow-up
  on unpreventable damage. Correct it to an unconditional additional action
  only for the pinned source and card wording (D-250).
