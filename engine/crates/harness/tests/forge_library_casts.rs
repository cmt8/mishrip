//! D-707. See docs/rules-notes/d707-library-casts.md.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPLIT: &str = "Name:Test Ink East\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Ink West\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Test Ink East // Test Ink West";
const X: &str = "Name:Test Ink Pulse\nManaCost:X G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const BEAR: &str = "Name:Test Ink Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";
const CUB: &str = "Name:Test Ink Cub\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const CAT: &str = "Name:Test Ink Cat\nManaCost:3\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FREE: &str = "Name:Test Ink Seed\nManaCost:0\nTypes:Creature Plant\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Ink Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Voice of Light\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Card.wasCastFromYourHand | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reveal | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | Defined$ You | PeekAmount$ N | RememberRevealed$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | ValidZone$ Library | Valid$ Card.nonLand+IsRemembered | ValidSA$ Spell.cmcLEN | WithoutManaCost$ True | Optional$ True | Amount$ 1 | ShowCards$ Card.IsRemembered | ForgetPlayed$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:N:TriggeredSpellAbility$CardManaCostLKI\nOracle:Whenever you cast a spell from your hand, reveal cards. You may cast a spell without paying its mana cost.";
const EQUAL: &str = "Name:Test Balanced Ink\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Reveal | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | PeekAmount$ 1 | NoPeek$ True | RevealOptional$ True | RememberRevealed$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | Defined$ Remembered | ValidSA$ Spell.cmcEQN | WithoutManaCost$ True | Optional$ True | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:N:TriggeredSpellAbility$CardManaCostLKI\nOracle:Whenever an opponent casts a spell, you may reveal a card. You may cast it without paying its mana cost.";
const BELOW: &str = "Name:Test Echo of Light\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | ValidCard$ Card | Execute$ Reveal | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Card | RememberRevealed$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | Defined$ Remembered | ForgetRemembered$ True | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand | ConditionCompare$ EQ1 | ConditionCheckSVar$ High | ConditionSVarCompare$ GTLow | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | NoShuffle$ True | ForgetChanged$ True\n\
SVar:High:TriggeredCard$CardManaCost\nSVar:Low:Remembered$CardManaCost\nOracle:Whenever you cast your first spell each turn, reveal a card. You may cast it without paying its mana cost.";
const KIN: &str = "Name:Test Echo of Nature\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reveal | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Card | RememberRevealed$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | Defined$ Remembered | ValidSA$ Spell | ForgetRemembered$ True | WithoutManaCost$ True | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Creature.sharesCreatureTypeWith Valid Creature.YouCtrl | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | ForgetChanged$ True\nOracle:At the beginning of your upkeep, reveal a card. You may cast it without paying its mana cost.";
const PEEK: &str = "Name:Test Ink Lens\nManaCost:0\nTypes:Artifact\n\
A:AB$ PeekAndReveal | Cost$ T | Defined$ You | PeekAmount$ 2 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Offer | SpellDescription$ Text.\n\
SVar:Offer:DB$ Play | ValidZone$ Library | Valid$ Card.IsRemembered | ValidSA$ Spell | Controller$ You | WithoutManaCost$ True | Optional$ True | Amount$ 1 | ForgetPlayed$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn cube() -> String {
    PEEK.replace("A:AB$ PeekAndReveal | Cost$ T |", "T:Mode$ AttackersDeclared | AttackingPlayer$ You | TriggerZones$ Battlefield | Execute$ Top | TriggerDescription$ Text.\nSVar:Top:DB$ PeekAndReveal |")
        .replace("ValidSA$ Spell |","ValidSA$ Spell.cmcLEN |")
        .replace("Oracle:","SVar:N:Count$Valid Creature.attacking+YouCtrl$GreatestCardPower\nOracle:")
}
fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[X, BEAR, CUB, CAT, FREE, STOP, SPLIT, extra], &[]),
        707,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Forest"; 4]);
    }
    sc
}

