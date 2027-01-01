# D-104 — life gained and lost this turn

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Amount::LifeThisTurn { players, gained }` (`Count$LifeYouGainedThisTurn`, `Count$LifeYouLostThisTurn`, `Count$LifeOppsLostThisTurn`), `PlayerState::life_gained_this_turn` / `life_lost_this_turn`, `PlayerPublic::life_gained_this_turn` / `life_lost_this_turn`.

## Verbatim text

> 119.2. Damage dealt to a player normally causes that player to lose that much life. See rule 120.3.
>
> 119.3. If an effect causes a player to gain life or lose life, that player’s life total is adjusted accordingly.
>
> 119.4. If a cost or effect allows a player to pay an amount of life greater than 0, the player may do so only if their life total is greater than or equal to the amount of the payment. If a player pays life, the payment is subtracted from their life total; in other words, the player loses that much life.
>
> 119.5. If an effect sets a player’s life total to a specific number, the player gains or loses the necessary amount of life to end up with the new total.
>
> 119.9. Some triggered abilities are written, “Whenever [a player] gains life, . . . .” Such abilities are treated as though they are written, “Whenever a source causes [a player] to gain life, . . . .” If a player gains 0 life, no life gain event has occurred, and these abilities won’t trigger.
>
> 119.10. Some replacement effects are written, “If [a player] would gain life, . . . .” Such abilities are treated as though they are written, “If a source would cause [a player] to gain life, . . . .” If a player gains 0 life, no life gain event would occur, and these effects won’t apply.
>
> 120.3a Damage dealt to a player by a source without infect causes that player to lose that much life.
>
> 120.3b Damage dealt to a player by a source with infect causes that source’s controller to give the player that many poison counters.
>
> 702.137a Spectacle is a static ability that functions on the stack. “Spectacle [cost]” means “You may pay [cost] rather than pay this spell’s mana cost if an opponent lost life this turn.” Casting a spell for its spectacle cost follows the rules for paying alternative costs in rules 601.2b and 601.2f–h.
>

## What the engine takes from it

- **There is no rule that names a "gained this turn" total**; the cards ask a question about what happened (702.137a: "if an opponent lost life this turn"), and 119.9/119.10 say what an *event* is: gaining 0 life is no event. So the record is of events that changed the total: a gain adds to `life_gained_this_turn`, a loss to `life_lost_this_turn`; zero adds nothing. They are never netted: a player who gained 3 and lost 3 gained 3 life and lost 3 life this turn.
- **What really happened (after replacement effects, 614.1)**: the record is written where the life total changes (`actions::change_life`), which is after every replacement and prevention effect: a doubled gain counts doubled, prevented damage counts nothing, lifelink counts the damage really dealt.
- **Losing life (119.2, 119.3, 119.4, 119.5, 120.3a)**: damage to a player, paying life and "loses N life" are all losses of life (119.4: "the player loses that much life"); an effect that sets the total gains or loses the difference (119.5; the engine has no such effect yet). Damage from a source with infect gives poison counters instead (120.3b, D-096): no life lost.
- **Public**: life totals are public; so is how much of it changed this turn. Every seat's `PlayerPublic` carries both numbers.
- [D-1618](d1618-opponent-life-counts.md) corrects the original treatment of departed players. Events that happened before a player left still contribute to this turn's totals (CR 800.4i). Current comparisons use only players still in the game.

## Forge's reading (compiler)

`Player.lifeGainedThisTurn` (`gainLife`, only when the amount after replacement is above 0), `lifeLostThisTurn` (`loseLife`, also damage and payment), `getOpponentLostLifeThisTurn` (sum over the registered opponents); reset in `Player.onCleanupPhase`. Not the same record, left blocked by name: `LifeYourTeamGainedThisTurn` (teams), `LifeYouGainedTimesThisTurn` (a count of events), `LifeLostThisTurn` / `LifeGainedThisTurn` of a player in context (`Player` filters), `LifeLostLastTurn`.
