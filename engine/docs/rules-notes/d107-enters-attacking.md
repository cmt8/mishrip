# D-107 part 1 — creatures put onto the battlefield attacking (and Myriad)

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Proposed::CreateTokens/TokenEnters { attacking }`, `Effect::CreateAttackingToken`, `Effect::CopyPermanent { attacking }`, `GameAction::EnterCombat`, `ChoiceKind::ChooseDefender`, `Event::EnteredAttacking`.

## Verbatim text

> 508.4. If a creature is put onto the battlefield attacking, its controller chooses which defending player, planeswalker a defending player controls, or battle a defending player protects it’s attacking as it enters the battlefield (unless the effect that put it onto the battlefield specifies what it’s attacking). Similarly, if an effect states that a creature is attacking, its controller chooses which defending player, planeswalker a defending player controls, or battle a defending player protects it’s attacking (unless the effect has already specified). Such creatures are “attacking” but, for the purposes of trigger events and effects, they never “attacked.” They remain attacking creatures until they’re removed from combat or the combat phase ends, whichever comes first.
>
> 508.4a If a creature would be put onto the battlefield attacking a certain player, and that player is no longer in the game, the creature is put onto the battlefield but is never considered an attacking creature. The same is true if a creature would be put onto the battlefield attacking a planeswalker or battle and that permanent is no longer on the battlefield, is no longer a planeswalker or battle, is a planeswalker that is no longer controlled by a defending player, or is a battle that is no longer protected by a defending player.
>
> 508.4b If the effect that states a creature is attacking specifies it’s attacking a certain player, and that player is no longer in the game when the effect resolves, the creature doesn’t become an attacking creature. The same is true if the effect specifies a creature is attacking a planeswalker or battle and, when the effect resolves, that permanent is no longer on the battlefield, is no longer a planeswalker or battle, is a planeswalker that is no longer controlled by a defending player, or is a battle that is no longer protected by a defending player.
>
> 508.4c A creature that’s put onto the battlefield attacking or that is stated to be attacking isn’t affected by requirements or restrictions that apply to the declaration of attackers.
>
> 508.4d A creature that’s put onto the battlefield attacking during the declare blockers step, combat damage step, or end of combat step enters the battlefield as an unblocked creature. It remains unblocked until it is removed from combat, an effect says it becomes blocked, or the combat phase ends, whichever comes first.
>
> 508.4e If more than one effect causes a creature to be put onto the battlefield attacking, any specifications those effects have regarding which player, planeswalker, or battle that creature is attacking still apply, regardless of the order in which those effects are applied.
>
> 702.116a Myriad is a triggered ability that may also create a delayed triggered ability. “Myriad” means “Whenever this creature attacks, for each opponent other than defending player, you may create a token that’s a copy of this creature that’s tapped and attacking that player or a planeswalker they control. If one or more tokens are created this way, exile the tokens at end of combat.”
>
> 702.116b If a creature has multiple instances of myriad, each triggers separately.
>
> 506.2. During the combat phase, the active player is the attacking player; creatures that player controls may attack. During the combat phase of a two-player game, the nonactive player is the defending player; that player, planeswalkers they control, and battles they protect may be attacked.
>
> 506.3a If an effect would put a noncreature permanent onto the battlefield attacking or blocking, the permanent does enter the battlefield but it’s never considered to be an attacking or blocking permanent.
>
> 506.3b If an effect would put a creature onto the battlefield attacking under the control of any player except an attacking player, that creature does enter the battlefield, but it’s never considered to be an attacking creature.
>
> 506.3c If an effect would put a creature onto the battlefield attacking either a player not in the game or a permanent that’s no longer on the battlefield or isn’t either a planeswalker or a battle, that creature does enter the battlefield, but it’s never considered to be an attacking creature. See rule 508.4a.
>
> 506.3d If an effect puts a creature onto the battlefield attacking during the declare blockers step, combat damage step, or end of combat step, that creature enters the battlefield unblocked. See rule 508.4d.
>
> 508.8. If no creatures are declared as attackers or put onto the battlefield attacking, skip the declare blockers and combat damage steps.
>
> 802.2. As the combat phase starts, the attacking player doesn’t choose an opponent to become the defending player. Instead, all the attacking player’s opponents are defending players during the combat phase.
>

## What the engine takes from it

- **Attacking, never "attacked" (508.4).** A creature put onto the battlefield attacking is an attacking creature from then until it is removed from combat or combat ends, but it was never declared as an attacker: nothing that triggers on attackers being declared ("whenever a creature attacks", battle cry, exert, the attack triggers of D-089) looks at it, so the engine adds it to `CombatState::attackers` through its own action (`GameAction::EnterCombat`, event `EnteredAttacking`) and never through `triggers::detect_attacks`. Requirements and restrictions that apply to the declaration (508.1c–d, attack costs 508.1h) don't apply to it (508.4c): it is not asked about them and pays nothing.
- **Its controller chooses what it attacks (508.4)**: any defending player or a planeswalker a defending player controls (battles are not built), as it enters; every opponent and each of their planeswalkers is offered, as for a declared attacker (`attack_options`, the options are `Attack` and `AttackPlaneswalker`), in the decision `ChooseDefender { attacker }`; with only one legal answer there is no question. The choice is made once the permanent is on the battlefield and before anything it triggers goes on the stack. "Unless the effect specifies" (508.4, 508.4b): the scripts that name a defender (`TokenAttacking$ Remembered`, `TriggeredDefender`, …) are not compiled.
- **Who it may attack (802.2, 508.4a, 506.3c)**: in a game that attacks multiple players (Commander) every opponent of the attacking player is a defending player; one who has left the game is no longer one and isn't offered (`GameState::opponents` holds only players in the game).
- **When it can't be attacking (506.2, 506.3a–b)**: only during the combat phase is there an attacking player, so outside it the permanent just enters. The beginning of combat step is part of the combat phase: a creature put onto the battlefield attacking then is attacking (the combat state starts with it, and the declaration of attackers adds to it without asking about it again). A creature under the control of a player who isn't the attacking player (506.3b), or a permanent that isn't a creature (506.3a), enters but is never attacking.
- **Blockers and damage aren't skipped (508.8)** when no creature was declared but one was put onto the battlefield attacking.
- **Unblocked (508.4d)**: `AttackInfo { blocked: false }`; it can be blocked if it enters before blockers are declared (the blockers' options are built from `CombatState::attackers`, D-094), and is unblocked if it enters later.
- **Doublers (614.1a)**: tokens created attacking are tokens created; a doubler or an "additional token" effect changes how many, and (as for `tapped`, D-097) only the tokens of the instruction's own kind enter attacking: the doubled ones do.
- **Myriad (702.116a) is not built**: besides entering attacking it needs a defender named by the effect (each opponent other than the defending player, or a planeswalker they control — no choice among all of them), a "for each opponent, you may" repetition, and the exile of those tokens at end of combat (a delayed ability that remembers them). `K:Myriad` stays a named blocker.

## Forge's reading (for the compiler)

`TokenEffectBase`/`SpellAbilityEffect.addToCombat(card, sa, "TokenAttacking", "TokenBlocking")`: only if the card is a creature and a combat is going on and the card's controller is the attacking player (or shares its team); `True` offers `combat.getDefenders()` (players and planeswalkers) to the activating player's choice, any other value names the defenders (`Defined`); the token is added to combat as an attacker without any attack trigger (`combat.addAttacker`). `Attacking$` of `ChangeZone`, `DigUntil`, `ChangeCombatants` is the same. Built: `TokenAttacking$ True` of `Token` and `CopyPermanent`. Not built, named: a defender named by the script, `TokenBlocking`, `Attacking$` of the other effects.
