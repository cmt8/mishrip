//! D-1698. See docs/rules-notes/d1698-defender-count.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CART: &str = "Name:Test Valley Cart\nManaCost:2\nTypes:Artifact Vehicle\nPT:2/2\nK:Crew:1\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Look | CheckSVar$ Def | SVarCompare$ GTMe | TriggerDescription$ Text.\n\
    SVar:Def:Count$Valid Land.DefenderCtrl\nSVar:Me:Count$Valid Land.YouCtrl\n\
    SVar:Look:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Mountain.Basic | ChangeNum$ 1 | Tapped$ True\nOracle:Crew 1";
const FOX: &str = "Name:Test Valley Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const RIDGE: &str = "Name:Test Valley Ridge\nManaCost:no cost\nTypes:Land Mountain\nOracle:";
const LIFT: &str = "Name:Test Wind Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Ridge Keeper\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Valley Siege\nManaCost:4\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Valley Champion\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:2/3\nOracle:";
const SIGN: &str = "Name:Test Trail Change\nManaCost:0\nTypes:Artifact\nK:Flash\n\
    T:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\n\
    SVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";

fn attack(target: u8) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CART, FOX, RIDGE, LIFT, WALKER, SIEGE, SIGN], &[]),
        1698,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Library, &["Mountain", "Test Valley Ridge"]);
    sc.cards(A, Hand, &["Test Wind Lift", "Test Trail Change"]);
    sc.card(A, Battlefield, "Forest");
    sc.cards(B, Battlefield, &["Island", "Island"]);
    sc.card(C, Battlefield, "Swamp");
    let walker = sc.card(B, Battlefield, "Test Ridge Keeper");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let battle = sc.card(A, Battlefield, "Test Valley Siege");
    sc.counters(battle, CounterKind::DEFENSE, 4);
    let attacker = sc.card(A, Battlefield, "Test Valley Cart");
    let pilot = sc.card(A, Battlefield, "Test Valley Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("defending player controls more lands than you"),
        "{text}"
    );
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.activate("Test Valley Cart")
        .pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot });
    if s.kind() == ChoiceKind::TapForCost {
        s.pick("done", |_, o| *o == OptionDesc::Decline);
    }
    s.pay().pass_all().pass_all();
    let choice = match target {
        0 => OptionDesc::Attack {
            attacker,
            defender: B,
        },
        1 => OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker: walker,
        },
        2 => OptionDesc::AttackBattle { attacker, battle },
        _ => OptionDesc::Attack {
            attacker,
            defender: C,
        },
    };
    s.pick("attack", |_, o| *o == choice);
    (s, attacker)
}

#[test]
fn cr_508_5_only_the_defender_of_this_attack_matters() {
    let (s, _) = attack(3);
    assert!(
        s.st.stack.is_empty(),
        "C does not control more lands, even though B does"
    );
    for target in 0..3 {
        let (mut s, _) = attack(target);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 1);
        s.pick(
            "basic",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Mountain"),
        );
        let land = s.find(A, Battlefield, "Mountain").unwrap();
        assert!(s.st.object(land).tapped);
    }
}

#[test]
fn cr_603_4_counts_again_on_resolution_even_if_the_attacker_leaves() {
    for lift in ["Island", "Test Valley Cart"] {
        let (mut s, _) = attack(0);
        s.cast("Test Wind Lift")
            .target(lift)
            .pay()
            .pass_all()
            .pass_all();
        if lift == "Island" {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.kind(), ChoiceKind::Priority);
        } else {
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        }
    }
}

#[test]
fn cr_508_7_reselected_defender_survives_removal_without_rewriting_the_attack() {
    let (mut s, attacker) = attack(0);
    s.cast("Test Trail Change")
        .pay()
        .pass_all()
        .target_object(attacker)
        .pass_all()
        .pick("accept", |_, o| *o == OptionDesc::Accept)
        .pick("reselect", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: C,
            }
        });
    s.cast("Test Wind Lift")
        .target_object(attacker)
        .pay()
        .pass_all();
    let combat = s.st.combat.as_ref().unwrap();
    assert!(combat.attackers.is_empty());
    assert_eq!(combat.declared[0].defender, B);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert!(game.st.stack.is_empty());
        assert_eq!(game.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn reject_mixed_sets_or_an_unbound_defender() {
    let shape = CART.replace("Mountain.Basic", "Land.Basic");
    assert!(forge_test_blockers(&shape).is_empty());
    for bad in [
        shape.replace("Land.YouCtrl", "Creature.YouCtrl"),
        shape.replace("Land.DefenderCtrl", "Land.OppCtrl"),
        shape.replace("GTMe", "GEMe"),
        shape.replace("Mode$ Attacks", "Mode$ Blocks"),
        shape.replace("Card.Self", "Creature.Other+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
