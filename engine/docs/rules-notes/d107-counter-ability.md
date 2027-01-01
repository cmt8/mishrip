# D-107 part 3 — countering abilities (and "counter that spell")

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `TargetFilter::AbilityOnStack { from_cards }` / `OnStack { abilities }` as the target of `Effect::Counter`; `Effect::CounterIt { what: ObjRef::Triggering }` for `Defined$ TriggeredSpellAbility`.

## Verbatim text

> 701.6a To counter a spell or ability means to cancel it, removing it from the stack. It doesn’t resolve and none of its effects occur. A countered spell is put into its owner’s graveyard.
>
> 701.6b The player who cast a countered spell or activated a countered ability doesn’t get a “refund” of any costs that were paid.
>
> 113.1c An ability can be an activated or triggered ability on the stack. This kind of ability is an object. (See section 6, “Spells, Abilities, and Effects.”)
>
> 113.4. Some activated abilities and some triggered abilities are mana abilities. Mana abilities follow special rules: They don’t use the stack, and, under certain circumstances, a player can activate mana abilities even if they don’t have priority. See rule 605, “Mana Abilities.”
>
> 405.6c Mana abilities resolve immediately. If a mana ability both produces mana and has another effect, the mana is produced and the other effect happens immediately. If a player had priority before a mana ability was activated, that player gets priority after it resolves. (See rule 605, “Mana Abilities.”)
>
> 605.3b An activated mana ability doesn’t go on the stack, so it can’t be targeted, countered, or otherwise responded to. Rather, it resolves immediately after it is activated. (See rule 405.6c.)
>

## What the engine takes from it

- **Countering an ability (701.6a)** removes it from the stack: it doesn't resolve and none of its effects occur. The engine does it with the same action as any other ability leaving the stack (`GameAction::RemoveAbility`) with the exit reason `StackExit::Countered` (event `AbilityRemoved`) and says `Event::Countered` first, as for a spell; the object is public (113.1c: an ability on the stack is an object), so every seat is told.
- **No refund (701.6b):** costs paid to activate it stay paid (mana spent, permanents tapped or sacrificed); a countered triggered ability just goes away.
- **Mana abilities are never on the stack (113.4, 405.6c, 605.3b)**: they resolve immediately, so there is never one to target. Nothing to build: a target filter over the stack can't find one.
- **Targets**: "activated ability", "triggered ability", "spell, activated ability, or triggered ability" are the stack filters `AbilityOnStack { activated, triggered }` and `OnStack { abilities: true }`; an ability that belongs to an emblem is not a card's (Forge `ValidTgts$ Card` against `Card,Emblem`: `from_cards`).
- **"Counter that spell"** of "when a player casts a spell": the triggering spell (the trigger's subject) goes to its owner's graveyard (701.6a), unless it can't be countered. The instructions are followed in the order written (608.2c): a script that counters first and then sacrifices its source, for a card that says "sacrifice … and counter that spell", differs from the card (graveyard order, event order) and is listed in `SCRIPT_DIFFERS` (Hesitation, Lunar Force).
- **Emblems** (114.4 "Abilities of emblems function in the command zone."; 114.5 "An emblem is neither a card nor a permanent."): an emblem's triggered ability on the stack is an ability like any other (113.1c), whose source is no card. Forge's `ValidTgts$ Card` excludes it (`Card.isValid`: "Card" fails for an emblem), `Card,Emblem` includes it (`from_cards`).

## Forge's reading (for the compiler)

`CounterEffect`: `TargetType$ Spell | Activated | Triggered` (a comma list), `ValidTgts$ Card[,Emblem]` for abilities or a card filter for spells (`Brown Ouphe`: `ValidTgts$ Artifact` = the ability's source type), `Defined$ TriggeredSpellAbility` (the spell of a `SpellCast` trigger), `UnlessCost$`. Built: the first two, `Defined$ TriggeredSpellAbility` of a cast trigger; the unless wrappers are the ordinary ones. Not built, named: `Counter:ability target <filter>` (a source type: `Brown Ouphe`), `TargetValidTargeting$` ("that targets a creature": Diplomatic Escort), `Spell,Activated,Triggered` with plain `Card`.
