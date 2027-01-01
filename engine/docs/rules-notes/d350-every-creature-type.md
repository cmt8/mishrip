# D-350 — Every creature type

CR effective 2026-11-06. The relevant extracts are
[205.3](205.3-subtypes.md), [611.3](d091-zones.md),
[613.1d, 613.6–8](613-layers.md) and
[205.1 and 702.73a](d119-type-setting.md).

* Apply an effect giving every creature type in layer 4, once the
  object has the creature or kindred type. It retains its other
  subtypes. A later effect setting creature types removes this
  designation, as does losing the last supporting card type.
* This effect does not grant changeling. It takes its place among
  other type changes after characteristic-defining abilities. A
  static effect applying to Elves can depend on it. A later loss
  of abilities in layer 6 cannot undo the earlier type change.
* An ordinary static ability applies continuously while its source
  is present. An all-zones ability can cover controlled creatures,
  creature spells and owned cards away from the battlefield.
  A resolved instruction affects its original set for its duration.

Forge StaticAbilityContinuous and AnimateEffectBase both recognize
AddAllCreatureTypes. The type change applies alongside any animation,
power and toughness setting, or equipment bonus.
