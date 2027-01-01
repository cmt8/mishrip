# D-105 part 4 — "target player or planeswalker": one target slot of two kinds

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `TargetFilter::PlayerOr(Vec<Selector>)`, compiled from Forge's `ValidTgts$ Player,Planeswalker` (and `Creature,Player`, `Creature,Player,Planeswalker`).

## Verbatim text

> 115.1. Some spells and abilities require their controller to choose one or more targets for them. The targets are object(s) and/or player(s) the spell or ability will affect. These targets are declared as part of the process of putting the spell or ability on the stack. The targets can’t be changed except by another spell or ability that explicitly says it can do so.
>
> 115.2. Only permanents are legal targets for spells and abilities, unless a spell or ability (a) specifies that it can target an object in another zone or a player, or (b) targets an object that can’t exist on the battlefield, such as a spell or ability. See also rule 115.4.
>
> 115.4. Some spells and abilities that refer to damage require “any target,” “another target,” “two targets,” or similar rather than “target [something].” These targets may be creatures, players, planeswalkers, or battles. Other game objects, such as noncreature artifacts or spells, can’t be chosen.
>
> 120.1. Objects can deal damage to battles, creatures, planeswalkers, and players. This is generally detrimental to the object or player that receives that damage. An object that deals damage is the source of that damage.
>
> 120.3c Damage dealt to a planeswalker causes that many loyalty counters to be removed from that planeswalker.
>

## What the engine takes from it

- **One "target" can name two kinds of thing (115.1, 115.4):** "any target" is itself a creature, player, planeswalker or battle; a card may name fewer of them ("target player or planeswalker", "target creature or player"). Only permanents are legal targets unless the text says otherwise (115.2): the text says "player" here, so players are legal, and the other kinds are permanents matching the selectors.
- **Damage can be dealt to either (120.1)**, and damage to a planeswalker removes that many loyalty counters (120.3c), to a player makes it lose life (120.3a): the existing `DealDamage` resolution already deals with a target that is a player or an object.
- The slot is one target: a player *or* a permanent, chosen when the spell is cast; the option list names players in seat order after the permanents (stable order), as for "any target".

## Forge's reading (for the compiler)

`ValidTgts$ Player,Planeswalker` is the list of alternatives "Player" and "Planeswalker" (Forge's `Player` as a type word in a `Valid` list means players; the compiler read each word as a card type or subtype and blocked on `Player`: `filter:Player`). Built: a `ValidTgts$` list with the single word `Player` and card alternatives. Not built: `Battle` in the list (no battles), and a `Valid`/`Defined` list mixing players and objects outside a target (other blockers).
