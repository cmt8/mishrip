# Rules about what players may cast and activate, and when (D-109)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. The tests
in `crates/harness/tests/forge_cast_rules.rs` are written from this text.

## "Can't" beats "can"

> **101.2.** When a rule or effect allows or directs something to happen, and another effect
> states that it can’t happen, the “can’t” effect takes precedence.

> **609.4.** Some effects state that a player may do something “as though” some condition
> were true or a creature can do something “as though” some condition were true. This applies
> only to the stated effect. For purposes of that effect, treat the game exactly as if the
> stated condition were true. For all other purposes, treat the game normally.

> **613.11.** Some continuous effects affect game rules rather than objects. For example,
> effects may modify a player’s maximum hand size, or say that a creature must attack this
> turn if able. These effects are applied after all other continuous effects have been
> applied. Continuous effects that affect the costs of spells or abilities are applied
> according to the order specified in rule 601.2f. All other such effects are applied in
> timestamp order. …

Reading: a prohibition ("can't cast", "can't be activated") and a permission ("may cast …
as though it had flash", "may cast … from your graveyard") are both rules about players; when
both apply to one cast, the prohibition wins, whatever their timestamps.

## When a spell may be cast

> **117.1a** A player may cast an instant spell any time they have priority. A player may
> cast a noninstant spell during their main phase any time they have priority and the stack
> is empty.

> **702.8a** Flash is a static ability that functions in any zone from which you could play
> the card it’s on. “Flash” means “You may play this card any time you could cast an
> instant.”

> **304.5.** If text states that a player may do something “any time they could cast an
> instant” or “only as an instant,” it means only that the player must have priority. The
> player doesn’t need to have an instant card they could cast. Effects that would preclude
> that player from casting an instant spell don’t affect the player’s capability to perform
> that action (unless the action is actually casting an instant spell).

> **307.5.** If a spell, ability, or effect states that a player can do something only “any
> time they could cast a sorcery” or “only as a sorcery,” it means only that the player must
> have priority, it must be during the main phase of their turn, and the stack must be
> empty. The player doesn’t need to have a sorcery card they could cast. Effects that would
> preclude that player from casting a sorcery spell don’t affect the player’s capability to
> perform that action (unless the action is actually casting a sorcery spell).

Reading: "each opponent can cast spells only any time they could cast a sorcery" is a
prohibition that holds whenever 307.5 isn't met: without priority (while a spell resolves,
608.2g), outside their own main phase, or with anything on the stack. A permission to cast
"as though it had flash" lifts only the sorcery timing of 117.1a for the spells it names; it
never lifts a prohibition (101.2).

## Beginning to cast a spell

> **601.2.** To cast a spell is to take it from where it is (usually the hand), put it on the
> stack, and pay its costs, so that it will eventually resolve and have its effect. Casting a
> spell includes proposal of the spell (rules 601.2a–d) and determination and payment of
> costs (rules 601.2f–h). To cast a spell, a player follows the steps listed below, in
> order. A player must be legally allowed to cast the spell to begin this process (see rule
> 601.3). …

> **601.2i** Once the steps described in 601.2a–h are completed, effects that modify the
> characteristics of the spell as it’s cast are applied, then the spell becomes cast. Any
> abilities that trigger when a spell is cast or put onto the stack trigger at this time. If
> the spell’s controller had priority before casting it, they get priority.

> **601.3.** A player can begin to cast a spell only if a rule or effect allows that player
> to cast it and no rule or effect prohibits that player from casting it.
>
> **601.3a** If an effect prohibits a player from casting a spell with certain qualities,
> that player may consider any choices to be made during that spell’s proposal that may
> cause those qualities to change. If any such choices could cause that effect to no longer
> prohibit that player from casting that spell, the player may begin to cast the spell,
> ignoring the effect.
> Example: A player controls Void Winnower, which reads, in part, “Your opponents can’t cast
> spells with even mana values.” That player’s opponent may begin to cast Rolling Thunder, a
> card whose mana cost is {X}{R}{R}, because the chosen value of X may cause the spell’s
> mana value to become odd.
>
> **601.3b** If an effect allows a player to cast a spell with certain qualities as though
> it had flash, that player may consider any choices to be made during that spell’s proposal
> that may cause that spell’s qualities to change. If any such choices could cause that
> effect to apply, that player may begin to cast that spell as though it had flash.
>
> **601.3c** If an effect allows a player to cast a spell as though it had flash only if an
> alternative or additional cost is paid, that player may begin to cast that spell as
> though it had flash.
>
> **601.3d** If a spell would have flash only if certain conditions are met, its controller
> may begin to cast that spell as though it had flash if those conditions are met.
>
> **601.3e** Some rules and effects state that an alternative set of characteristics or a
> subset of characteristics are considered to determine if a card or copy of a card is legal
> to cast. These alternative characteristics replace the object’s characteristics for this
> determination. Continuous effects that would apply to that object once it has those
> characteristics are also considered.

Readings:
- The prohibition is judged once, as the player would *begin* to cast (601.3): a cast that
  has begun isn't undone by a prohibition that starts meanwhile.
- It is judged by the face being cast (601.3e): a modal double-faced card's back face, an
  Adventure, a split card's half — the characteristics it would have on the stack.
- 601.3a/b: only qualities no proposal choice can change are judged here. Card types, colors
  and the zone cast from can't change during the proposal in this engine (no bestow, morph
  or other characteristic-changing alternative costs are built); mana value can (X), so a
  prohibition or permission about mana value is not built (named blocker).
