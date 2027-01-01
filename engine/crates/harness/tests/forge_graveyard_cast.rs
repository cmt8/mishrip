//! D-469. Invented scripts, see docs/rules-notes/d469-graveyard-cast.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const HOME: &str = "Test Book Warden";
const AWAY: &str = "Test Paper Giant";
const ONE:&str="Name:Test Book Warden
ManaCost:0
Types:Creature Owl
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Open | TriggerDescription$ Text.
SVar:Open:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.YouCtrl | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ReplaceGraveyard$ Exile
Oracle:Text.";
const MANY:&str="Name:Test Paper Giant
ManaCost:0
Types:Creature Giant
PT:3/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Open | TriggerDescription$ Text.
SVar:Open:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.OppCtrl,Sorcery.OppCtrl | TargetMin$ 0 | TargetMax$ N | TargetsForEachPlayer$ True | Amount$ All | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ReplaceGraveyard$ Exile
SVar:N:PlayerCountOpponents$Amount
Oracle:Text.";
const GAIN: &str = "Name:Test Ink Splash\nManaCost:7 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Big Scroll\nManaCost:5 U U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ink Shield\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Paper Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PURGE: &str = "Name:Test Ink Wipe\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Paper Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.inZoneStack | TgtZone$ Stack | Origin$ Stack | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Red Ink\nManaCost:5 R\nTypes:Instant\nA:SP$ Draw | Cost$ 5 R PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:As an additional cost to cast this spell, pay 2 life.\\nDraw a card.";

