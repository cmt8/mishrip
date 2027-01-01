# D-2806. Count each controlled damage source of a specified color

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [The Red Terror](https://www-.mtg.wtf/card/40k/83/The-Red-Terror).

- CR 105.2 and 120.2b. Match the actual source's color and controller. Include a multicolored spell with the specified color and the watching permanent itself. A source may be a spell, so restricting the search to battlefield permanents would miss some events.
- CR 120.8, 120.9 and 603.2c. Use final damage after prevention. Within a simultaneous batch, group all recipients by source identity. One source dealing damage to several players and permanents triggers once. Two sources each dealing damage at the same time trigger separately. Later damage by the same source is a new event.
- CR 608.2h. A source which has left can still deal damage. Use its last known characteristics and controller for this event, independent of the controller of the ability instructing it to deal damage.