#[test]
fn cr_608_2h_the_countered_triggering_spell_supplies_x_and_only_remaining_cards_go_to_bottom() {
    let mut sc = scene(SUN);
    let src = sc.card(A, Battlefield, "Test Voice of Light");
    sc.card(A, Hand, "Test Ink Pulse");
    sc.card(B, Hand, "Test Ink Stop");
    let cat = sc.card(A, Library, "Test Ink Cat");
    let cub = sc.card(A, Library, "Test Ink Cub");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("that spell's mana value") && words.contains("mana value X or less"),
        "{words}"
    );
    s.cast("Test Ink Pulse")
        .x(1)
        .pay()
        .pass()
        .cast("Test Ink Stop")
        .target("Test Ink Pulse")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Ink Pulse").is_some());
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: cub }]);
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        assert_eq!(
            seat_view(&s.st, seat)
                .revealed
                .iter()
                .map(|o| o.id)
                .collect::<Vec<_>>(),
            [cub, cat]
        );
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.zones.list(Library, A)[0], cat);
        assert!(!g.st.objects.contains_key(&cub));
        assert!(player_view(&g.st, B).revealed.is_empty());
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Ink Cub").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_601_3e_choose_to_reveal_before_seeing_anything_then_test_the_chosen_spell_face() {
    for accept in [false, true] {
        let mut sc = scene(EQUAL);
        sc.card(B, Battlefield, "Test Balanced Ink");
        sc.card(A, Hand, "Test Ink Cub");
        let top = sc.card(B, Library, BOTH);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Ink Cub").pay().pass_all();
        assert_eq!(s.who(), B);
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        s.pick("optional reveal", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        if accept {
            assert_eq!(s.options().len(), 1);
            assert_eq!(
                s.count(|e| matches!(e,Event::Revealed{cards,..}if cards==&[top])),
                1
            );
            for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
                let mut stream = EventView::new(&start, seat);
                let mut model = knowledge::Model::new(&start, seat);
                for event in &s.events {
                    model.check(event, &stream.redact(std::slice::from_ref(event)));
                }
                let view = seat_view(&s.st, seat);
                model.check_view(&s.st, &view);
                assert_eq!(
                    view.revealed.iter().map(|o| o.id).collect::<Vec<_>>(),
                    [top]
                );
            }
            let mut declined = Script::new(load_json(&save_json(&s.st)).unwrap());
            declined.respond(Response::Pick(vec![]));
            assert_eq!(declined.st.zones.list(Library, B).last(), Some(&top));
            assert!(player_view(&declined.st, A).revealed.is_empty());
            s.cast_face("Test Ink West").pass_all();
            assert_eq!(s.st.player(B).life, 45);
        } else {
            assert_eq!(s.st.zones.list(Library, B).last(), Some(&top));
            assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        }
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn cr_608_2g_only_lesser_spells_can_be_cast_and_every_declined_card_goes_to_hand() {
    for name in ["Test Ink Bear", "Test Ink Cub", "Test Ink Cat", "Swamp"] {
        let mut sc = scene(BELOW);
        sc.card(A, Battlefield, "Test Echo of Light");
        sc.card(A, Hand, "Test Ink Cub");
        sc.card(A, Library, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Ink Cub").pay().pass_all();
        if name == "Test Ink Bear" {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.find(A, Hand, name).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    }
}
#[test]
fn cr_205_3_only_a_shared_creature_type_allows_a_cast() {
    for name in ["Test Ink Bear", "Test Ink Cat", "Swamp"] {
        let mut sc = scene(KIN);
        sc.turn(B, Step::End);
        sc.card(A, Battlefield, "Test Echo of Nature");
        sc.card(A, Battlefield, "Test Ink Cub");
        let top = sc.card(A, Library, name);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if name == "Test Ink Bear" {
            assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.zones.list(Library, A)[0], top);
    }
}
#[test]
fn cr_701_20e_private_look_has_the_same_observable_decision_with_no_playable_card() {
    let mut previous = None;
    for name in ["Test Ink Cat", "Forest"] {
        let mut sc = scene(PEEK);
        sc.card(A, Battlefield, "Test Ink Lens");
        let rest = sc.cards(A, Library, &[name, "Island"]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.activate("Test Ink Lens").pay().pass_all();
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: 0,
                max: usize::from(name == "Test Ink Cat")
            }
        );
        assert_eq!(player_view(&s.st, A).revealed.len(), 2);
        let mid = player_view(&s.st, B);
        assert!(mid.revealed.is_empty());
        s.respond(Response::Pick(vec![]));
        assert!(
            s.st.zones.list(Library, A)[..2]
                .iter()
                .all(|id| rest.contains(id))
        );
        let mut stream = EventView::new(&start, Seat::Player(B));
        let mut model = knowledge::Model::new(&start, Seat::Player(B));
        let mut seen = Vec::new();
        for event in &s.events {
            let redacted = stream.redact(std::slice::from_ref(event));
            model.check(event, &redacted);
            seen.extend(redacted);
        }
        let after = player_view(&s.st, B);
        model.check_view(&s.st, &after);
        let now = (mid, after, seen);
        if let Some(prior) = previous {
            assert_eq!(prior, now);
        }
        previous = Some(now);
    }
}
#[test]
fn cr_608_2h_maximum_power_uses_only_attacking_creatures() {
    let mut sc = scene(&cube());
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Ink Lens");
    sc.card(A, Battlefield, "Test Ink Cat");
    let attacker = sc.card(A, Battlefield, "Test Ink Bear");
    let fit = sc.card(A, Library, "Test Ink Bear");
    sc.card(A, Library, "Test Ink Cub");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .respond(Response::Pick(vec![]))
        .pick("one attacker", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: fit }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.zones.list(Library, A).len(), 9);
}
#[test]
fn refuse_mismatched_limits_memory_and_destinations() {
    for bad in [
        SUN.replace("Spell.cmcLEN", "Spell.cmcLTN"),
        EQUAL.replace("OptionalDecider$ You | ", ""),
        EQUAL.replace("TriggeredSpellAbility$CardManaCostLKI", "Number$3"),
        BELOW.replace("GTLow", "GELow"),
        KIN.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        PEEK.replace("RandomOrder$ True", "RandomOrder$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1367. An optional reveal in place can compare with a spell without targeting.
const MIRROR:&str="Name:Test Ink Mirror
ManaCost:3
Types:Artifact
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Show | TriggerDescription$ Text.
SVar:Show:DB$ Dig | DigNum$ 1 | Reveal$ True | DestinationZone$ Library | LibraryPosition$ 0 | LibraryPosition2$ 0 | SubAbility$ Stop
SVar:Stop:DB$ Counter | Defined$ TriggeredSpellAbility | ConditionPresent$ Card.cmcEQValue | ConditionDefined$ TriggeredCard | ConditionCompare$ GE1
SVar:Value:Count$TopOfLibraryCMC
Oracle:Whenever an opponent casts a spell, you may reveal your top card. Counter that spell if its mana value matches the revealed card.";
const FAST: &str = "Name:Test Ink Wave\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const SAFE: &str = "Name:Test Ink Seal\nManaCost:0\nTypes:Instant\nR:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:This spell can't be countered. You gain 1 life.";

fn mirror() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MIRROR, X, SPLIT, FREE, CUB, STOP, FAST, SAFE], &[]),
        1367,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Ink Mirror");
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.cards(
        A,
        Hand,
        &["Test Ink Pulse", "Test Ink Seed", "Test Ink Seal"],
    );
    sc.cards(B, Hand, &["Test Ink Stop", "Test Ink Wave"]);
    sc.library(A, "Forest", 5);
    sc
}
#[test]
fn a_choice_precedes_public_reveal_then_compare_announced_x_with_both_split_halves() {
    for (x, reveal) in [(2, true), (2, false), (1, true)] {
        let mut sc = mirror();
        let top = sc.card(B, Library, BOTH);
        let mut s = Script::new(sc.build());
        let src = s.find(B, Battlefield, "Test Ink Mirror").unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("you may reveal the top card of your library")
                && words.contains("counter that spell"),
            "{words}"
        );
        s.cast("Test Ink Pulse").x(x).pay().pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. } | Event::LookedAt { .. })),
            0
        );
        assert!(player_view(&s.st, B).revealed.is_empty());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("reveal", |_, o| {
                *o == if reveal {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(
                g.count(|e| matches!(e,Event::Revealed{player:B,cards}if cards==&[top])),
                usize::from(reveal)
            );
            assert_eq!(g.st.zones.list(Library, B).last(), Some(&top));
            assert!(player_view(&g.st, A).revealed.is_empty());
            assert_eq!(
                g.find(A, Graveyard, "Test Ink Pulse").is_some(),
                x == 2 && reveal
            );
            assert_eq!(g.st.stack.is_empty(), x == 2 && reveal);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_current_top_card_is_revealed_even_if_the_spell_is_already_gone() {
    for counter in [false, true] {
        let mut sc = mirror();
        let first = sc.card(B, Library, "Test Ink Cub");
        let second = sc.card(B, Library, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Ink Pulse").x(1).pay().pass();
        if counter {
            s.cast("Test Ink Stop").target("Test Ink Pulse").pay();
        } else {
            s.cast("Test Ink Wave").pay();
        }
        s.pass_all().pass_all();
        s.pick("reveal", |_, o| *o == OptionDesc::Accept);
        let expected = if counter { second } else { first };
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..}if cards==&[expected])),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
        assert!(s.find(A, Graveyard, "Test Ink Pulse").is_some());
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn no_zero_match_from_an_empty_library_and_no_override_of_a_counter_prohibition() {
    for empty in [false, true] {
        let mut sc = mirror();
        if !empty {
            sc.card(B, Library, "Forest");
        }
        let spell = if empty {
            "Test Ink Seed"
        } else {
            "Test Ink Seal"
        };
        let mut s = Script::new(sc.build());
        s.cast(spell).pay().pass_all();
        if !empty {
            s.pick("reveal", |_, o| *o == OptionDesc::Accept);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(!empty)
        );
        assert!(s.find(A, Stack, spell).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    }
}

#[test]
fn reject_nonmatching_conditions_and_top_card_movements() {
    for card in [
        MIRROR.replace("TopOfLibraryCMC", "CardManaCost"),
        MIRROR.replace("OptionalDecider$ You | ", ""),
        MIRROR.replace("LibraryPosition$ 0", "LibraryPosition$ -1"),
        MIRROR.replace("DigNum$ 1", "DigNum$ 2"),
        MIRROR.replace("cmcEQValue", "cmcLEValue"),
        MIRROR.replace("Reveal$ True", "Reveal$ False"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-1852. Count permanents when resolving the private look.
fn counted_look() -> String {
    PEEK.replace("Types:Artifact", "Types:Artifact Clue")
        .replace("Cost$ T |", "Cost$ 1 T |")
        .replace("PeekAmount$ 2", "PeekAmount$ Amount")
        .replace("ValidSA$ Spell |", "ValidSA$ Spell.cmcLE2 |")
        .replace("Oracle:", "SVar:Amount:Count$Valid Clue.YouCtrl\nOracle:")
}

#[test]
fn cr_608_2h_count_only_your_clues_and_check_the_chosen_spell_face() {
    for cast in [true, false] {
        let mut sc = scene(&counted_look());
        let lens = sc.card(A, Battlefield, "Test Ink Lens");
        sc.card(A, Battlefield, "Test Ink Lens");
        sc.card(B, Battlefield, "Test Ink Lens");
        let unseen = sc.card(A, Library, "Test Ink Bear");
        let high = sc.card(A, Library, "Test Ink Cat");
        let split = sc.card(A, Library, BOTH);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(lens)).join(" ");
        assert!(
            text.contains("number of Clues you control") && text.contains("mana value 2 or less"),
            "{text}"
        );
        s.activate("Test Ink Lens").pay().pass_all();
        assert_eq!(s.options().len(), 2);
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::CastFace{card,..} if *card==split))
        );
        assert_eq!(player_view(&s.st, A).revealed.len(), 2);
        for seat in [Seat::Player(B), Seat::Spectator] {
            assert!(seat_view(&s.st, seat).revealed.is_empty());
        }
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if !cast {
                g.respond(Response::Pick(vec![]));
            }
            if cast {
                g.cast_face("Test Ink West");
                assert_eq!(g.st.stack.len(), 1);
                g.pass_all();
                assert_eq!(g.st.player(A).life, 45);
            }
            let lib = g.st.zones.list(Library, A);
            assert_eq!(lib.last(), Some(&unseen));
            assert!(lib[..if cast { 1 } else { 2 }].contains(&high));
            assert_eq!(lib.contains(&split), !cast);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_608_2h_recount_after_costs_and_allow_no_play_without_disclosure() {
    for keep in [true, false] {
        let mut sc = scene(&counted_look().replace("1 T |", "1 Sac<1/CARDNAME> |"));
        sc.card(A, Battlefield, "Test Ink Lens");
        if keep {
            sc.card(A, Battlefield, "Test Ink Lens");
        }
        let high = sc.card(A, Library, "Test Ink Cat");
        let mut s = Script::new(sc.build());
        s.activate("Test Ink Lens").pay().pass_all();
        if keep {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 0 });
            assert!(player_view(&s.st, B).revealed.is_empty());
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.zones.list(Library, A)[0], high);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.zones.list(Library, A).last(), Some(&high));
            assert_eq!(s.count(|e| matches!(e, Event::LookedAt { .. })), 0);
        }
    }
}

#[test]
fn counted_look_rejects_wrong_count_spell_bound_or_rest() {
    for bad in [
        counted_look().replace("Clue.YouCtrl", "Clue.OppCtrl"),
        counted_look().replace("Clue.YouCtrl", "Clue.YouCtrl+untapped"),
        counted_look().replace("cmcLE2", "cmcLT2"),
        counted_look().replace("cmcLE2", "cmcLEAmount"),
        counted_look().replace("RandomOrder$ True", "RandomOrder$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2239. A spell choice among all the cards, including a modal
// back that is a spell. The remaining library cards stay private.
fn private_group_cast() -> String {
    PEEK.replace(
        "Valid$ Card.IsRemembered |",
        "Valid$ Card.IsRemembered+nonLand |",
    )
    .replace("PeekAmount$ 2", "PeekAmount$ 4")
    .replace(
        "Oracle:Text.",
        "Oracle:You may cast a spell from among these cards.",
    )
}

#[test]
fn private_group_cast_checks_each_face_and_replays_the_random_remainder() {
    let modal = "Name:Test Ink Coast\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ink Sunset\nManaCost:6 R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let look = private_group_cast();
    assert_eq!(forge_test_blockers(&look), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&look, modal, X], &[]),
        2239,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Ink Lens");
    let unseen = sc.card(A, Library, "Plains");
    let cards = sc.cards(
        A,
        Library,
        &["Forest", "Island", "Test Ink Pulse", "Test Ink Coast"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Ink Lens").pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|_, o| matches!(o,OptionDesc::CastFace{card,face:1} if *card==cards[3])));
    assert_eq!(player_view(&s.st, A).revealed.len(), 4);
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.cast_face("Test Ink Sunset");
        assert_eq!(game.st.stack.len(), 1);
        assert_eq!(
            game.count(
                |e| matches!(e,Event::ZoneChange {old,from:Library,to:Stack,..} if *old==cards[3])
            ),
            1
        );
        assert_eq!(game.st.zones.list(Library, A).last(), Some(&unseen));
        assert!(
            game.st.zones.list(Library, A)[..3]
                .iter()
                .all(|id| cards[..3].contains(id))
        );
        game.pass_all();
        assert_eq!(game.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn private_group_cast_decline_bottoms_every_card_and_does_not_grant_later_access() {
    let lens = private_group_cast();
    let mut sc = scene(&lens);
    sc.card(A, Battlefield, "Test Ink Lens");
    let cards = sc.cards(
        A,
        Library,
        &[BOTH, "Test Ink Pulse", "Mountain", "Test Ink Cub"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Ink Lens").pay().pass_all();
    s.respond(Response::Pick(vec![]));
    assert!(
        s.st.zones.list(Library, A)[..4]
            .iter()
            .all(|id| cards.contains(id))
    );
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast("Test Ink Cub"));
}
#[test]
fn private_group_cast_keeps_the_eligibility_and_remainder_contract() {
    let lens = private_group_cast();
    for bad in [
        lens.replace(
            "cast a spell from among",
            "choose a nonland card from among",
        ),
        lens.replace("Card.IsRemembered+nonLand", "Card.IsRemembered+Creature"),
        lens.replace("RandomOrder$ True", "RandomOrder$ False"),
        lens.replace("ValidSA$ Spell", "ValidSA$ Spell.cmcLE2"),
        lens.replace("ForgetPlayed$ True", "ForgetPlayed$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2710. An attack trigger compares the spell face against its source.
fn dragon() -> String {
    PEEK.replace("Types:Artifact","Types:Creature Dragon\nPT:1/4")
        .replace("A:AB$ PeekAndReveal | Cost$ T |", "T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\nSVar:Look:DB$ PeekAndReveal |")
        .replace("PeekAmount$ 2","PeekAmount$ 4")
        .replace("ValidSA$ Spell |","ValidSA$ Instant.cmcLEN,Sorcery.cmcLEN |")
        .replace("Oracle:","SVar:N:Count$CardPower\nOracle:")
}
const PUMP: &str = "Name:Test Ink Growth\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Ink Fade\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Ink Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EMPTY: &str = "Name:Test Ink Star\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ADDITIONAL: &str = "Name:Test Ink Price\nManaCost:1\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 1 PayLife<3> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn attack_look(group: &[&str]) -> (Script, Vec<engine_core::ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &dragon(),
                PUMP,
                SHRINK,
                BREAK,
                EMPTY,
                ADDITIONAL,
                SPLIT,
                X,
                FREE,
            ],
            &[],
        ),
        2710,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(B, "Forest", 8);
    sc.card(A, Library, "Plains");
    let seen = sc.cards(A, Library, group);
    sc.cards(
        A,
        Hand,
        &["Test Ink Growth", "Test Ink Fade", "Test Ink Break"],
    );
    let attacker = sc.card(A, Battlefield, "Test Ink Lens");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("instant or sorcery spell") && text.contains("creature's power"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    (s, seen)
}

#[test]
fn compare_each_spell_face_against_current_or_last_known_power() {
    for (grow, kill) in [(false, false), (true, false), (true, true)] {
        let (mut s, cards) = attack_look(&["Forest", "Test Ink Seed", "Test Ink Pulse", BOTH]);
        if grow {
            s.cast("Test Ink Growth").target("Test Ink Lens").pass_all();
        }
        if kill {
            s.cast("Test Ink Break").target("Test Ink Lens").pass_all();
        }
        let before_look = s.st.clone();
        let since = s.events.len();
        s.pass_all();
        assert_eq!(s.options().len(), 2 + usize::from(grow));
        assert_eq!(player_view(&s.st, A).revealed.len(), 4);
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&before_look, seat);
            let mut model = knowledge::Model::new(&before_look, seat);
            for event in &s.events[since..] {
                model.check(event, &stream.redact(std::slice::from_ref(event)));
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert!(view.revealed.is_empty());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.cast_face(if grow {
                "Test Ink West"
            } else {
                "Test Ink East"
            });
            assert_eq!(g.st.stack.len(), 1);
            assert!(player_view(&g.st, A).revealed.is_empty());
            assert_eq!(
                g.name(*g.st.zones.list(Library, A).last().unwrap()),
                "Plains"
            );
            assert!(
                g.st.zones.list(Library, A)[..3]
                    .iter()
                    .all(|id| cards[..3].contains(id))
            );
            g.pass_all();
            assert_eq!(g.st.player(A).life, if grow { 45 } else { 42 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn negative_power_excludes_zero_and_a_decline_bottoms_the_whole_private_group() {
    for shrink in [false, true] {
        let (mut s, cards) =
            attack_look(&["Forest", "Test Ink Seed", "Test Ink Star", "Test Ink Pulse"]);
        if shrink {
            s.cast("Test Ink Fade").target("Test Ink Lens").pass_all();
        }
        s.pass_all();
        assert_eq!(s.options().len(), if shrink { 0 } else { 2 });
        assert_eq!(player_view(&s.st, A).revealed.len(), 4);
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.respond(Response::Pick(vec![]));
        assert!(
            s.st.zones.list(Library, A)[..4]
                .iter()
                .all(|id| cards.contains(id))
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. } | Event::Shuffled { .. })),
            0
        );
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn free_cast_during_combat_requires_additional_costs_and_zero_mana_x() {
    for tax in [true, false] {
        let (mut s, cards) = attack_look(&[
            "Forest",
            "Test Ink Seed",
            "Test Ink Price",
            "Test Ink Pulse",
        ]);
        s.pass_all();
        let card = if tax { cards[2] } else { cards[3] };
        s.pick("free spell", |_, o| *o == OptionDesc::Card { card })
            .pay();
        assert_eq!(s.st.stack.last().unwrap().x, 0);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if tax { 38 } else { 40 });
    }
}

#[test]
fn reject_unpaired_face_filters_changed_source_and_reveals() {
    for bad in [
        dragon().replace("Sorcery.cmcLEN", "Sorcery.cmcLTN"),
        dragon().replace("Instant.cmcLEN", "Instant"),
        dragon().replace("Sorcery.cmcLEN", "Creature.cmcLEN"),
        dragon().replace("Count$CardPower", "Count$CardToughness"),
        dragon().replace("NoReveal$ True", "NoReveal$ False"),
        dragon().replace("PeekAmount$ 4", "PeekAmount$ 0"),
        dragon().replace("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2739. See docs/rules-notes/d2739-revealed-parity.md.
mod odd_card {
    use super::*;
    const BIRD: &str = "Name:Test Amber Bird\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
    SVar:Look:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Card | RememberRevealed$ True | SubAbility$ Offer\n\
    SVar:Offer:DB$ Play | Defined$ Remembered | ForgetRemembered$ True | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Card.cmcOdd | SubAbility$ Instead\n\
    SVar:Instead:DB$ Draw | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ End\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Reveal a card. You may cast it. Otherwise, draw a card.";
    const TALE: &str = "Name:Test Ink Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Ink Flight\nManaCost:2\nTypes:Instant Adventure\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    const CAVE: &str = "Name:Test Ink Cave\nManaCost:2\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ink Cliff\nManaCost:1\nTypes:Artifact\nOracle:";
    const SAND: &str = "Name:Test Ink Sand\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
    const NONE: &str = "Name:Test Ink Trap\nManaCost:1\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    fn fly(top: &[&str], dredge: bool) -> Script {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(
                &[
                    BIRD, SPLIT, TALE, CAVE, BEAR, CUB, SAND, X, ADDITIONAL, NONE,
                ],
                &[],
            ),
            2739,
        );
        sc.turn(A, Step::BeginningOfCombat);
        sc.library(B, "Swamp", 5);
        sc.cards(A, Library, top);
        if dredge {
            sc.card(A, Graveyard, "Test Ink Sand");
        }
        let attacker = sc.card(A, Battlefield, "Test Amber Bird");
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            })
            .pass_all();
        s
    }
    #[test]
    fn split_and_adventure_cards_can_supply_even_spells_after_public_reveal() {
        for (name, face, gain) in [
            (BOTH, "Test Ink West", 5),
            ("Test Ink Owl", "Test Ink Flight", 3),
        ] {
            let mut s = fly(&["Forest", name], false);
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            assert_eq!(s.options().len(), 2);
            assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
            for seat in [Seat::Player(B), Seat::Spectator] {
                assert_eq!(seat_view(&s.st, seat).revealed.len(), 1);
            }
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.cast_face(face).pay().pass_all();
                assert_eq!(g.st.player(A).life, 40 + gain);
                assert!(g.st.zones.list(Hand, A).is_empty());
                assert_eq!(g.st.zones.list(Library, A).len(), 1);
                assert!(player_view(&g.st, B).revealed.is_empty());
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
    #[test]
    fn uncast_outcomes_draw_including_an_even_front_with_an_odd_back_or_an_unavailable_target() {
        for top in [
            "Forest",
            "Test Ink Cub",
            "Test Ink Cave",
            "Test Ink Bear",
            "Test Ink Trap",
        ] {
            let mut s = fly(&[top], false);
            if top == "Test Ink Bear" {
                assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
                s.respond(Response::Pick(vec![]));
            }
            assert!(s.find(A, Hand, top).is_some(), "{top}");
            assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 1);
            assert!(player_view(&s.st, B).revealed.is_empty());
        }
    }
    #[test]
    fn draw_is_replaceable_and_attempted_even_when_nothing_could_be_revealed() {
        let mut s = fly(&["Test Ink Cub"], true);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.pick("dredge", |_, o| {
            matches!(o, OptionDesc::Dredge { n: 1, .. })
        });
        assert!(s.find(A, Hand, "Test Ink Sand").is_some());
        assert!(s.find(A, Graveyard, "Test Ink Cub").is_some());
        assert!(player_view(&s.st, B).revealed.is_empty());
        let s = fly(&[], false);
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. })),
            1
        );
        assert!(s.st.player(A).has_lost);
    }
    #[test]
    fn x_is_zero_and_additional_costs_still_apply() {
        for (card, life) in [("Test Ink Pulse", 40), ("Test Ink Price", 38)] {
            let mut s = fly(&[card], false);
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![0]));
            s.pay();
            assert_eq!(s.st.stack[0].x, 0);
            s.pass_all();
            assert_eq!(s.st.player(A).life, life);
            assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
        }
    }
    #[test]
    fn preserve_card_parity_cast_terms_and_conditional_draw() {
        for bad in [
            BIRD.replace("Card.cmcOdd", "Card.cmcEven"),
            BIRD.replace("PeekAmount$ 1", "PeekAmount$ 2"),
            BIRD.replace("ForgetRemembered$ True", "ForgetRemembered$ False"),
            BIRD.replace("Optional$ True", "Optional$ False"),
            BIRD.replace("ConditionPresent$ Card |", "ConditionPresent$ Creature |"),
            BIRD.replace("DB$ Draw |", "DB$ Draw | NumCards$ 2 |"),
            BIRD.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        ] {
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
}
