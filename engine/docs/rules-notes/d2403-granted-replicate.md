# D-2403 — Separate payments for each granted instance of replicate

[CR 107.3, 118.5–6, 118.8, 601.2a–b,f–i, 611.3, 702.56a–b, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [printed replicate](d1477-replicate.md).

- Read grants on the actual spell during announcement. Creature
  types there can differ from those of the card in its former zone.
  A spell can have printed replicate and multiple granted instances.
  Each instance has an independent payment count.
- When the grant sets its price to the spell's mana cost, use the
  chosen face's cost and the same announced X for every payment.
  A spell cast without paying its mana cost still has that mana cost.
  No mana cost gives an unpayable price. A cost of zero still takes
  an explicit decision. Add the payments before reducing the total.
- At the end of casting, each instance still on the spell that was
  paid at least once produces its own trigger carrying its own count.
  A permanent sacrificed while paying can stop granting its ability,
  even though the cost was already fixed. A different grant cannot
  use its count. Losing the grant after casting leaves the trigger.
- Copying the trigger retains that count. Copies of the spell retain
  the casting choices, never trigger replicate by being copied and
  can each have their targets changed. A permanent spell copy that
  resolves becomes a token.

## Engine scope

The number prompt identifies the granting permanent as context for
the caster. The engine represents a zero-cost choice with the full
unsigned 32-bit range and a single count, even at the maximum. As
with other large effects, resolving a large number of copies requires
time and space per copy. Both testing agents sample up to three
copies on this unbounded prompt. The engine imposes no agent limit.
The compiler accepts a single named creature type and an unconditional
battlefield grant at the spell's own mana cost. It leaves other price
sources and more complex scopes unsupported.