fn setup(name: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[ONE, MANY, GAIN, DRAW, STOP, BREAK, PURGE, LIFT, PRICE],
            &[],
        ),
        469,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, name);
    sc
}
fn begin(sc: Scenario, name: &str) -> Script {
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, name).unwrap();
    let desc = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        desc.contains("without paying")
            && desc.contains("exile it instead")
            && desc.contains(if name == HOME {
                "your graveyard"
            } else {
                "that player's graveyard"
            }),
        "{desc}"
    );
    s.cast(name).pay().pass_all();
    s
}
fn play(s: &mut Script, id: ObjectId) {
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.pick("free cast", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn the_only_graveyard_target_is_mandatory_but_the_cast_is_optional() {
    for accept in [false, true] {
        let mut sc = setup(HOME);
        sc.card(B, Graveyard, "Test Ink Splash");
        sc.card(A, Graveyard, "Test Big Scroll");
        let card = sc.card(A, Graveyard, "Test Ink Splash");
        let mut s = begin(sc, HOME);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(card)
            }]
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.target_object(card).pass_all();
        if accept {
            play(&mut s, card);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 44);
            assert_eq!(s.st.zones.exile.len(), 1);
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.objects.contains_key(&card));
            assert!(s.st.lasting.is_empty());
        }
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn after_source_departure_only_a_move_to_the_graveyard_is_replaced() {
    for counter in [true, false] {
        let mut sc = setup(HOME);
        let card = sc.card(A, Graveyard, "Test Ink Splash");
        let answer = if counter {
            "Test Ink Shield"
        } else {
            "Test Paper Wind"
        };
        sc.cards(A, Hand, &["Test Paper Cut", answer]);
        let mut s = begin(sc, HOME);
        s.target_object(card)
            .cast("Test Paper Cut")
            .target(HOME)
            .pass_all()
            .pass_all();
        assert!(s.find(A, Graveyard, HOME).is_some());
        play(&mut s, card);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.cast(answer).target("Test Ink Splash").pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.zones.exile.len(), usize::from(counter));
            assert_eq!(g.find(A, Hand, "Test Ink Splash").is_some(), !counter);
            assert!(g.find(A, Graveyard, "Test Ink Splash").is_none());
            assert!(g.find(A, Graveyard, answer).is_some());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn caster_chooses_the_order_and_a_later_spell_can_target_an_earlier_one() {
    let mut sc = setup(AWAY);
    let counter = sc.card(B, Graveyard, "Test Ink Shield");
    let draw = sc.card(D, Graveyard, "Test Big Scroll");
    sc.card(C, Graveyard, "Forest");
    sc.card(A, Graveyard, "Test Ink Splash");
    let mut s = begin(sc, AWAY);
    s.target_object(counter).target_object(draw).pass_all();
    play(&mut s, draw);
    let free_cast = |e: &Event| matches!(e, Event::CastWhileResolving { free: true, .. });
    assert_eq!(s.count(free_cast), 1);
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        // A fresh Script observes events only from the load onward.
        let prior = g.count(free_cast);
        play(g, counter);
        g.target("Test Big Scroll");
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.count(free_cast), prior + 1);
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.zones.exile.len(), 2);
        assert!(g.st.zones.hands[A.index()].is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&again.st));
}
#[test]
fn one_illegal_target_does_not_stop_the_rest_or_waive_additional_costs() {
    let mut sc = setup(AWAY);
    let removed = sc.card(B, Graveyard, "Test Big Scroll");
    let kept = sc.card(C, Graveyard, "Test Red Ink");
    let other = sc.card(D, Graveyard, "Test Ink Splash");
    sc.card(A, Hand, "Test Ink Wipe");
    let mut s = begin(sc, AWAY);
    s.target_object(removed)
        .target_object(kept)
        .target_object(other);
    s.cast("Test Ink Wipe")
        .target_object(removed)
        .pass_all()
        .pass_all();
    assert_eq!(s.options().len(), 2);
    play(&mut s, kept);
    assert_eq!(s.st.player(A).life, 38);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.objects.contains_key(&other));
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn reject_unknown_destinations_target_counts_and_added_instructions() {
    for bad in [
        ONE.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Library"),
        ONE.replace("Optional$ True", "Optional$ False"),
        ONE.replace("Instant.YouCtrl", "Instant.OppCtrl"),
        ONE.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        ONE.replace("TgtZone$ Graveyard", "TgtZone$ Exile"),
        ONE.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
        MANY.replace("Amount$ All", "Amount$ 1"),
        MANY.replace("TargetMin$ 0", "TargetMin$ N"),
        MANY.replace("ValidSA$ Spell", "ValidSA$ Spell.cmcLE3"),
        MANY.replace("Optional$ True", "Optional$ True | SubAbility$ More")
            + "\nSVar:More:DB$ Draw | NumCards$ 1",
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_permanent_that_resolved_is_no_longer_the_recast_spell() {
    let trigger = ONE.replace(
        "Instant.YouCtrl",
        "Artifact.YouCtrl+cmcLE4,Instant.YouCtrl+cmcLE4",
    );
    let artifact =
        "Name:Test Paper Drake\nManaCost:4\nTypes:Artifact Creature Drake\nPT:2/2\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&trigger, artifact, GAIN, BREAK], &[]),
        469,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[HOME, "Test Paper Cut"]);
    sc.card(A, Graveyard, "Test Ink Splash");
    let drake = sc.card(A, Graveyard, "Test Paper Drake");
    let mut s = begin(sc, HOME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(drake)
        }]
    );
    s.target_object(drake).pass_all();
    play(&mut s, drake);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Paper Drake").is_some());
    s.cast("Test Paper Cut")
        .target("Test Paper Drake")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Paper Drake").is_some());
    assert!(s.st.zones.exile.is_empty());
}

