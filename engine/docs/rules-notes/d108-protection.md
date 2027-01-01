# D-108 part 1 — protection (CR 702.16)

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Keyword::Protection(Quality)` (permanents), `PlayerRule::Protection(Quality)` (players), `engine_core::protection` (the one judge), its four callers: `targeting::is_legal`, `replacement::applicable` (`RepKey::Protection`), `sba` (704.5m/n) with the attach sites, `frames::combat::can_block`.
- **Tests:** `crates/harness/tests/forge_protection.rs`.

## Verbatim text

> 702.16a Protection is a static ability, written “Protection from [quality].” This quality is usually a color (as in “protection from black”) but can be any characteristic value or information. If the quality happens to be a card name, it is treated as such only if the protection ability specifies that the quality is a name. If the quality is a card type, subtype, or supertype, the ability applies to sources that are permanents with that card type, subtype, or supertype and to any sources not on the battlefield that are of that card type, subtype, or supertype. This is an exception to rule 109.2.
>
> 702.16b A permanent or player with protection can’t be targeted by spells with the stated quality and can’t be targeted by abilities from a source with the stated quality.
>
> 702.16c A permanent or player with protection can’t be enchanted by Auras that have the stated quality. Such Auras attached to the permanent or player with protection will be put into their owners’ graveyards as a state-based action. (See rule 704, “State-Based Actions.”)
>
> 702.16d A permanent with protection can’t be equipped by Equipment that have the stated quality or fortified by Fortifications that have the stated quality. Such Equipment or Fortifications become unattached from that permanent as a state-based action, but remain on the battlefield. (See rule 704, “State-Based Actions.”)
>
> 702.16e Any damage that would be dealt by sources that have the stated quality to a permanent or player with protection is prevented.
>
> 702.16f Attacking creatures with protection can’t be blocked by creatures that have the stated quality.
>
> 702.16g “Protection from [quality A] and from [quality B]” is shorthand for “protection from [quality A]” and “protection from [quality B]”; it behaves as two separate protection abilities.
>
> 702.16h “Protection from each [characteristic]” is shorthand for “protection from [quality A],” “protection from [quality B],” and so on for each possible quality the listed characteristic could have; it behaves as multiple separate protection abilities.
>
> 702.16i “Protection from each [set of characteristics, qualities, or players]” is shorthand for “protection from [A],” “protection from [B],” and so on for each characteristic, quality, or player in the set. It behaves as multiple separate protection abilities.
>
> 702.16j “Protection from everything” is a variant of the protection ability. A permanent or player with protection from everything has protection from each object regardless of that object’s characteristic values. Such a permanent or player can’t be targeted by spells or abilities and can’t be enchanted by Auras. Such a permanent can’t be equipped by Equipment, fortified by Fortifications, or blocked by creatures. All damage that would be dealt to such a permanent or player is prevented.
>
> 702.16k “Protection from [a player]” is a variant of the protection ability. A permanent or player with protection from a specific player has protection from each object that player controls and protection from each object that player owns not controlled by another player, regardless of that object’s characteristic values. Such a permanent or player can’t be targeted by spells or abilities the specified player controls and can’t be enchanted by Auras that player controls. Such a permanent can’t be equipped by Equipment that player controls, fortified by Fortifications that player controls, or blocked by creatures that player controls. All damage that would be dealt to such a permanent or player by sources controlled by the specified player or owned by that player but not controlled by another player is prevented.
>
> 702.16m Multiple instances of protection from the same quality on the same permanent or player are redundant.
>
> 702.16n Some Auras both give the enchanted creature protection from a quality and say “this effect doesn’t remove” either that specific Aura or all Auras. This means that the specified Auras aren’t put into their owners’ graveyards as a state-based action. If the creature has other instances of protection from the same quality, those instances affect Auras as normal.
>
> 702.16p One Aura (Benevolent Blessing) gives the enchanted creature protection from a quality and says the effect doesn’t remove certain permanents that are “already attached to” that creature. This means that, when the protection effect starts to apply, any objects with the stated quality that are already attached to that creature (including the Aura giving that creature protection) will not be put into their owners’ graveyards as a state-based action. Other permanents with the stated quality can’t become attached to the creature. If the creature has other instances of protection from the same quality, those instances affect attached permanents as normal.

What it leans on:

> 105.2a A monocolored object is exactly one of the five colors.
>
> 105.2b A multicolored object is two or more of the five colors.
>
> 105.2c A colorless object has no color.
>
> 109.2. If a spell or ability uses a description of an object that includes a card type or subtype, but doesn’t refer to a specific zone or include the word “card,” “spell,” “source,” or “scheme,” it means a permanent of that card type or subtype on the battlefield.
>
> 109.2c If a spell or ability uses a description of an object that includes the word “source,” it means a source matching that description—a source of an ability, of damage, or of mana—in any zone. See rules 113.7 and 609.7.
>
> 113.7a Once activated or triggered, an ability exists on the stack independently of its source. Destruction or removal of the source after that time won’t affect the ability. […] In both instances, if the source is no longer in the zone it’s expected to be in at that time, its last known information is used. The source can still perform the action even though it no longer exists.
>
> 608.2b If the spell or ability specifies targets, it checks whether the targets are still legal. A target that’s no longer in the zone it was in when it was targeted is illegal. Other changes to the game state may cause a target to no longer be legal; for example, its characteristics may have changed or an effect may have changed the text of the spell. If the source of an ability has left the zone it was in, its last known information is used during this process. If all its targets, for every instance of the word “target,” are now illegal, the spell or ability doesn’t resolve. […]
>
> 608.2h […] If an ability states that an object does something, it’s the object as it exists—or as it most recently existed—that does it, not the ability.
>
> 615.1. Some continuous effects are prevention effects. Like replacement effects (see rule 614), prevention effects apply continuously as events happen—they aren’t locked in ahead of time. Such effects watch for a damage event that would happen and completely or partially prevent the damage that would be dealt. They act like “shields” around whatever they’re affecting.
>
> 616.1. If two or more replacement and/or prevention effects are attempting to modify the way an event affects an object or player, the affected object’s controller (or its owner if it has no controller) or the affected player chooses one to apply, following the steps listed below. […]
>
> 616.1e Any of the applicable replacement and/or prevention effects may be chosen.
>
> 303.4c If an Aura is enchanting an illegal object or player as defined by its enchant ability and other applicable effects, the object it was attached to no longer exists, or the player it was attached to has left the game, the Aura is put into its owner’s graveyard. (This is a state-based action. See rule 704.)
>
> 303.4f If an Aura is entering the battlefield under a player’s control by any means other than by resolving as an Aura spell, and the effect putting it onto the battlefield doesn’t specify the object or player the Aura will enchant, that player chooses what it will enchant as the Aura enters the battlefield. The player must choose a legal object or player according to the Aura’s enchant ability and any other applicable effects.
>
> 303.4g If an Aura is entering the battlefield and there is no legal object or player for it to enchant, the Aura remains in its current zone, unless that zone is the stack. In that case, the Aura is put into its owner’s graveyard instead of entering the battlefield. If the Aura is a token, it isn’t created.
>
> 301.5b […] If an effect attempts to attach an Equipment to an object that can’t be equipped by it, the Equipment doesn’t move.
>
> 701.3a To attach an Aura, Equipment, or Fortification to an object or player means to take it from where it currently is and put it onto that object or player. […] An Aura, Equipment, or Fortification can’t be attached to an object or player it couldn’t enchant, equip, or fortify, respectively.
>
> 701.3b If an effect tries to attach an Aura, Equipment, or Fortification to an object or player it can’t be attached to, the Aura, Equipment, or Fortification doesn’t move. […]
>
> 704.5m If an Aura is attached to an illegal object or player, or is not attached to an object or player, that Aura is put into its owner’s graveyard.
>
> 704.5n If an Equipment or Fortification is attached to an illegal permanent or to a player, it becomes unattached from that permanent or player. It remains on the battlefield.
>
> 509.1b The defending player checks each creature they control to see whether it’s affected by any restrictions (effects that say a creature can’t block, or that it can’t block unless some condition is met). If any restrictions are being disobeyed, the declaration of blockers is illegal.
>
> 506.4. A permanent is removed from combat if it leaves the battlefield, if its controller or protector changes, if it phases out, if an effect specifically removes it from combat, […]
>
> 506.4a Once a creature has been declared as an attacking or blocking creature, spells or abilities that would have kept that creature from attacking or blocking don’t remove the creature from combat.
>
> 702.19b […] Example: A 6/6 green creature with trample is blocked by a 2/2 creature with protection from green. The attacking creature’s controller must assign at least 2 damage to the blocker, even though that damage will be prevented by the blocker’s protection ability. […]
>
> 702.73a Changeling is a characteristic-defining ability. “Changeling” means “This object is every creature type.” This ability works everywhere, even outside the game. See rule 604.3.
>
> 613.1f Layer 6: Ability-adding effects, keyword counters, ability-removing effects, and effects that say an object can’t have an ability are applied.
>
> 611.2c If a continuous effect generated by the resolution of a spell or ability modifies the characteristics or changes the controller of any objects, the set of objects it affects is determined when that continuous effect begins. […] A continuous effect generated by the resolution of a spell or ability that doesn’t modify the characteristics or change the controller of any objects modifies the rules of the game, so it can affect objects that weren’t affected when that continuous effect began. […]

## What the engine takes from it

- **One judge.** A protection ability is a quality; whether a *source* has it is one function, `protection::has_quality(quality, source, protected_controller)`, given the source's description (`protection::Source`: its characteristics and who controls it — for an object off the battlefield and stack, `Characteristics::controller` is its owner, which is 702.16k's "owns not controlled by another player"). Whether a permanent or player is protected from a source is "any of its protection qualities holds" (702.16g–i: each is a separate ability; 702.16m: redundant ones change nothing). Every consequence asks that function; none looks at keywords itself.
- **Qualities built** (`card_model::Quality`), each judged on the source's characteristics as they are now, or its last known ones once it has left (113.7a, 608.2b, 608.2h):
  - a color (`Color(c)`: the source is that color, whatever else it is);
  - colorless (105.2c), multicolored (105.2b), monocolored (105.2a);
  - "each color" (702.16h) is five separate protections, one per color — compiled that way;
  - a card type (`CardType(t)`: "from artifacts", "from creatures", "from instants") and a creature type (`CreatureType(t)`: "from Vampires"), and the supertype snow — 702.16a: on the battlefield a permanent with it, elsewhere (a spell on the stack, a card that is a source in another zone) an object of it; a source with changeling is every creature type (702.73a);
  - everything (`Everything`, 702.16j): every source;
  - each of your opponents (`Opponents`, 702.16i + 702.16k): each opponent of the protected permanent's controller (of the protected player) — every other player in this engine (no teams).
  - "the chosen color" (`ChosenColor`) exists only in card text: a static ability's is bound in the layer walk to the color chosen for the effect's source (607.2d), a resolving spell's or ability's when the effect begins, to the color chosen as it resolves (or its source's). Nothing chosen: no protection (607.5a). Final characteristics never hold `ChosenColor`.
- **"From a player" (702.16k) is judged on two different players:** for targeting, *the player who controls the spell or ability*; for damage, Auras, Equipment and blocking, *the source's controller* (its owner off the battlefield and stack).
- **Targeting (702.16b)**: `targeting::is_legal`, which both offers targets and checks them as the spell or ability resolves (608.2b) — so protection gained in response makes a target illegal, and a spell whose only target gained it doesn't resolve. The source judged is the spell itself, or, for an ability, the object it is on — by its last known information if it has left (608.2b, 113.7a; the stack object's `source_lki`). Only permanents and players are protected: a card in a graveyard with protection can be targeted (the ability works on the battlefield, 702.16b "A permanent or player"). Protection doesn't stop *your own* spells either ("can't be targeted by spells with the stated quality": anyone's).
- **Damage (702.16e)**: a prevention effect (615.1) in the 614–616 pipeline, `RepKey::Protection { target }`: one per protected permanent or player and event (each protection ability prevents all of it, so one is enough; the others would find nothing left, 616.1f). It prevents *all* of the damage the event would deal (`Event::DamagePrevented`). With other replacement or prevention effects that apply to the same damage (a shield counter, a prevention shield), the affected permanent's controller or the affected player chooses the order (616.1, 616.1e): protection first leaves the shield counter on. Because it is a prevention effect like the others, a future "damage can't be prevented" (not built: the engine has no such effect yet) will turn it off with them. The source is judged as the damage would be dealt; one that has left by its last known characteristics, carried on the damage event (`Proposed::Damage::source_lki`).
- **Prevention is not removal from combat (506.4, 506.4a):** a creature that gains protection after blocks stays blocked and blocking; damage assignment ignores protection (702.19b example: lethal damage must still be assigned to a protected blocker before any tramples over).
- **Auras (702.16c) and Equipment (702.16d)**: a state-based action — an Aura with the quality attached to a protected permanent goes to its owner's graveyard (704.5m), Equipment with it becomes unattached and stays (704.5n). This is in addition to the enchant check (which reads `describes`, so hexproof and shroud don't make Auras fall off). Attaching is refused the same way (701.3a–b, 301.5b): equip, "attach", an Aura entering attached (303.4f–g: a protected permanent is not a legal choice; with no legal choice it doesn't enter). An Aura spell can't target a protected permanent anyway (702.16b). Players can't be enchanted in this engine yet.
- **Blocking (702.16f)**: a restriction (509.1b) on each pair, in `frames::combat::can_block`, which the declaration rules (D-094) use for every pair — so the options offered stay exact. It is about *attacking* creatures with protection only: a creature with protection may block a creature of that quality.
- **What protection doesn't do:** it doesn't stop effects that don't target and deal no damage — a "destroy all creatures" destroys a protected creature, a "each player sacrifices" still has it sacrificed, a "-2/-2 to all creatures" still applies; and lifelink or deathtouch need damage to be dealt, so prevented damage gives neither.
- **"Protection from everything" (702.16j)** says nothing more than that list: no exception is carved out of it; it is judged like any quality that every source has. (It also stops its own controller's spells and abilities from targeting it, and stops its own Auras.)
- **Players (702.16b, c, e, j, k):** `PlayerRule::Protection(Quality)` read through `engine_core::players` like hexproof (702.11c): can't be targeted, damage prevented. ("You gain protection from everything until your next turn": a lasting effect carrying the rule.)
- **Gained for a while** ("target creature gains protection from the color of your choice until end of turn", 611.2c: it modifies the creature's abilities, so the set is fixed as it begins): a one-shot continuous effect `AddKeywords([Protection(…)])` in layer 6 (613.1f) — so a later "loses all abilities" removes it and an earlier one doesn't.
- **Not built (named blockers):** "this effect doesn't remove [Auras]" (702.16n, 702.16p: Black Ward, Floating Shield's static, Benevolent Blessing), names as qualities, mana values, "from the chosen player", "from creatures that aren't Spirits"-style compound qualities, choices other than a color, players being enchanted.
