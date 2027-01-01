# D-276 — When a particular permanent dies this turn

Effective 2026-11-06. See [CR 603.2d, 603.7a–e, 603.10a](603-triggered-abilities.md),
[700.4](d255-dies-this-turn.md), [400.7 and 603.6c](d160-persist-undying.md),
[608.2b,h](608-resolution.md), [704](704-sba.md) and
[trigger doublers](614-doublers-603.2d-additional-triggers.md).

* Check the target when the spell or ability resolves. Create the
  delayed ability at its instruction. State-based actions wait until
  resolution is over. A creature just dealt lethal damage can still
  be the subject even though it is about to die.
* Remember the affected object by its battlefield ID. Look back at
  the actual move to the graveyard, after replacements. A return to
  hand, exile, or death of the card after it reenters doesn't qualify.
  Another occurrence involving the same battlefield object is
  impossible. Discard any remaining “this turn” ability at cleanup.
* The creator determines the trigger's source and controller.
  The dying permanent's last controller may differ. A trigger that
  needs the resulting card follows only that new graveyard object.
  If it leaves before resolution, a later visit to the graveyard
  doesn't restore the link. A token that died still triggers the
  ability but cannot return to the battlefield.
* A delayed ability is not a triggered ability the source has.
  Ordinary permanent trigger doublers therefore don't apply.

[Forge DelayedTrigger](../forge/effects.md) records the object that
a subsequent change of zone will test. Restrict this translation
to one remembered battlefield target and a death during this turn.