- "Can't cast more than N spells each turn" (Forge `NumLimitEachTurn`): no rule in this
  edition says how it counts spells cast before the permanent arrived. Read with 608.2i (an
  effect that looks back at the turn's actions uses them as they were) and the parallel of
  305.2a (lands "already played this turn" are counted, wherever the effect that limits them
  came from): the spells of that kind the player cast this turn, each as it was when cast,
  count — also those cast before the permanent entered, and a spell that was countered.
  A copy of a spell was never cast (707.10) and doesn't count. (This is also the published
  ruling of every such card; it is an assumption about the rules, written down here.)

## Where a spell is cast from

> **903.8.** A player may cast a commander they own from the command zone. …

> **702.34a** Flashback appears on some instants and sorceries. It represents two static
> abilities: one that functions while the card is in a player’s graveyard and another that
> functions while the card is on the stack. “Flashback [cost]” means “You may cast this card
> from your graveyard if the resulting spell is an instant or sorcery spell by paying [cost]
> rather than paying its mana cost” …

> **118.9.** Some spells have alternative costs. An alternative cost is a cost listed in a
> spell’s text, or applied to it from another effect, that its controller may pay rather
> than paying the spell’s mana cost. …

Reading: "can't cast spells from anywhere other than their hands" prohibits a commander
from the command zone, flashback from the graveyard, a card on an Adventure or exiled with a
permission, and the top of the library. The zone is where the card is as the cast begins.

## Casting while a spell resolves; copies

> **608.2g** … If an effect specifically instructs or allows a player to cast a spell during
> resolution, they do so by following the steps in rules 601.2a–i, except no player receives
> priority after it’s cast. … No other spells can normally be cast and no other abilities
> can normally be activated during resolution. …

> **707.10.** To copy a spell, activated ability, or triggered ability means to put a copy
> of it onto the stack; a copy of a spell isn’t cast and a copy of an activated ability isn’t
> activated. …

Readings: a spell cast while another resolves is cast (601.2a–i), so every prohibition
applies to it; nobody has priority then, so "only any time they could cast a sorcery"
forbids it (307.5). A copy is not cast: no prohibition on casting touches it, and it isn't
counted by "more than N spells each turn".

## Activating abilities

> **117.1b** A player may activate an activated ability any time they have priority.
>
> **117.1d** A player may activate a mana ability whenever they have priority, whenever they
> are casting a spell or activating an ability that requires a mana payment, or whenever a
> rule or effect asks for a mana payment (even in the middle of casting or resolving a spell
> or activating or resolving an ability).

> **602.2.** To activate an ability is to put it onto the stack and pay its costs, so that it
> will eventually resolve and have its effect. Only an object’s controller (or its owner, if
> it doesn’t have a controller) can activate its activated ability unless the object
> specifically says otherwise. …

> **602.5.** A player can’t begin to activate an ability that’s prohibited from being
> activated.

> **606.3.** A player may activate a loyalty ability of a permanent they control any time
> they have priority and the stack is empty during a main phase of their turn, but only if
> no player has previously activated a loyalty ability of that permanent that turn.

> **113.6.** Abilities of an instant or sorcery spell usually function only while that object
> is on the stack. Abilities of all other objects usually function only while that object is
> on the battlefield. The exceptions are as follows: …
> **113.6b** An ability that states which zones it functions in functions only from those
> zones.

> **702.29a** Cycling is an activated ability that functions only while the card with cycling
> is in a player’s hand. …

## Mana abilities

> **605.1a** An activated ability is a mana ability if it meets all of the following
> criteria: it doesn’t require a target (see rule 115.6), it could add mana to a player’s
> mana pool when it resolves, it’s not a loyalty ability (see rule 606, “Loyalty
> Abilities”), and its cost and effect don’t move any card to or from a library. …

> **605.3.** Activating an activated mana ability follows the rules for activating any other
> activated ability (see rule 602.2), with the following exceptions:
> **605.3a** A player may activate an activated mana ability whenever they have priority,
> whenever they are casting a spell or activating an ability that requires a mana payment,
> or whenever a rule or effect asks for a mana payment, even if it’s in the middle of casting
> or resolving a spell or activating or resolving an ability.
> **605.3b** An activated mana ability doesn’t go on the stack, so it can’t be targeted,
> countered, or otherwise responded to. Rather, it resolves immediately after it is
> activated.

Readings:
- A mana ability *is* an activated ability (605.1a, 605.3: it follows 602.2), so "activated
  abilities of artifacts can't be activated" and "your opponents can't activate abilities of
  creatures" stop mana abilities too — and a land's intrinsic "{T}: Add [mana]" (305.6) of an
  artifact or creature land. Only a card that excepts them ("unless they're mana abilities")
  lets them be activated.
- Since a prohibited mana ability can't be activated in the middle of a payment either
  (605.3a only says when one may be activated), the payment planner must not count it:
  otherwise it would offer a spell whose payment can't be finished.
- A triggered mana ability (605.1b) is not activated: no activation prohibition touches it.
  But one that triggers from tapping a permanent for mana triggers only if that permanent
  could be tapped for mana.

## How long a resolved prohibition lasts

> **611.2a** A continuous effect generated by the resolution of a spell or ability lasts as
> long as stated by the spell or ability creating it (such as “until end of turn”). If no
> duration is stated, it lasts until the end of the game.

> **514.2.** Second, the following actions happen simultaneously: … all “until end of turn”
> and “this turn” effects end. …

> **500.4.** As a step or phase begins, if there are effects that last until that step or
> phase, those effects expire.

> **800.4m** When a player leaves the game, any continuous effects with durations that last
> until that player’s next turn or until a specific point in that turn will last until that
> turn would have begun. They neither expire immediately nor last indefinitely.

Reading: "until your next turn" ends as that player's next turn begins (500.4), or, if they
have left the game, as it would have begun (800.4m) — the same moment goad ends (701.15a).
