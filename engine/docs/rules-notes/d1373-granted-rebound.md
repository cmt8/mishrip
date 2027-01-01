# D-1373 — Rebound granted on the stack

[CR 113.7a, 603.7, 608.2n, 611.2a–c, 611.3, 613.1f, 702.88](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [D-166](d166-rebound.md) and [D-881](d881-spell-grants.md).

- Resolve a cast trigger over the spell that caused it. If that
  spell is still on the stack, grant it rebound. The source can
  leave the battlefield before or after the trigger resolves.
- A static grant instead checks the spell's controller continuously
  and disappears with its source. Both grants change abilities in
  layer six. A copy does not inherit a resolved grant.
- Use the spell's actual departure. Only an appropriate hand cast
  resolving to its owner's graveyard can rebound. A countered or
  fizzled spell cannot. Two grants remain redundant.
- The spell supplies the source and controller for the delayed
  trigger, even when the definition of that trigger came from a
  different card. The ensuing free cast from exile cannot rebound.
