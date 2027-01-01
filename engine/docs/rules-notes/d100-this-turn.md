# D-100 part 2 — "this turn" look-backs: what entered a zone, what died

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Amount::EnteredThisTurn` ("creatures that died this turn", "permanents that entered under your control this turn"), `Selector::entered` ("that entered this turn"), `GameState::zone_entries`, `GameObject::arrived`.

## Verbatim text

> 111.7. A token that’s in a zone other than the battlefield ceases to exist. This is a state-based action; see rule 704. (Note that if a token changes zones, applicable triggered abilities will trigger before the token ceases to exist.)
>
> 111.8. A token that has left the battlefield can’t move to another zone or come back onto the battlefield. If such a token would change zones, it remains in its current zone instead. It ceases to exist the next time state-based actions are checked; see rule 704.
>
> 400.7. An object that moves from one zone to another becomes a new object with no memory of, or relation to, its previous existence. This rule has the following exceptions.
>
> 603.6a Enters-the-battlefield abilities trigger when a permanent enters the battlefield. These are written, “When [this object] enters, . . . “ or “Whenever a [type] enters, . . .” Each time an event puts one or more permanents onto the battlefield, all permanents on the battlefield (including the newcomers) are checked for any enters-the-battlefield triggers that match the event.
>
> 603.6c Leaves-the-battlefield abilities trigger when a permanent moves from the battlefield to another zone, or when a phased-in permanent leaves the game because its owner leaves the game. These are written as, but aren’t limited to, “When [this object] leaves the battlefield, . . .” or “Whenever [something] is put into a graveyard from the battlefield, . . . .” (See also rule 603.10.) An ability that attempts to do something to the card that left the battlefield checks for it only in the first zone that it went to. An ability that triggers when a card is put into a certain zone “from anywhere” is never treated as a leaves-the-battlefield ability, even if an object is put into that zone from the battlefield.
>
> 603.10. Normally, objects that exist immediately after an event are checked to see if the event matched any trigger conditions, and continuous effects that exist at that time are used to determine what the trigger conditions are and what the objects involved in the event look like. However, some triggered abilities are exceptions to this rule; the game “looks back in time” to determine if those abilities trigger, using the existence of those abilities and the appearance of objects immediately prior to the event. The list of exceptions is as follows:
>
> 603.10a Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.
>
> 608.2h If an effect requires information from the game (such as the number of creatures on the battlefield), the answer is determined only once, when the effect is applied. If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. See rule 113.7a. If an ability states that an object does something, it’s the object as it exists—or as it most recently existed—that does it, not the ability.
>
> 608.2i Some effects look back in time and require information about previous game states and actions rather than considering the current game state. If such an effect requires information from the game about an object or group of objects, and that effect is not taking any actions on those objects, they don’t need to be currently in the zone they were in at the time of that previous game state or action, nor do they need to currently meet the criteria described in the action, as long as they did so at the specified time. This is an exception to 608.2h.
>
> 700.4. The term dies means “is put into a graveyard from the battlefield.”
>
> 704.5d If a token is in a zone other than the battlefield, it ceases to exist.
>

## What the engine takes from it

- **A zone change makes a new object (400.7).** "Entered this turn" for a thing that is somewhere now means *that object* was made this turn. A change of control (no zone change) makes no new object, so it does not count; `GameObject::arrived` is set where a zone change or a creation makes the object and is not touched by control changes.
- **Looking back (608.2i, 603.10).** "The number of creatures that died this turn" requires information about previous game states and actions: the creatures need not still be in the graveyard, nor currently be creatures; they need only have been, at the time. So the engine records each zone change as it happens (`ZoneEntry`), with the object as it last existed before the move (608.2h: last known information), and counts those records, never the current graveyard.
- **Dies (700.4)** is exactly "put into a graveyard from the battlefield": `to: Graveyard, from: Battlefield`. It says nothing about the object being a card: a token dies.
- **Tokens (111.7, 111.8, 704.5d).** A token in a zone other than the battlefield ceases to exist as a state-based action, *after* it has moved there (111.7's note: triggers trigger first). The move happened, so the token died and counts for "creatures that died this turn" though it is not in the graveyard when anything looks.
- **Entering the battlefield (603.6a)** is judged on the permanent as it entered (with its counters, as a copy if it entered as one). Everything else is judged on the object as it last existed in the zone it left.
- **"This turn"** ends with the turn (the record is cleared as the next turn begins, so the cleanup step's discards still belong to the turn they happened in).
- A token that is created has no previous zone: it is an entry with no `from`.

## Forge's reading (for the compiler)

- `Count$ThisTurnEntered_<to>[_from_<from>]_<filter>` (`CardUtil.getThisTurnEntered`): every card added to zone `to` this turn (from `from`, if given), each as the copy of its last state (`Zone.add`'s `latestState`; for the battlefield `saveLKI` of the new permanent), filtered by `<filter>` against that copy; a token counts; reset in `Player.onCleanupPhase` / `MagicStack.onNextTurn`.
- The card property `ThisTurnEntered` is `Card.enteredThisTurn()` (`turnInZone == turn`; control changes don't set it); `ThisTurnEnteredFrom_<zone>` additionally requires that the card's current zone had it added from that zone.
