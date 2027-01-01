# D-2702. Mana based on cumulative life gain

- [CR 119.3, 119.5, 119.9, 614.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and the [Accomplished Alchemist ruling of April 16, 2021](https://mtg.wtf/card/stx/314/Accomplished-Alchemist).
  Count the amount of life the controller actually gained this turn,
  including all earlier gains after replacements. Losses and payments
  leave the amount unchanged. It starts at zero each turn.
- CR 106.1, 605.1a, 605.2, 605.3. A tap ability producing this amount
  of one color resolves immediately. Its controller may activate it even
  with no life gained, in which case it produces nothing. Another tap
  ability producing a fixed amount remains a separate option.
- CR 601.2g–h. This total can only increase within payment. Preview
  uses the gains already realized and recomputes the output after each
  activation. Following the existing conservative planner, it does not
  speculate about prospective life gain from mana abilities. Where a
  gain is necessary to afford the spell, that ability can be activated
  first with priority. Calculated amounts that can fall when the
  underlying number rises require separate validation.
