# A choice made as a spell or ability resolves: "create a Food token or a Treasure token" (D-113)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_choose_one.rs`.

> **608.2c** The controller of the spell or ability follows its instructions in the order
> written. …

> **608.2d** If an effect of a spell or ability offers any choices other than choices already
> made as part of casting the spell, activating the ability, or otherwise putting the spell or
> ability on the stack, the player announces these while applying the effect. The player
> can’t choose an option that’s illegal or impossible, with the exception that having a
> library with no cards in it doesn’t make drawing a card an impossible action (see rule
> 121.3). …

> **700.2.** A spell or ability is modal if it has two or more options in a bulleted list
> preceded by instructions for a player to choose a number of those options, such as “Choose
> one —.” Each of those options is a mode. …

> **700.2a** The controller of a modal spell or activated ability chooses the mode(s) as part
> of casting that spell or activating that ability. …

> **101.4.** If multiple players would make choices and/or take actions at the same time, the
> active player (the player whose turn it is) makes any choices required, then the next player
> in turn order (usually the player seated to the active player’s left) makes any choices
> required, followed by the remaining nonactive players in turn order. Then the actions happen
> simultaneously. …

Reading:
- "Create a Food token or a Treasure token", "destroy all enchantments or all nonwhite
  enchantments", "this creature gets +1/-1 or -1/+1": no bulleted list, so not modal (700.2) —
  the choice is one the effect offers, announced as it is applied (608.2d), not as the spell
  is cast or the ability put on the stack. So no option has a target of its own: targets are
  chosen as it is put on the stack (601.2c), before anyone knows which option will happen.
- Announced: the choice is made openly — every player learns it.
- "The player can't choose an option that's illegal or impossible": an option that could be
  impossible (sacrificing with nothing to sacrifice, discarding from an empty hand, a payment)
  needs to be judged as it is offered; not built — such cards stay blocked.
- When several players each choose ("each opponent chooses …"), 101.4 has them choose in APNAP
  order and then the actions happen at once: not built (blocked).
