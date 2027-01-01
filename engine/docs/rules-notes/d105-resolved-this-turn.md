# D-105 part 3 — "if this is the Nth time this ability has resolved this turn"

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Amount::ResolvedThisTurn`, `GameState::resolved_this_turn: Vec<ResolvedTimes>`, `GameAction::NoteResolved`.

## Verbatim text

> 608.2. If the object that’s resolving is an instant spell, a sorcery spell, or an ability, its resolution may involve several steps. The steps described in rules 608.2a and 608.2b are followed first. The steps described in rules 608.2c–m are then followed as appropriate, in no specific order. The steps described in rule 608.2n and 608.2p are followed last.
>
> 608.2b If the spell or ability specifies targets, it checks whether the targets are still legal. A target that’s no longer in the zone it was in when it was targeted is illegal. Other changes to the game state may cause a target to no longer be legal; for example, its characteristics may have changed or an effect may have changed the text of the spell. If the source of an ability has left the zone it was in, its last known information is used during this process. If all its targets, for every instance of the word “target,” are now illegal, the spell or ability doesn’t resolve. It’s removed from the stack and, if it’s a spell, put into its owner’s graveyard. Otherwise, the spell or ability will resolve normally. Illegal targets, if any, won’t be affected by parts of a resolving spell’s effect for which they’re illegal. Other parts of the effect for which those targets are not illegal may still affect them. If the spell or ability creates any continuous effects that affect game rules (see rule 613.11), those effects don’t apply to illegal targets. If part of the effect requires information about an illegal target, it fails to determine any such information. Any part of the effect that requires that information won’t happen.
>
> 400.7. An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. This rule has the following exceptions.
>
> 707.10. To copy a spell, activated ability, or triggered ability means to put a copy of it onto the stack; a copy of a spell isn’t cast and a copy of an activated ability isn’t activated. A copy of a spell or ability copies both the characteristics of the spell or ability and all decisions made for it, including modes, targets, the value of X, and additional or alternative costs. (See rule 601, “Casting Spells.”) Choices that are normally made on resolution are not copied. If an effect of the copy refers to objects used to pay its costs, it uses the objects used to pay the costs of the original spell or ability. A copy of a spell is owned by the player under whose control it was put on the stack. A copy of a spell or ability is controlled by the player under whose control it was put on the stack. A copy of a spell is itself a spell, even though it has no spell card associated with it. A copy of an ability is itself an ability.
>

## What the engine takes from it

- **No rule numbers the count.** The Comprehensive Rules have no rule about "the Nth time an ability has resolved"; the cards state it themselves ("If this is the second time this ability has resolved this turn, ..."). What the engine assumes, and why:
  - *An ability* means the ability as written on the permanent: the same text of the same object, whether it triggers or is activated again (a triggered ability is a new stack object each time it triggers, 603.2, but it is the same ability of the permanent). The key is the source object and the `AbilityId` (where its text is written, so one granted by another card is its own).
  - *Resolved* means it began to resolve (608.2: "When an object becomes the top object of the stack, it resolves"): the count is made as the resolution begins and includes the resolution itself, so while the first resolves it is "the first time". An ability that is countered, whose intervening "if" is no longer true (603.4), or whose targets are all illegal (608.2b: "it doesn't resolve") is not a resolution and counts for nothing.
  - *The object* is the permanent: a card that changes zones is a new object with no memory (400.7), so it starts over; two permanents with the same text each count their own.
  - *A copy of the ability* on the stack (707.10) is a copy of the same ability of the same source: it counts for the same ability, so a copy resolving after the original is the second time.
  - *This turn*: the record is cleared as each turn begins.
- **A client does not need it.** Nothing the count changes is a choice offered to a player: the options to activate or to put a trigger on the stack are the same whatever it is, and what it changes (whether the second-resolution text happens) is shown by the events of the resolution (`ResolutionBegan`, then what the effects do). So no `PlayerView` field is added; a client that wants to say "third time" counts `ResolutionBegan` of the ability.

## Forge's reading (for the compiler)

`AbilityUtils.resolve`: `host.addAbilityResolved(sa)` for an ability (not a spell) before its effects run (`!sa.isWrapper() && sa.isAbility()`); `Count$ResolvedThisTurn` is `sa.getResolvedThisTurn()` = the host card's `ActivationTable` count for the *original* ability of the root ability (a trigger's overriding ability, or `getOriginalAbility()` of a copy) and the static that granted it; the table is cleared in the card's `resetTurn` and a card that changes zone is a new `Card` with an empty table. Built exactly so. Only inside the body of an ability (a static, replacement or cost can't read it: blocked).
