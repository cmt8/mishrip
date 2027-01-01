# D-422 — Gaining other objects' activated abilities

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [layers](613-layers.md), [activation limits](d119-activation-limit.md),
[ability zones](702.29-cycling-113.6-ability-zones.md),
[activation](601-casting-602-activating-605-mana.md) and
[mana abilities](605-mana-abilities-costs-and-yields.md).

* CR 113.2c, 113.6, 113.7a and 201.5b. Gaining all activated
  abilities includes mana abilities and abilities that can only be
  used in particular zones. Each ability keeps its timing rules,
  costs and restrictions. References to the source now refer to
  the recipient. Losing the grant does not affect an activation
  already on the stack. Static and triggered abilities are excluded.
* CR 305.6, 605.1a and 903.4. A land with a basic land type also
  has that type's mana ability. It can be gained without giving
  the recipient a land type. The mana symbols are separate from
  the recipient's printed text for color identity.
* CR 602.5a–d. An activation restriction on one gained ability
  does not consume the allowance of identical abilities supplied
  by other objects. Tapping the recipient requires an untapped
  object that can pay the tap cost, including the usual rules
  about when a creature came under its controller's control.
* CR 613.1f, 613.8a–c. Apply the grant once in layer 6. A donor's
  gaining or losing activated abilities in that layer can change
  what the effect gives the recipient. Check that dependency as
  well as changes to the effect's existence and its recipients.
  Reevaluate after applying each effect and use timestamps for
  dependency loops.
* CR 400.7, 607.5. Use the current supplying object. Returning
  after a zone change creates a new object. A lone acquired
  ability cannot borrow an unrelated linked choice from another
  object.

Forge StaticAbilityContinuous.java reads GainsAbilitiesOf from the
battlefield by default and uses GainsAbilitiesOfZones to specify
another zone. It checks the original activated abilities, filters
with GainsValidAbilities and rebinds each to the affected object.
