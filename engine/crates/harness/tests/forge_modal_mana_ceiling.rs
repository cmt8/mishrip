//! D-1011. Announce a payable X before choosing targets.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Violet Path";
const MODES: &str = "Name:Test Violet Path
ManaCost:X G
Types:Instant
A:SP$ Charm | Choices$ Banish,Dust,Life,Restore | CharmNum$ 2 | Announce$ X
SVar:Banish:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.cmcLEX
SVar:Dust:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | TargetMin$ 0 | TargetMax$ X | ValidTgts$ Card
SVar:Life:DB$ GainLife | LifeAmount$ 3 | Defined$ You
SVar:Restore:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn+cmcLEX
SVar:X:Count$xPaid
Oracle:Text.";
const ONE: &str = "Name:Test Runlet\nManaCost:G\nTypes:Creature Rat\nPT:1/1\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Wick\nManaCost:2\nTypes:Creature Ox\nPT:2/2\nOracle:";
const THREE: &str = "Name:Test Dustwing\nManaCost:3\nTypes:Creature Bat\nPT:2/2\nOracle:";
const TAXED: &str = "Name:Test Goldwing\nManaCost:0\nTypes:Creature Bat\nPT:1/1\nS:Mode$ RaiseCost | Activator$ Opponent | ValidTarget$ Card.Self | Type$ Spell | Amount$ 3 | Description$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Violet Path
ManaCost:X G
Types:Instant
A:SP$ ChangeZone | Announce$ Exiled | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.cmcLEX,Artifact.cmcLEX
S:Mode$ RaiseCost | Type$ Spell | EffectZone$ All | ValidCard$ Card.Self | Cost$ ExileFromHand<N/Card.Green/green card>
S:Mode$ ReduceCost | Type$ Spell | EffectZone$ All | ValidCard$ Card.Self | Relative$ True | Secondary$ True | Amount$ Fewer
SVar:X:Count$xPaid
SVar:N:SVar$Exiled
SVar:Fewer:SVar$N/Times.3
SVar:Exiled:Number$0
Oracle:Text.";
fn scene(card: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, ONE, TWO, THREE, TAXED], &[]),
        1011,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::Target{target:Target::Object(i)} if *i==id))
}
#[test]
fn cr_601_2_x_is_high_enough_and_each_graveyard_card_is_distinct() {
    let mut sc = scene(MODES, 4);
    let two = sc.card(B, Battlefield, "Test Wick");
    let three = sc.card(A, Battlefield, "Test Dustwing");
    let old = sc.card(B, Graveyard, "Test Dustwing");
    let land = sc.card(A, Graveyard, "Island");
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("mana value X or less"), "{text}");
    s.cast(NAME).mode(1).mode(0);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 3 });
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(1)).is_err());
    assert_eq!(s.st.state_hash(), before);
    s.x(2);
    assert!(offered(&s, two) && !offered(&s, three));
    s.target_object(two).target_object(old);
    assert!(!offered(&s, old) && offered(&s, land));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.target_object(land).pay().pass_all();
        assert!(g.find(B, Exile, "Test Wick").is_some());
        assert!(g.find(B, Exile, "Test Dustwing").is_some());
        assert!(g.find(A, Exile, "Island").is_some());
        assert!(g.find(A, Graveyard, "Forest").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_700_2_unaffordable_modes_absent_and_zero_optional_targets_are_legal() {
    let mut sc = scene(MODES, 2);
    sc.card(B, Battlefield, "Test Wick");
    sc.card(A, Graveyard, "Test Dustwing");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Mode { index: 1 }, OptionDesc::Mode { index: 2 }]
    );
    s.mode(1).mode(2).x(0).pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(A, Graveyard, "Test Dustwing").is_some());
}
#[test]
fn cr_601_2_two_required_modes_use_the_larger_minimum_and_respect_ownership() {
    let mut sc = scene(MODES, 4);
    let two = sc.card(B, Battlefield, "Test Wick");
    let own = sc.card(A, Graveyard, "Test Dustwing");
    sc.card(B, Graveyard, "Test Runlet");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(0).mode(3);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 3, max: 3 });
    s.x(3).target_object(two);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(own)
        }]
    );
    s.target_object(own).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Dustwing").is_some());
}
#[test]
fn cr_601_2_a_larger_x_can_avoid_the_tax_and_create_a_gap() {
    let mut sc = scene(MODES, 4);
    sc.card(B, Battlefield, "Test Goldwing");
    let three = sc.card(B, Battlefield, "Test Dustwing");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(0).mode(2);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 3 }
        ]
    );
    s.x(3);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(three)
        }]
    );
    s.target_object(three).pay().pass_all();
    assert!(s.find(B, Exile, "Test Dustwing").is_some());
}
#[test]
fn cr_608_2_a_changed_creature_requires_a_legal_target_in_another_mode() {
    for other in [1, 2] {
        let mut sc = scene(MODES, 2);
        let one = sc.card(A, Battlefield, "Test Runlet");
        let two = sc.card(B, Battlefield, "Test Wick");
        let old = sc.card(B, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME).mode(0).mode(other).x(1).target_object(one);
        if other == 1 {
            s.target_object(old);
        }
        s.pay()
            .activate("Test Runlet")
            .target_object(two)
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(chars(&s.st, one).mana_value(), 2);
        assert_eq!(s.find(B, Exile, "Island").is_some(), other == 1);
        // Even the untargeted mode fails if every target is illegal.
        assert_eq!(s.st.player(A).life, 40);
    }
}