// D-1530. Loyalty buys the opportunity to cast. The actual spell
// still has its normal price and can be answered.
const SCRIBE: &str = r#"Name:Test Ember Scribe
ManaCost:1 R R
Types:Legendary Planeswalker Chandra
Loyalty:2
A:AB$ Play | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Instant.YouCtrl+cmcLE3,Sorcery.YouCtrl+cmcLE3 | TgtZone$ Graveyard | ValidSA$ Spell | Optional$ True | ReplaceGraveyard$ Exile | SpellDescription$ Text.
Oracle:[-2]: You may cast target instant or sorcery card with mana value 3 or less from your graveyard. If that spell would be put into your graveyard this turn, exile it instead."#;
const EMBER: &str = "Name:Test Ember Bloom\nManaCost:2 R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
fn scribe() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SCRIBE, EMBER, DRAW, GAIN, STOP, LIFT, PURGE], &[]),
        1530,
    );
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Ember Scribe");
    sc.counters(source, card_model::CounterKind::LOYALTY, 2);
    sc.cards(A, Battlefield, &["Forest", "Forest", "Mountain"]);
    sc.cards(
        A,
        Hand,
        &["Test Ink Shield", "Test Paper Wind", "Test Ink Wipe"],
    );
    sc.cards(
        A,
        Graveyard,
        &["Test Ink Splash", "Test Big Scroll", "Forest"],
    );
    sc.card(B, Graveyard, "Test Ember Bloom");
    let good = sc.card(A, Graveyard, "Test Ember Bloom");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("mana value 3 or less")
            && text.contains("your graveyard this turn")
            && !text.contains("without paying"),
        "{text}"
    );
    s.activate("Test Ember Scribe");
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(good)
        }]
    );
    s.target_object(good);
    assert!(s.find(A, Graveyard, "Test Ember Scribe").is_some());
    (s, good)
}

#[test]
fn loyalty_recast_pays_normal_costs_and_follows_only_the_new_spell() {
    for answer in [None, Some("Test Ink Shield"), Some("Test Paper Wind")] {
        let (mut s, card) = scribe();
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
        let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut again] {
            g.pick("cast", |_, o| *o == OptionDesc::Card { card }).pay();
            assert_eq!(
                g.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
                1
            );
            assert_eq!(g.st.stack.len(), 1);
            assert!(
                g.st.lasting
                    .iter()
                    .any(|e| e.until_end_of_turn && e.about == Some(g.st.stack[0].id))
            );
            if let Some(spell) = answer {
                g.cast(spell).target("Test Ember Bloom");
            }
            g.pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(A).life, if answer.is_none() { 25 } else { 20 });
            let dest = if answer == Some("Test Paper Wind") {
                Hand
            } else {
                Exile
            };
            assert!(g.find(A, dest, "Test Ember Bloom").is_some());
            assert!(g.find(B, Graveyard, "Test Ember Bloom").is_some());
        }
        assert_eq!(s.st.state_hash(), again.st.state_hash());
    }
}
#[test]
fn loyalty_recast_declined_or_with_a_missing_target_creates_no_permission() {
    for remove in [false, true] {
        let (mut s, card) = scribe();
        if remove {
            s.cast("Test Ink Wipe")
                .target_object(card)
                .pass_all()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        } else {
            s.pass_all().respond(Response::Pick(vec![]));
            assert!(s.find(A, Graveyard, "Test Ember Bloom").is_some());
        }
        assert!(s.st.stack.is_empty() && s.st.lasting.is_empty());
    }
}
#[test]
fn loyalty_grant_does_not_imply_other_targets_or_free_casts() {
    assert!(
        forge_test_blockers(SCRIBE).is_empty(),
        "{:?}",
        forge_test_blockers(SCRIBE)
    );
    for (from, to) in [
        ("cmcLE3", "cmcLE4"),
        ("YouCtrl", "OppOwn"),
        ("Optional$ True", "Optional$ True | WithoutManaCost$ True"),
        ("Optional$ True", "Optional$ False"),
        ("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&SCRIBE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn loyalty_checks_mana_value_before_choosing_x_or_an_alternative_cost() {
    let growth = "Name:Test Ash Growth\nManaCost:X R\nTypes:Instant\n\
        S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:";
    for normal in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[SCRIBE, growth], &[]),
            1530,
        );
        sc.turn(A, Step::PrecombatMain);
        let source = sc.card(A, Battlefield, "Test Ember Scribe");
        sc.counters(source, card_model::CounterKind::LOYALTY, 2);
        sc.cards(A, Battlefield, &["Forest", "Forest", "Forest", "Mountain"]);
        let card = sc.card(A, Graveyard, "Test Ash Growth");
        let mut s = Script::new(sc.build());
        s.activate("Test Ember Scribe")
            .target_object(card)
            .pass_all();
        assert_eq!(s.options().len(), 2);
        if normal {
            s.pick("normal", |_, o| *o == OptionDesc::Card { card })
                .x(3)
                .pay();
        } else {
            s.cast_with("Test Ash Growth");
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if normal { 23 } else { 20 });
        assert!(s.find(A, Exile, "Test Ash Growth").is_some());
    }
}

