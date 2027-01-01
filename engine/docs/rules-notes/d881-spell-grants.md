# D-881 Abilities granted to a spell when cast

See [CR 113.7a, 205.3m, 400.7a,e, 601.2, 603.2–3,
603.6c, 603.10, 608.2, 611.2a,c, 613.1f and 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[cast origins](d386-caster-zone.md), [suspend](d210-suspend.md)
and [layers](613-layers.md).

- A trigger can watch for spells cast by its controller with both
  a particular creature type and an origin. A creature spell must
  have the creature card type as well. The test is independent of
  which permission enabled the cast. Merely moving a permanent to
  the battlefield or copying a spell does not count.
- A cast trigger goes onto the stack over the spell. On resolution
  grant the ability only if the same spell is still on the stack.
  Other instructions still happen even if the spell has left.
  Leaving play does not cancel a trigger already on the stack.
- The layer-six effect follows that spell to the permanent it
  becomes with its original timestamp, including when control
  changes. It is not copiable. Keep a stated turn duration, or
  end the effect when that permanent leaves.
- A granted death trigger uses the affected permanent's last
  controller and abilities immediately before the move. When the
  trigger resolves it can exile only the exact graveyard object
  the permanent became. Give players priority to respond.
