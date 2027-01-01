//! D-865. See docs/rules-notes/d865-exile-and-plot.md.
use card_model::{AbilityId, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    objects::SpecialExile,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Test Mist Courier";
const SPELL: &str = "Test Spark Drink";
const BIRD: &str = "Name:Test Mist Courier\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | TriggerDescription$ Text.\n\
 SVar:Hide:DB$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | TgtZone$ Stack | Origin$ Stack | Destination$ Exile | RememberChanged$ True | SubAbility$ Mark\n\
 SVar:Mark:DB$ AlterAttribute | Defined$ Remembered | Attributes$ Plotted | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 S:Mode$ RaiseCost | Activator$ Opponent | ValidCard$ Card.wasCastFromGraveyard,Card.wasCastFromExile | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
const DRINK: &str = "Name:Test Spark Drink\nManaCost:0\nTypes:Instant\n\
 R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\n\
 A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Twin Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Bronze Recall\nManaCost:0\nTypes:Instant\nK:Flashback:G\n\
 A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.\\nFlashback {G}";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![BIRD, DRINK, COPY, RECALL];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        865,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}
fn next_main(s: &mut Script) {
    let start = s.st.turn.turn_number;
    for _ in 0..100 {
        if s.st.turn.turn_number > start
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("never reached next main")
}
fn interrupt(s: &mut Script, spell: ObjectId) {
    if s.who() == A {
        s.pass();
    }
    s.cast(WATCH).pass_all().target_object(spell).pass_all();
}

// CR 601.2f, 702.170c,d (2026-11-06).
#[test]
fn an_uncounterable_instant_can_be_exiled_then_cast_only_later_with_tax() {
    for lands in [1, 2] {
        let mut sc = scene(&[]);
        sc.cards(A, Battlefield, &vec!["Island"; lands]);
        sc.card(A, Hand, SPELL);
        let bird = sc.card(B, Hand, WATCH);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(bird)).join(" ");
        assert!(
            text.contains("exile target spell")
                && text.contains("becomes plotted")
                && text.contains("your opponents cast from graveyards or from exile cost {2}"),
            "{text}"
        );
        s.cast(SPELL);
        let original = s.st.stack[0].id;
        interrupt(&mut s, original);
        let card = s.find(A, Exile, SPELL).unwrap();
        assert_ne!(card, original);
        assert_eq!(
            s.st.object(card).special_exile,
            Some(SpecialExile::Plotted {
                turn: s.st.turn.turn_number
            })
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::Plotted{object} if *object==card)),
            1
        );
        assert!(!s.can_cast_with(SPELL));
        assert_eq!(s.st.player(A).life, 40);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        next_main(&mut s);
        assert_eq!(s.can_cast_with(SPELL), lands == 2);
        assert!(!s.can_cast(SPELL));
        if lands == 2 {
            s.cast_with(SPELL).pay();
            assert_eq!(s.st.stack[0].alt, Some(AbilityId::PLOTTED));
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 2);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 41);
            let card = s.find(A, Graveyard, SPELL).unwrap();
            assert_eq!(s.st.object(card).special_exile, None);
        }
    }
}

// CR 707.10, 704.5e.
#[test]
fn a_spell_copy_leaves_no_plotted_card_or_trigger() {
    let mut sc = scene(&[]);
    sc.cards(A, Hand, &[SPELL, "Test Twin Echo"]);
    sc.card(B, Hand, WATCH);
    let mut s = Script::new(sc.build());
    s.cast(SPELL);
    let original = s.st.stack[0].id;
    s.cast("Test Twin Echo").target_object(original).pass_all();
    let copy = s.st.stack.last().unwrap().id;
    assert_ne!(copy, original);
    interrupt(&mut s, copy);
    assert_eq!(s.count(|e| matches!(e, Event::Plotted { .. })), 0);
    assert!(s.find(A, Exile, SPELL).is_none());
    assert_eq!(s.st.stack[0].id, original);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

// CR 601.2a,f, 702.34. Check origin and controller at proposal and payment.
#[test]
fn flashback_and_hand_casts_have_distinct_costs() {
    for (owner, lands, fee) in [(A, 1, 0), (B, 2, 2), (B, 3, 2)] {
        let mut sc = scene(&[]);
        sc.card(owner, Battlefield, WATCH);
        sc.card(A, Hand, "Test Bronze Recall");
        sc.card(A, Graveyard, "Test Bronze Recall");
        sc.cards(A, Battlefield, &vec!["Forest"; lands]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Bronze Recall"), lands as u32 > fee);
        s.cast("Test Bronze Recall").pass_all();
        if lands as u32 > fee {
            s.cast_with("Test Bronze Recall").pay();
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), fee + 1);
        }
    }
}