#[test]
fn announce_more_than_the_creatures_value_for_a_follow_up() {
    let card = "Name:Test Violet Path
ManaCost:X G
Types:Sorcery
A:SP$ GainControl | ValidTgts$ Creature.cmcLEX | SubAbility$ Echo
SVar:Echo:DB$ CopyPermanent | Defined$ Targeted | ConditionCheckSVar$ X | ConditionSVarCompare$ GE3
SVar:X:Count$xPaid
Oracle:Text.";
    for x in [2, 3] {
        let mut sc = scene(card, 4);
        let two = sc.card(B, Battlefield, "Test Wick");
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).target_object(two).pay().pass_all();
        assert_eq!(chars(&s.st, two).controller, A);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            usize::from(x == 3)
        );
    }
}
#[test]
fn cr_601_2_mana_value_requirement_can_force_a_hand_exile() {
    for extra in [false, true] {
        let mut sc = scene(DISCOUNT, 1);
        let two = sc.card(B, Battlefield, "Test Wick");
        if extra {
            sc.card(A, Hand, "Test Runlet");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), extra);
        if extra {
            s.cast(NAME);
            assert!(!s.has(|_, o| o == &OptionDesc::Decline));
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 3 });
            s.x(2)
                .target_object(two)
                .pay()
                .respond(Response::Pick(vec![0]))
                .pass_all();
            assert!(s.find(B, Exile, "Test Wick").is_some());
            assert!(s.find(A, Exile, "Test Runlet").is_some());
        }
    }
}
#[test]
fn temporary_x_describes_the_amount_without_redefining_the_announcement() {
    let card=MODES.replace("DB$ GainLife | LifeAmount$ 3 | Defined$ You","DB$ RemoveCounter | ValidTgts$ Planeswalker.OppCtrl | CounterType$ LOYALTY | CounterNum$ Double\nSVar:Double:SVar$X/Times.2");
    let sc = scene(&card, 4);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("twice X") && !text.contains("X is twice"),
        "{text}"
    );
}
#[test]
fn unsupported_bindings_and_mixed_maxima_stay_blocked() {
    for bad in [
        MODES.replace("ManaCost:X G", "ManaCost:G"),
        MODES.replace("Count$xPaid", "Count$CardPower"),
        MODES.replace("Announce$ X", "Announce$ Y"),
        MODES.replace("TargetMax$ X", "TargetMax$ Y"),
        MODES.replace("Creature.cmcLEX", "Creature.cmcLEX,Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
