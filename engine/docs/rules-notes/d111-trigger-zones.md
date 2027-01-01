# The zone a triggered ability works from; "if you cast it", "enters untapped" (D-111)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. The tests
in `crates/harness/tests/forge_trigger_zones.rs` are written from this text.

## Where an ability works

> **113.6.** Abilities of an instant or sorcery spell usually function only while that object
> is on the stack. Abilities of all other objects usually function only while that object is
> on the battlefield. The exceptions are as follows:

> **113.6b** An ability that states which zones it functions in functions only from those
> zones.

> **113.6k** A trigger condition that can’t trigger from the battlefield functions in all
> zones it can trigger from. Other trigger conditions of the same triggered ability may
> function in different zones.

Reading: a triggered ability of a permanent card works from the battlefield unless its text
says otherwise (113.6b) or its trigger condition can't trigger there (113.6k: "when you cast
this spell", "when this card is put into a graveyard from anywhere", "when you discard this
card", "when you cycle this card"). A Forge trigger without `TriggerZones$` works from every
zone; which zone the printed card means is decided by the rule above, never assumed — so the
compiler takes the battlefield only for trigger events that can only happen there, and only
for permanent cards.

## "When this enters" — on the battlefield

> **603.6a** Enters-the-battlefield abilities trigger when a permanent enters the
> battlefield. These are written, “When [this object] enters, . . . “ or “Whenever a [type]
> enters, . . .” Each time an event puts one or more permanents onto the battlefield, all
> permanents on the battlefield (including the newcomers) are checked for any
> enters-the-battlefield triggers that match the event.

> **603.10.** Normally, objects that exist immediately after an event are checked to see if
> the event matched any trigger conditions, and continuous effects that exist at that time are
> used to determine what the trigger conditions are and what the objects involved in the
> event look like. …

Reading: "when this enters" triggers from the permanent that has just entered, as it exists
immediately after the event (603.10) — whatever zone it came from. So Forge's
`Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self…` works from the
battlefield (Forge's own `TriggerChangesZone.correctZones` sets the destination zone for a
`Self` filter with no or `Any` origin).

> **110.5b** Permanents enter the battlefield untapped, unflipped, face up, and phased in
> unless a spell or ability says otherwise.

"When this land enters untapped" (`Card.Self+untapped`) is a trigger condition: what the
event did (603.10: the object as it exists immediately after it), judged once as the event
happens. Tapping the land for mana with the ability on the stack changes nothing.

## "When this attacks / blocks / deals damage", "whenever equipped creature attacks"

> **508.1a** The active player chooses which creatures that they control, if any, will
> attack. …

> **509.1a** The defending player chooses which creatures they control, if any, will block. …

> **301.5.** Some artifacts have the subtype “Equipment.” An Equipment can be attached to a
> creature. It can’t legally be attached to anything that isn’t a creature.

> **301.5a** The creature an Equipment is attached to is called the “equipped creature.” The
> Equipment is attached to, or “equips,” that creature.

> **303.4.** Some enchantments have the subtype “Aura.” An Aura enters the battlefield
> attached to an object or player. …

Reading: only creatures attack and block, and they are on the battlefield; an Equipment or
Aura is attached only while it is on the battlefield. "Whenever this creature attacks",
"whenever equipped creature attacks", "whenever enchanted creature becomes blocked", "whenever
this creature deals combat damage" can trigger only from the battlefield: there 113.6 puts
them. (A creature is the only thing that attacks or blocks, so Forge's `Creature.Self` there is
`Card.Self`.) An instant's or sorcery's "whenever this deals damage" is about the spell on the
stack: not this class.

## "If you cast it"

> **603.4.** A triggered ability may read “When/Whenever/At [trigger event], if [condition],
> [effect].” When the trigger event occurs, the ability checks whether the stated condition is
> true. The ability triggers only if it is; otherwise it does nothing. If the ability
> triggers, it checks the stated condition again as it resolves. If the condition isn’t true
> at that time, the ability is removed from the stack and does nothing. …

> **400.7.** An object that moves from one zone to another becomes a new object with no memory
> of, or relation to, its previous existence. This rule has the following exceptions.

> **400.7d** An ability of a permanent can reference information about the spell that became
> that permanent as it resolved, including what costs were paid to cast that spell or what
> mana was spent to pay those costs.

> **601.2.** To cast a spell is to take it from where it is (usually the hand), put it on the
> stack, and pay its costs, so that it will eventually resolve and have its effect. …

> **601.2a** To propose the casting of a spell, a player first moves that card (or that copy
> of a card) from where it is to the stack. It becomes the topmost object on the stack. It has
> all the characteristics of the card (or the copy of a card) associated with it, and that
> player becomes its controller. …

> **608.3a** If the object that’s resolving has no targets, it becomes a permanent and enters
> the battlefield under the control of the spell’s controller.

> **608.3f** If the object that’s resolving is a copy of a permanent spell, it will become a
> token permanent as it is put onto the battlefield in any of the steps above. …

> **707.10.** To copy a spell, activated ability, or triggered ability means to put a copy of
> it onto the stack; a copy of a spell isn’t cast and a copy of an activated ability isn’t
> activated. …

> **603.3a** A triggered ability is controlled by the player who controlled its source at the
> time it triggered, unless it’s a delayed triggered ability. …

Reading:
- A permanent "was cast" when it is the permanent a cast spell became as it resolved (400.7d);
  the player who cast it is the player who moved the card to the stack (601.2a), and the zone
  it was cast from is where the card was then. A permanent that entered any other way — put
  onto the battlefield by an effect, returned from exile ("blinked"), a token, a resolved copy
  of a permanent spell (608.3f, 707.10) — was not cast.
- "If you cast it": "you" is the ability's controller (603.3a), the permanent's controller as
  it triggered. It is an intervening "if" (603.4), but what it asks is a fact about how this
  object came to be (400.7d), fixed as long as it is this object: as the ability resolves the
  answer is the one it had as it triggered, also if the permanent has left the battlefield
  meanwhile (its last known information, 113.7a, says the same). Judging it once, as the
  ability triggers, is judging it twice.
- "If you cast it from your hand": cast by the ability's controller from that player's hand.
  "If you didn't cast it from your hand" is its negation (a permanent that wasn't cast at all
  didn't come from a cast from the hand either).
- "If it isn't a token" (111.1) is likewise fixed for the object.