#[test]
fn reject_other_zone_lists_remembered_sets_and_attributes() {
    for bad in [
        BIRD.replace("wasCastFromGraveyard", "wasCastFromHand"),
        BIRD.replace("Attributes$ Plotted", "Attributes$ Other"),
        BIRD.replace("Defined$ Remembered", "Defined$ Targeted"),
        BIRD.replace("RememberChanged", "RememberTargets"),
        BIRD.replace("RememberChanged$ True", "RememberChanged$ False"),
        BIRD.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        BIRD.replace(
            "Attributes$ Plotted",
            "Attributes$ Plotted | Condition$ PlayerTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const CACHE: &str = "Name:Test Summer Cabinet\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | TriggerDescription$ Text.\n\
 SVar:Hide:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeType$ Card.nonLand+cmcLE3 | RememberChanged$ True | SubAbility$ Mark\n\
 SVar:Mark:DB$ AlterAttribute | Defined$ Remembered | Attributes$ Plotted | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const WINDOW: &str = "Name:Test Window\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Card.nonLand | ChangeValidDesc$ nonland | DestinationZone$ Exile | DestinationZone2$ Hand | RememberChanged$ True | SubAbility$ Mark | SpellDescription$ Text.\n\
 SVar:Mark:DB$ AlterAttribute | Defined$ Remembered | Attributes$ Plotted | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const DUAL: &str = "Name:Test Evening Door\nManaCost:2\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Dawn Door\nManaCost:4 W\nTypes:Instant\nA:SP$ GainLife | Cost$ 4 W PayLife<2> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

// CR 400.7j, 712.8c, 118.9d. The exiled card lets its owner cast
// either spell face, still paying that face's mandatory additional cost.
#[test]
fn optional_hand_move_and_modal_faces() {
    for choose in [false, true] {
        let mut sc = scene(&[CACHE, DUAL]);
        sc.card(A, Hand, "Test Summer Cabinet");
        let card = sc.card(A, Hand, "Test Evening Door");
        let mut s = Script::new(sc.build());
        s.cast("Test Summer Cabinet").pass_all().pass_all();
        if !choose {
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.count(|e| matches!(e, Event::Plotted { .. })), 0);
            assert_eq!(s.find(A, Hand, "Test Evening Door"), Some(card));
            continue;
        }
        s.pick("plot this card", |_, o| *o == OptionDesc::Card { card });
        let exiled = s.find(A, Exile, "Test Evening Door").unwrap();
        assert!(!s.can_cast_with("Test Evening Door"));
        next_main(&mut s);
        assert!(s.has(|_,o|matches!(o,OptionDesc::CastWith{card,face:0,ability:AbilityId::PLOTTED} if *card==exiled)));
        s.pick("back",|_,o|matches!(o,OptionDesc::CastWith{card,face:1,ability:AbilityId::PLOTTED} if *card==exiled));
        assert_eq!(s.st.player(A).life, 38);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
}

// CR 400.7j, 608.2. Plot only the chosen card. Put the rest into hand.
#[test]
fn a_library_choice_marks_one_exile_and_no_other_card() {
    for choose in [false, true] {
        let mut sc = scene(&[WINDOW]);
        sc.card(A, Hand, "Test Window");
        let card = sc.card(A, Library, SPELL);
        let mut s = Script::new(sc.build());
        s.cast("Test Window").pass_all();
        if choose {
            s.pick("plot one", |_, o| *o == OptionDesc::Card { card });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Plotted { .. })),
            usize::from(choose)
        );
        assert_eq!(s.find(A, Exile, SPELL).is_some(), choose);
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            if choose { 2 } else { 3 }
        );
    }
}

// CR 603.2, 702.170. Becoming plotted triggers even without a plot
// action. The printed plot cost grants no second cast option.
#[test]
fn a_card_with_a_plot_ability_triggers_and_has_one_cast_option() {
    let bloom = "Name:Test Secret Bloom\nManaCost:2 G\nTypes:Creature Plant\nPT:1/1\nK:Plot:G\n\
     T:Mode$ BecomesPlotted | ValidCard$ Card.Self | TriggerZones$ Exile | Execute$ Read | TriggerDescription$ Text.\n\
     SVar:Read:DB$ Draw\nOracle:When this card becomes plotted, draw a card.\\nPlot {G}";
    let mut sc = scene(&[CACHE, bloom]);
    sc.card(A, Hand, "Test Summer Cabinet");
    let card = sc.card(A, Hand, "Test Secret Bloom");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Plot { .. })));
    s.cast("Test Summer Cabinet").pass_all().pass_all();
    s.pick("exile", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Island").is_some());
    next_main(&mut s);
    let exiled = s.find(A, Exile, "Test Secret Bloom").unwrap();
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::CastWith{card,..} if *card==exiled))
            .count(),
        1
    );
    s.cast_with("Test Secret Bloom").pass_all();
    assert!(s.find(A, Battlefield, "Test Secret Bloom").is_some());
}
