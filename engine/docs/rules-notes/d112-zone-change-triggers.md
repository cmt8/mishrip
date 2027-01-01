# D-112 — zone-change triggers: "one or more", "only once each turn", several trigger lines, other zones, tokens

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Trigger::ChangesZone` (`one_or_more`), `AbilityDef::Triggered::once_each_turn`,
  `GameState::triggered_this_turn`, `triggers::detect_events`.

## Part 1 — "Whenever one or more …" (one trigger for one event)

### Verbatim text

> 603.2. Whenever a game event or game state matches a triggered ability’s trigger event, that ability automatically triggers. The ability doesn’t do anything at this point.
>
> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.
> Example: A permanent has an ability whose trigger condition reads, “Whenever a land is put into a graveyard from the battlefield, . . . .” If someone casts a spell that destroys all lands, the ability will trigger once for each land put into the graveyard during the spell’s resolution.
>
> 603.2d An ability may state that a triggered ability triggers additional times. In this case, rather than simply determining that such an ability has triggered, determine how many times it should trigger, then that ability triggers that many times. An effect that states that an ability triggers additional times doesn’t invoke itself repeatedly and doesn’t apply to other effects that affect how many times an ability triggers. An effect that states a triggered ability of an object triggers additional times refers only to triggered abilities that object has, not to any delayed or reflexive triggered abilities (see rule 603.7 and rule 603.12) that may be created by abilities the object has.
>
> 603.2g An ability triggers only if its trigger event actually occurs. An event that’s prevented or replaced won’t trigger anything.
>
> 603.6. Trigger events that involve objects changing zones are called “zone-change triggers.” Many abilities with zone-change triggers attempt to do something to that object after it changes zones. During resolution, these abilities look for the object in the zone that it moved to. If the object is unable to be found in the zone it went to, the part of the ability attempting to do something to the object will fail to do anything. The ability could be unable to find the object because the object never entered the specified zone, because it left the zone before the ability resolved, or because it is in a zone that is hidden from a player, such as a library or an opponent’s hand. (This rule applies even if the object leaves the zone and returns again before the ability resolves.) The most common zone-change triggers are enters-the-battlefield triggers and leaves-the-battlefield triggers.
>
> 603.6a Enters-the-battlefield abilities trigger when a permanent enters the battlefield. These are written, “When [this object] enters, . . . “ or “Whenever a [type] enters, . . .” Each time an event puts one or more permanents onto the battlefield, all permanents on the battlefield (including the newcomers) are checked for any enters-the-battlefield triggers that match the event.
>
> 603.6c Leaves-the-battlefield abilities trigger when a permanent moves from the battlefield to another zone, or when a phased-in permanent leaves the game because its owner leaves the game. These are written as, but aren’t limited to, “When [this object] leaves the battlefield, . . .” or “Whenever [something] is put into a graveyard from the battlefield, . . . .” (See also rule 603.10.) An ability that attempts to do something to the card that left the battlefield checks for it only in the first zone that it went to. An ability that triggers when a card is put into a certain zone “from anywhere” is never treated as a leaves-the-battlefield ability, even if an object is put into that zone from the battlefield.
>
> 603.10. Normally, objects that exist immediately after an event are checked to see if the event matched any trigger conditions, and continuous effects that exist at that time are used to determine what the trigger conditions are and what the objects involved in the event look like. However, some triggered abilities are exceptions to this rule; the game “looks back in time” to determine if those abilities trigger, using the existence of those abilities and the appearance of objects immediately prior to the event. The list of exceptions is as follows:
>
> 603.10a Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.
> Example: Two creatures are on the battlefield along with an artifact that has the ability “Whenever a creature dies, you gain 1 life.” Someone casts a spell that destroys all artifacts, creatures, and enchantments. The artifact’s ability triggers twice, even though the artifact goes to its owner’s graveyard at the same time as the creatures.
>
> 700.4. The term dies means “is put into a graveyard from the battlefield.”
>
> 704.3. Whenever a player would get priority (see rule 117, “Timing and Priority”), the game checks for any of the listed conditions for state-based actions, then performs all applicable state-based actions simultaneously as a single event. […]
>
> 510.2. Second, all combat damage that’s been assigned is dealt simultaneously. This turn-based action doesn’t use the stack. […]
>
> 608.2e Some spells and abilities have multiple steps or actions, denoted by separate sentences or clauses, that involve multiple players. In these cases, the choices for the first action are made in APNAP order, and then the first action is processed simultaneously. Then the choices for the second action are made in APNAP order, and then that action is processed simultaneously, and so on. See rule 101.4.
>
> 608.2f Some spells and abilities include actions taken on multiple players and/or objects. In most cases, each such action is processed simultaneously. If the action can’t be processed simultaneously, it’s instead processed considering each affected player or object individually. […]
>
> 702.26d The phasing event doesn’t actually cause a permanent to change zones or control, even though it’s treated as though it’s not on the battlefield and not under its controller’s control while it’s phased out. Zone-change triggers don’t trigger when a permanent phases in or out. […]

### What the engine takes from it

- **One event.** "Whenever one or more [objects] [change zones]" has one trigger event however
  many objects it moves: the event is the one moving them all (603.2c read with its example:
  the per-object ability triggers once *for each* land because each land is an occurrence; an
  ability that asks for "one or more" is satisfied once by the event). What is one event in
  this engine is one performed `Apply` batch: one instruction of a resolving spell or ability
  (608.2e/f: each action is processed simultaneously; two sentences are two actions), all
  state-based actions of one check (704.3: "simultaneously as a single event"), all combat
  damage of one damage step (510.2) — and the deaths it causes are the next check's single
  event. So two creatures destroyed by one "destroy all creatures" trigger "one or more" once;
  two creatures destroyed by "destroy target creature. Destroy target creature." trigger it
  twice; creatures killed by combat damage die together in the state-based check.
- **Look back (603.10a) is decided by the wording of the trigger**, not by where the object
  came from: leaving the battlefield (origin: the battlefield) and leaving a graveyard look
  back; "put into [a zone] from anywhere" is never a leaves-the-battlefield ability (603.6c,
  last sentence) and is judged after the event. A look-back trigger sees the objects as they
  were just before the event and the abilities that existed then (a creature dying with the
  others in a wrath still sees them die, 603.10a's example); an entering trigger sees the
  objects as they are on the battlefield and the abilities of every permanent there,
  newcomers included (603.6a).
- **What the ability refers to** is fixed from the event: "that many" is the number of
  objects it moved that match.
- **Additional times (603.2d):** a "one or more creatures die" ability caused to trigger by
  creatures dying triggers an additional time for an effect such as "if a creature dying
  causes a triggered ability … to trigger, that ability triggers an additional time" — once,
  however many creatures died (the effect doesn't invoke itself repeatedly).
- **Phasing (702.26d)** is no zone change: neither phasing out nor in triggers anything here.

## Part 2 — "This ability triggers only once each turn"

### Verbatim text

> 603.2h A triggered ability may have an instruction followed by “Do this only once each turn.” This ability triggers only if its source’s controller has not yet taken the indicated action that turn.
>
> 400.7. An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. […]
>
> 602.5b If an activated ability has a restriction on its use (for example, “Activate only once each turn”), the restriction continues to apply to that object even if its controller changes.
>
> 101.2. When a rule or effect allows or directs something to happen, and another effect states that it can’t happen, the “can’t” effect takes precedence.

### What the engine takes from it

- **No rule of this edition defines "This ability triggers only once each turn."** 603.2h is a
  different thing ("Do this only once each turn": the ability triggers only if its
  controller hasn't taken that action this turn; Forge's `ResolvedLimit$`) and is not built
  here. The sentence is read as written, as part of the ability's trigger condition (603.2:
  the event must match the trigger event, and the ability says it doesn't trigger a second
  time in a turn):
  - it is counted **when the ability triggers** — after its intervening "if" (603.4) holds —
    not when it resolves; an occurrence that doesn't trigger it (the "if" was false) doesn't
    use it up;
  - it is counted **per object and ability** (an object with the ability twice has two
    abilities, 113.2c); an object that changes zones is a new object (400.7) whose ability
    hasn't triggered this turn; a change of control changes nothing (the parallel of 602.5b);
  - one event with several occurrences ("whenever a creature dies … triggers only once each
    turn", three creatures die at once) triggers it once;
  - **with 603.2d** ("triggers an additional time"): read with 101.2, the ability's own "only
    once" wins — it triggers once in all. This is also Forge's reading
    (`Trigger.limitByActivations(1 + additional)`); no rule or example of this edition says
    so explicitly (an open rules question, D-112).
- "Each turn" ends with the turn: the record is cleared as a turn begins (like the spells
  cast this turn).

Also relied on for part 2:

> 603.4. A triggered ability may read “When/Whenever/At [trigger event], if [condition], [effect].” When the trigger event occurs, the ability checks whether the stated condition is true. The ability triggers only if it is; otherwise it does nothing. If the ability triggers, it checks the stated condition again as it resolves. […]

## Part 3 — one printed ability written as several trigger lines ("whenever X or Y")

### Verbatim text

> 603.1b A triggered ability may have more than one trigger condition, and an instruction that refers to whether “all” of those conditions have happened during a particular period. This refers to whether or not all of those conditions have occurred during that period, regardless of whether that ability has triggered based on those conditions.
>
> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.
>
> 113.2c An object may have multiple abilities. If the object is represented by a card, then aside from certain defined abilities that may be strung together on a single line (see rule 702, “Keyword Abilities”), each paragraph break in a card’s text marks a separate ability. […] If an object has multiple instances of the same ability, each instance functions independently. […]

### What the engine takes from it

- "Whenever this creature blocks or becomes blocked by a creature, …" is **one** ability with
  two trigger conditions (603.1b; one paragraph, 113.2c). Forge writes it as two `T:` lines,
  the second marked `Secondary$ True` (which in Forge only hides its text). Compiled as one
  `AbilityDef::Triggered` with `Trigger::Any` of the events — only when the lines do the
  same thing: the same compiled effect (each compiled with what its own event calls "it"),
  the same intervening "if", the same "may". Otherwise they would be two abilities, which
  the card is not: blocked by name.
- One event that matches two of the conditions triggers the ability once (603.2c): a
  detector looks at each event of an ability once per object of the event, not once per
  matching condition.

## Part 4 — zone-change triggers about zones other than the battlefield

### Verbatim text

> 400.2. Public zones are zones in which all players can see the cards’ faces, except for those cards that some rule or effect specifically allow to be face down. Graveyard, battlefield, stack, exile, ante, and command are public zones. Hidden zones are zones in which not all players can be expected to see the cards’ faces. Library and hand are hidden zones, even if all the cards in one such zone happen to be revealed.
>
> 400.7e Abilities that trigger when an object moves from one zone to another (for example, “When this Aura is put into a graveyard from the battlefield”) can find the new object that it became in the zone it moved to when the ability triggered, if that zone is a public zone.
>
> 603.2f If a triggered ability’s trigger condition is met, but the object with that triggered ability is at no time visible to all players, the ability does not trigger.
>
> 603.6 (above): […] The ability could be unable to find the object because […] it is in a zone that is hidden from a player, such as a library or an opponent’s hand. […]
>
> 603.6c (above): […] An ability that triggers when a card is put into a certain zone “from anywhere” is never treated as a leaves-the-battlefield ability, even if an object is put into that zone from the battlefield.
>
> 603.10a (above): Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.
>
> 601.2a To propose the casting of a spell, a player first moves that card (or that copy of a card) from where it is to the stack. […]
>
> 111.1. Some effects put tokens onto the battlefield. A token is a marker used to represent any permanent that isn’t represented by a card.

### What the engine takes from it

- **Which trigger looks back** is decided by its wording (603.10a, 603.6c): "leaves the
  battlefield" / "is put into [a zone] from the battlefield" and "leaves your graveyard" look
  back — the object as it was in the zone it left, the abilities that existed just before
  (a permanent that left in the same event still sees it). "Is put into a graveyard from
  anywhere [other than the battlefield]", "is put into exile from …" are judged after the
  event, on the card where it now is, by what exists then: a creature that dies with the
  card doesn't see it.
- **"Leaves your graveyard" for any zone** includes a card cast from it (601.2a moves it to
  the stack): that move is no `Apply` batch (casting is not a replaceable event), so it is
  detected where the card is moved, like "becomes tapped" (D-080). A card put onto the
  battlefield from a graveyard is both an entering (603.6a: judged after) and a leaving of
  a graveyard (603.10a: looks back); no rule of this edition says which wins, so
  "Graveyard → Battlefield" triggers are not built (named blocker).
- **Hidden zones (400.2, 603.6, 603.2f's spirit):** a move between two hidden zones (library
  to hand: a draw) shows nobody what the card is, so a trigger that asks what it is can't be
  judged by the players; and "an object that all players can see is put into a hand or
  library" looks back only for a visible object. Not built: triggers whose destination may be
  a hand or a library unless they look back from a public zone (leaving the battlefield or a
  graveyard), and triggers on a move into the stack or the command zone. What a trigger is
  about is shown only while it is in a public zone (`StackView::about`); a card that went to
  a hand or library is not found by the ability (603.6) and is not named to anyone.
- **"A creature card"**: a token is not a card (111.1). A token put into a graveyard is a
  creature token there until it ceases to exist, not a creature card.
- A card a "from anywhere" trigger sees in a graveyard or exile may be a token for a moment
  (704.5d: it ceases to exist at the next check): "a creature card" is never one. Forge's
  scripts say `!token`; one that doesn't is compiled as "card" only where its text says
  "card".
- 603.6e (Auras finding what the enchanted permanent became) is not needed by any card
  compiled here.

> 603.6e Some Auras have triggered abilities that trigger on the enchanted permanent leaving the battlefield. These triggered abilities can find the new object that permanent card became in the zone it moved to; they can also find the new object the Aura card became in its owner’s graveyard after state-based actions have been checked. See rule 400.7.
>
> 704.5d If a token is in a zone other than the battlefield, it ceases to exist.

## Part 5 — tokens created

### Verbatim text

> 111.1. Some effects put tokens onto the battlefield. A token is a marker used to represent any permanent that isn’t represented by a card.
>
> 111.2. The player who creates a token is its owner. The token enters the battlefield under that player’s control.
>
> 111.13. A copy of a permanent spell becomes a token as it resolves. The token has the characteristics of the spell that became that token. The token is not “created” for the purposes of any replacement effects or triggered abilities that refer to creating a token.
>
> 608.3f If the object that’s resolving is a copy of a permanent spell, it will become a token permanent as it is put onto the battlefield in any of the steps above. A token put onto the battlefield this way is no longer a copy of a spell and is not “created” for the purposes of any rules or effects that refer to creating a token.

### What the engine takes from it

- "Whenever you create a token" triggers once for each token created; "whenever you create
  one or more tokens" once for the event that creates them (603.2c). The creator is the
  player the token enters under (111.2), and its owner: "tokens you own" are tokens you
  create.
- A copy of a permanent spell that becomes a token is not created (111.13, 608.3f): it
  triggers no creation trigger (it enters, and enters-the-battlefield triggers see it).
