# "Each player …", "for each opponent, …" (D-115; Forge `RepeatEach`)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_for_each.rs`.

## Several players at the same time

> **101.4.** If multiple players would make choices and/or take actions at the same time, the
> active player (the player whose turn it is) makes any choices required, then the next player
> in turn order (usually the player seated to the active player’s left) makes any choices
> required, followed by the remaining nonactive players in turn order. Then the actions happen
> simultaneously. This rule is often referred to as the “Active Player, Nonactive Player
> (APNAP) order” rule.

> **101.4a** If an effect has each player choose a card in a hidden zone, such as their hand or
> library, those cards may remain face down as they’re chosen. However, each player must
> clearly indicate which face-down card they are choosing.

> **101.4b** A player knows the choices made by the previous players when making their choice,
> except as specified in 101.4a.

> **101.4c** If a player would make more than one choice at the same time, the player makes the
> choices in the order specified. If no order is specified, the player chooses the order.

> **101.4d** If a choice made by a nonactive player causes the active player, or a different
> nonactive player earlier in the turn order, to have to make a choice, APNAP order is restarted
> for all outstanding choices.

> **102.3.** In a multiplayer game between teams, a player’s teammates are the other players on
> their team, and the player’s opponents are all players not on their team.

## Following the instructions

> **608.2c** The controller of the spell or ability follows its instructions in the order
> written. However, replacement effects may modify these actions. In some cases, later text on
> the card may modify the meaning of earlier text … Don’t just apply effects step by step without
> thinking in these cases—read the whole text and apply the rules of English to the text.

> **608.2d** If an effect of a spell or ability offers any choices other than choices already
> made as part of casting the spell, activating the ability, or otherwise putting the spell or
> ability on the stack, the player announces these while applying the effect. The player can’t
> choose an option that’s illegal or impossible, …

> **608.2e** Some spells and abilities have multiple steps or actions, denoted by separate
> sentences or clauses, that involve multiple players. In these cases, the choices for the first
> action are made in APNAP order, and then the first action is processed simultaneously. Then
> the choices for the second action are made in APNAP order, and then that action is processed
> simultaneously, and so on. See rule 101.4.

> **608.2f** Some spells and abilities include actions taken on multiple players and/or
> objects. In most cases, each such action is processed simultaneously. If the action can’t be
> processed simultaneously, it’s instead processed considering each affected player or object
> individually. APNAP order is used to make the primary determination of the order of those
> actions. Secondarily, if the action is to be taken on both a player and an object they control
> or on multiple objects controlled by the same player, the player who controls the resolving
> spell or ability chooses the relative order of those actions.
>
> Example: Blatant Thievery says “For each opponent, gain control of target permanent that
> player controls.” As Blatant Thievery resolves, its controller gains control of all
> permanents chosen as targets simultaneously.
>
> Example: Soulfire Eruption says, in part, “Choose any number of target creatures,
> planeswalkers, and/or players. For each of them, exile the top card of your library, then
> Soulfire Eruption deals damage equal to that card’s mana value to that permanent or player.” A
> player casts Soulfire Eruption targeting an opponent and a creature that opponent controls. As
> Soulfire Eruption resolves, the player can’t exile the top card of their library multiple
> times at the same time, so they first choose which target they are considering, then they
> exile the top card of their library, and finally Soulfire Eruption deals damage to that
> target. They then repeat this process for the remaining target.

> **608.2h** If an effect requires information from the game (such as the number of creatures
> on the battlefield), the answer is determined only once, when the effect is applied. If the
> effect requires information from a specific object, including the source of the ability
> itself, the effect uses the current information of that object if it’s in the public zone it
> was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a
> public zone to a hidden zone, the effect uses the object’s last known information. …

> **609.3.** If an effect attempts to do something impossible, it does only as much as possible.

## Triggers it causes

> **603.3b** If multiple abilities have triggered since the last time a player received
> priority, the abilities are placed on the stack in a two-part process. First, each player, in
> APNAP order, puts each triggered ability they control with a trigger condition that isn’t
> another ability triggering on the stack in any order they choose. (See rule 101.4.) Second,
> each player, in APNAP order, puts all remaining triggered abilities they control on the stack
> in any order they choose. …

## The actions

> **119.3.** If an effect causes a player to gain life or lose life, that player’s life total is
> adjusted accordingly.

> **121.2.** Cards may only be drawn one at a time. If a player is instructed to draw multiple
> cards, that player performs that many individual card draws.

> **701.17a** For a player to mill a number of cards, that player puts that many cards from the
> top of their library into their graveyard.

> **701.9a** To discard a card, move it from its owner’s hand to that player’s graveyard.

> **701.9b** By default, effects that cause a player to discard a card allow the affected player
> to choose which card to discard. …

> **701.21a** To sacrifice a permanent, its controller moves it from the battlefield directly to
> its owner’s graveyard. A player can’t sacrifice something that isn’t a permanent, or something
> that’s a permanent they don’t control. …

> **111.2.** The player who creates a token is its owner. The token enters the battlefield under
> that player’s control.

## A player who has left

> **800.4a** When a player leaves the game, all objects (see rule 109) owned by that player
> leave the game and any effects which give that player control of any objects or players end.
> …

> **800.4b** … If a token would be created under the control of a player who has left the game,
> no token is created. …

> **800.4f** If an object requires a player who has left the game to pay a cost or choose
> whether to pay a cost, that cost is not paid.

## Reading

- **Each player, one instruction.** "Each opponent loses life equal to the life they lost this
  turn", "deals damage to each player equal to the number of nonbasic lands that player
  controls": one action taken on several players, processed simultaneously (608.2f, first
  example — "for each opponent, …" is no different). The amount is information about each
  player, determined once for each of them as the action is applied (608.2h): all of them
  before any player loses life or is dealt damage. One event: a "whenever one or more …"
  trigger triggers once.
- **Each player, several instructions.** "Each player discards their hand, then draws that many
  cards": 608.2e — everyone discards (choices in APNAP order, then all at once), then everyone
  draws. "That many" is each player's own number, from what really happened to that player's
  cards (608.2h: last known information of a card that left the battlefield — "the creatures
  they controlled that were destroyed this way" is who controlled each as it was destroyed).
- **Sequential only where it can't be simultaneous** (608.2f, second example): a "for each"
  whose action is the controller doing one thing again and again with a result used at once
  ("exile the top card of your library, then deals damage equal to that card's mana value"). A
  Forge script iterates every `RepeatEach` one element at a time; that is the card's meaning
  only in that case. Everything compiled under D-115 is one of the two readings above, and the
  compiler accepts a loop only when each instruction of its body is done by or to the player
  of the iteration (so the lockstep of 608.2e is what the printed text says).
- **Who.** "Each opponent" and "each player" are counted as the instruction is reached (608.2h);
  a player who has left the game is none of them (800.4a) — no token is created for them
  (800.4b).
