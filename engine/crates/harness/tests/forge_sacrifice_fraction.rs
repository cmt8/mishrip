//! D-2499. CR 107.1a, 603.3d, 608.2b,h, 701.9a, 701.17a and 701.21a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MAGE: &str = "Test Wheat Mage";
const ROCK: &str = "Test Wheat Stone";
const SAFE: &str = "Test Wheat Bell";
const KILL: &str = "Test Wheat Fall";
const WATCH: &str = "Name:Test Wheat Mage\nManaCost:0\nTypes:Creature Wizard\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hand | TriggerDescription$ Text.\n\
SVar:Hand:DB$ Discard | ValidTgts$ Opponent | NumCards$ Hands | Mode$ TgtChoose\nSVar:Hands:TargetedPlayer$CardsInHand/HalfDown\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Mill | TriggerDescription$ Text.\n\
SVar:Mill:DB$ Mill | Defined$ TriggeredDefendingPlayer | NumCards$ Deck\nSVar:Deck:TriggeredDefendingPlayer$CardsInLibrary/HalfDown\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Field | TriggerDescription$ Text.\n\
SVar:Field:DB$ Sacrifice | ValidTgts$ Opponent | Amount$ Board | SacValid$ Permanent.nonLand | Mode$ TgtChoose\nSVar:Board:Count$Valid Permanent.nonLand+TargetedPlayerCtrl/HalfDown\nOracle:Text.";
const STONE: &str = "Name:Test Wheat Stone\nManaCost:0\nTypes:Artifact\nK:Flash\nOracle:Flash";
const BELL: &str = "Name:Test Wheat Bell\nManaCost:0\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Wheat Field\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const FALL: &str = "Name:Test Wheat Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[WATCH, STONE, BELL, LAND, FALL], &[]),
        2499,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    sc.card(A, Hand, KILL);
    sc
}
#[test]
fn the_target_counts_all_nonlands_but_chooses_only_eligible_ones() {
    let mut sc = scene();
    let mage = sc.card(A, Battlefield, MAGE);
    let safe = sc.card(B, Battlefield, SAFE);
    let land = sc.card(B, Battlefield, "Test Wheat Field");
    sc.cards(B, Battlefield, &[ROCK, ROCK, "Forest"]);
    sc.card(B, Hand, ROCK);
    sc.cards(C, Battlefield, &[ROCK; 5]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(mage)).join(" ");
    assert!(
        text.contains("target opponent discards half the cards in their hand, rounded down"),
        "{text}"
    );
    assert!(
        text.contains("defending player mills half their library, rounded down"),
        "{text}"
    );
    assert!(
        text.contains("half the nonland permanents they control, rounded down"),
        "{text}"
    );
    s.cast(KILL).target_object(mage).pass_all().target_player(B);
    s.pass().cast(ROCK).pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.options().len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 2])).keep_graveyard_order();
        assert!(g.st.still_there(safe) && g.st.still_there(land));
        assert_eq!(g.st.zones.graveyards[B.index()].len(), 2);
        assert!(g.st.zones.graveyards[C.index()].is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_odd_group_rounds_down_and_one_nonland_requires_none() {
    for n in [1, 3] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, MAGE);
        sc.cards(B, Battlefield, &vec![ROCK; n]);
        let mut s = Script::new(sc.build());
        s.cast(KILL)
            .target_object(id)
            .pass_all()
            .target_player(B)
            .pass_all();
        if n == 3 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            s.respond(Response::Pick(vec![1]));
        }
        assert_eq!(s.st.zones.graveyards[B.index()].len(), n / 2);
    }
}
#[test]
fn entry_and_attack_use_their_own_zones_and_recipients() {
    let mut sc = scene();
    sc.card(A, Hand, MAGE);
    sc.cards(B, Hand, &["Forest"; 5]);
    let mut s = Script::new(sc.build());
    s.cast(MAGE).pass_all().target_player(B).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.st.zones.hands[B.index()].len(), 3);
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, MAGE);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: C,
            }
        })
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.zones.graveyards[C.index()].len(), 3);
    assert!(s.st.zones.graveyards[B.index()].is_empty());
}
#[test]
fn incompatible_sacrifice_groups_and_ambiguous_counts_are_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("SacValid$ Permanent.nonLand", "SacValid$ Creature"),
        WATCH.replace(
            "ValidTgts$ Opponent | Amount",
            "ValidTgts$ Opponent | TargetMax$ 2 | Amount",
        ),
        WATCH.replace(
            "nonLand+TargetedPlayerCtrl",
            "nonLand+Other+TargetedPlayerCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