// D-1549. See docs/rules-notes/d1549-graveyard-pair-copies.md.
const PAIR:&str="Name:Test Book Return
ManaCost:X
Types:Sorcery
A:SP$ Pump | ValidTgts$ Instant.YouOwn+cmcLEX | TgtZone$ Graveyard | TargetMin$ 0 | TargetMax$ 1 | RememberObjects$ Targeted | SubAbility$ Next | SpellDescription$ Text.
SVar:Next:DB$ Pump | ValidTgts$ Sorcery.YouOwn+cmcLEX | TgtZone$ Graveyard | TargetMin$ 0 | TargetMax$ 1 | RememberObjects$ Targeted | SubAbility$ Cast
SVar:Cast:DB$ Play | Valid$ Card.IsRemembered | ValidZone$ Graveyard | ValidSA$ Spell | Controller$ You | WithoutManaCost$ True | Optional$ True | Amount$ All | SubAbility$ Twice | ReplaceGraveyard$ Exile
SVar:Twice:DB$ CopySpellAbility | Amount$ 2 | Defined$ ValidStack Spell.IsRemembered | MayChooseTarget$ True | ConditionCheckSVar$ X | ConditionSVarCompare$ GE10 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:You may cast up to one target instant card and/or up to one target sorcery card from your graveyard each with mana value X or less without paying their mana costs. If a spell cast this way would be put into your graveyard this turn, exile it instead. If X is 10 or more, copy each of those spells twice. You may choose new targets for the copies.";
const BEAM: &str = "Name:Test Book Beam\nManaCost:1\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOOD: &str = "Name:Test Book Food\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BONUS:&str="Name:Test Book Mirror
ManaCost:1
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Plus
SVar:Plus:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";
fn books(mirror: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PAIR, BEAM, FOOD, PURGE, BONUS], &[]),
        1549,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Mountain"; 10]);
    sc.card(A, Hand, "Test Book Return");
    sc.card(B, Hand, "Test Ink Wipe");
    if mirror {
        sc.card(A, Battlefield, "Test Book Mirror");
    }
    sc.card(B, Graveyard, "Test Book Beam");
    let beam = sc.card(A, Graveyard, "Test Book Beam");
    let food = sc.card(A, Graveyard, "Test Book Food");
    (Script::new(sc.build()), beam, food)
}

