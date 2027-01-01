# D-2124 — A chapter’s grouped animation and a subtype escape grant

* CR 603.3d and 608.2b assign up to one legal target per opponent,
  remembering the relevant player for rechecking the target. Check that
  it is still a noncreature artifact. A zero-target trigger can resolve.
* CR 205.1b preserves other types and subtypes when an object becomes a
  specified kind of artifact creature, except that the new creature
  types replace all old creature types. This matters on a noncreature
  kindred artifact. CR 613.1d, 613.1f and 613.4b apply the type, ability
  and base power and toughness changes to the same set.
* CR 611.2b–c and 702.26f apply that set only while the trigger controller
  controls the source. The duration cannot start if that condition fails
  on resolution. Regaining control cannot restart an expired duration.
* CR 109.2, 205.3 and 308.2 include noncreature permanents with the
  specified creature type in destruction of all such permanents. Destroy
  first, then exile the Saga and follow the new object in exile. Under
  CR 110.2a, 400.7j, 608.2c and 712.11a the final chapter's controller
  returns it with the back face up, even if someone else owns it.
  The original Saga is absent at the next check under CR 704.5.
* CR 702.138a and 601.2b,f–h permit an eligible card in the controller’s
  graveyard to use its own mana cost and exile other cards. The subtype
  restriction does not apply to the payment. A land can grant the ability
  without becoming castable itself.
* The source leaves the original creature types and the granted haste
  indefinitely, narrows destruction to creatures and omits control on the
  return. The cached Forge AnimateEffectBase and TokenEffectBase require
  explicit removal and duration fields. Apply all four field changes as
  one [D-250](d250-reviewed-imports.md) correction, checking the entire
  source, both face texts and each unique original field.