#[test]
fn cast_in_either_order_then_interleave_the_copies_with_separate_targets() {
    for beam_first in [true, false] {
        let (mut s, beam, food) = books(false);
        let card = s.find(A, Hand, "Test Book Return").unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("mana value X or less")
                && text.contains("10 or more")
                && text.contains("twice"),
            "{text}"
        );
        s.cast("Test Book Return")
            .x(10)
            .target_object(beam)
            .target_object(food)
            .pay()
            .pass_all();
        assert_eq!(s.options().len(), 2);
        for id in if beam_first {
            [beam, food]
        } else {
            [food, beam]
        } {
            play(&mut s, id);
            if id == beam {
                s.target_player(B);
            }
        }
        assert_eq!(s.kind(), ChoiceKind::OrderStackCopies);
        let first = s.st.stack[1].id;
        let next = s.st.stack[2].id;
        assert_eq!(
            s.options(),
            [first, first, next, next].map(|card| OptionDesc::Card { card })
        );
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.respond(Response::Order(vec![0, 2, 1, 3]))
                .target_player(A)
                .target_player(B);
            assert_eq!(g.st.stack.len(), 6);
            for i in 2..6 {
                assert_eq!(g.name(g.st.stack[i].id), g.name(g.st.stack[i % 2].id));
            }
            for _ in 0..6 {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, 47);
            assert_eq!(g.st.player(B).life, 36);
            for name in ["Test Book Beam", "Test Book Food"] {
                assert!(g.find(A, Exile, name).is_some());
            }
            assert!(g.find(A, Graveyard, "Test Book Return").is_some());
        }
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 3);
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 4);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        assert_eq!(&s.events[n..], loaded.events);
    }
}

#[test]
fn optional_slots_are_independent_and_only_actual_casts_get_copies() {
    for (x, both, bonus, expected) in [
        (9, false, false, 1),
        (10, false, false, 3),
        (10, true, true, 4),
    ] {
        let (mut s, beam, food) = books(bonus);
        s.cast("Test Book Return").x(x);
        if both {
            s.target_object(beam);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.target_object(food).pay().pass_all();
        play(&mut s, food);
        if both {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), expected);
        for _ in 0..expected {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 40 + 3 * expected as i32);
        assert!(s.find(A, Graveyard, "Test Book Beam").is_some());
        assert!(s.find(A, Exile, "Test Book Food").is_some());
    }
}
#[test]
fn legal_targets_are_checked_again_and_declining_all_means_no_copies() {
    let (mut s, beam, food) = books(false);
    s.cast("Test Book Return")
        .x(10)
        .target_object(beam)
        .target_object(food)
        .pay();
    s.pass()
        .cast("Test Ink Wipe")
        .target_object(beam)
        .pass_all()
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: food }]);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    assert!(s.find(A, Graveyard, "Test Book Food").is_some());
}
#[test]
fn the_announced_x_limits_each_type_separately() {
    let (mut s, beam, _) = books(false);
    s.cast("Test Book Return").x(1);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(beam)
        }]
    );
    s.target_object(beam);
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        assert!(s.options().is_empty());
        s.respond(Response::Pick(vec![]));
    }
    s.pay().pass_all();
    play(&mut s, beam);
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn reject_different_mana_limits_owners_and_copy_counts() {
    for (a, b) in [
        ("Instant.YouOwn", "Instant.OppOwn"),
        ("Sorcery.YouOwn", "Instant.YouOwn"),
        ("cmcLEX", "cmcLTX"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("GE10", "GE9"),
        ("Amount$ 2", "Amount$ 1"),
        ("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        ("Count$xPaid", "Count$Valid Land"),
    ] {
        let bad = PAIR.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn one_split_card_can_fill_both_slots_but_only_be_cast_once() {
    const SPLIT: &str = "Name:Test Book Ink\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Book Paper\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
    for face in 0..=1 {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[PAIR, SPLIT], &[]),
            1550,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Battlefield, &["Mountain"; 3]);
        sc.card(A, Hand, "Test Book Return");
        let id = sc.card(A, Graveyard, "Test Book Ink // Test Book Paper");
        let mut s = Script::new(sc.build());
        s.cast("Test Book Return")
            .x(3)
            .target_object(id)
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.options().len(), 2);
        s.cast_face(if face == 0 {
            "Test Book Ink"
        } else {
            "Test Book Paper"
        });
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 41 + face);
        assert!(
            s.find(A, Exile, "Test Book Ink // Test Book Paper")
                .is_some()
        );
    }
}
