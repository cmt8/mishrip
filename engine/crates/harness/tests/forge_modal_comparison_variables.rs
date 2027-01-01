//! D-1017. Conditional CharmNum through an SVar.
use engine_core::{
    GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ripples";
const TIDE:&str="Name:Test Ripples
ManaCost:X U
Types:Instant
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Limit | Choices$ Give,Sink | AdditionalDescription$ . If you control a commander, you may choose both.
SVar:Give:DB$ Draw | ValidTgts$ Player | NumCards$ X
SVar:Sink:DB$ Mill | ValidTgts$ Player | NumCards$ More
SVar:Limit:Count$Compare Leaders GE1.2.1
SVar:Leaders:Count$Valid Card.IsCommander+YouCtrl
SVar:X:Count$xPaid
SVar:More:Count$xPaid/Twice
Oracle:Text.";
const CHIEF: &str =
    "Name:Test Sea King\nManaCost:U\nTypes:Legendary Creature Merfolk\nPT:2/4\nOracle:";
const RAFT: &str = "Name:Test Raft\nManaCost:2\nTypes:Artifact\nOracle:";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, CHIEF, RAFT], &[]),
        1017,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn a_single_x_can_draw_for_one_player_and_mill_twice_that_many_for_either() {
    for who in [A, B] {
        let mut sc = scene(TIDE);
        sc.commander(A, Battlefield, "Test Sea King");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ");
        assert!(
            text.contains("Target player mills a number of cards equal to twice X"),
            "{text}"
        );
        s.cast(NAME);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 2 });
        s.respond(Response::Pick(vec![0, 1]))
            .x(2)
            .target_player(A)
            .target_player(who)
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert_eq!(s.st.zones.hands[A.index()].len(), 2);
        assert_eq!(
            s.st.zones.graveyards[who.index()].len(),
            if who == A { 5 } else { 4 }
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn an_opposing_commander_does_not_permit_both() {
    let mut sc = scene(TIDE);
    sc.commander(B, Battlefield, "Test Sea King");
    sc.card(A, Battlefield, "Test Sea King");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
    assert_eq!(s.st.state_hash(), before);
    s.mode(1).x(1).target_player(B).pay().pass_all();
    assert_eq!(s.st.zones.graveyards[B.index()].len(), 2);
    assert!(s.st.zones.hands[A.index()].is_empty());
}

#[test]
fn the_other_mode_may_have_zero_or_more_x_limited_targets() {
    let wave = TIDE
        .replace(
            "Draw | ValidTgts$ Player | NumCards$ X",
            "DamageAll | ValidCards$ Creature.withoutFlying | NumDmg$ X",
        )
        .replace(
            "Mill | ValidTgts$ Player | NumCards$ More",
            "Destroy | TargetMin$ 0 | TargetMax$ X | ValidTgts$ Artifact,Enchantment",
        );
    for target in [false, true] {
        let mut sc = scene(&wave);
        let king = sc.commander(A, Battlefield, "Test Sea King");
        let raft = sc.card(B, Battlefield, "Test Raft");
        let mut s = Script::new(sc.build());
        s.cast(NAME).respond(Response::Pick(vec![0, 1])).x(1);
        if target {
            s.target_object(raft);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert_eq!(s.st.object(king).damage_marked, 1);
        assert_eq!(s.find(B, Graveyard, "Test Raft").is_some(), target);
    }
}
#[test]
fn cycles_unknown_amounts_and_bad_branches_remain_unsupported() {
    for bad in [
        "SVar$Limit",
        "Count$xPaid",
        "Count$Compare Leaders GE1.1.2",
        "Count$Compare Missing GE1.2.1",
        "Count$Compare Leaders GE1.3.1",
    ] {
        let card = TIDE.replace("Count$Compare Leaders GE1.2.1", bad);
        assert!(!forge_test_blockers(&card).is_empty(), "{bad}");
    }
}

// D-1521. Both triggers check the controller's hand when announcing modes.
const BAND: &str = "Name:Test Ripples\nManaCost:0\nTypes:Creature Merfolk\nPT:2/2\nK:Haste\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Menu | TriggerDescription$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Menu | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Menu:DB$ Charm | MinCharmNum$ 1 | Choices$ Trade,Friend,Lead | CharmNum$ Count$Hellbent.3.1 | AdditionalDescription$ Text.\n\
SVar:Trade:DB$ Discard | Mode$ TgtChoose | SubAbility$ Draw | SpellDescription$ Text.\n\
SVar:Draw:DB$ Draw\nSVar:Friend:DB$ Token | TokenScript$ test_fry | SpellDescription$ Text.\n\
SVar:Lead:DB$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
const FRY: &str = "Name:Test Fry\nManaCost:no cost\nTypes:Creature Fish\nPT:1/1\nOracle:";

#[test]
fn an_empty_hand_unlocks_three_modes_and_attacking_rechecks_the_hand() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BAND], &[("test_fry", FRY)]),
        1521,
    );
    sc.turn(A, Step::PrecombatMain);
    for who in [A, B] {
        sc.library(who, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Forest");
    let mut s = Script::new(sc.build());
    let text =
        card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("no cards in your hand")
            && text.contains("one or more")
            && !text.contains("as you cast"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 3 });
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0, 1, 2])).pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        let fry = g.find(A, Battlefield, "Test Fry").unwrap();
        assert_eq!(engine_core::layers::chars(&g.st, fry).power, Some(2));
        g.pass_all().pass_all();
        g.pick("attack", |_, o| {
            matches!(o, engine_core::OptionDesc::Attack { defender: B, .. })
        });
        assert_eq!(g.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let before = g.st.state_hash();
        assert!(engine_core::step(&mut g.st, Response::Pick(vec![1, 2])).is_err());
        assert_eq!(g.st.state_hash(), before);
        g.mode(2).pass_all();
        assert_eq!(engine_core::layers::chars(&g.st, fry).power, Some(3));
    }
    assert_eq!(harness::save_json(&s.st), harness::save_json(&replay.st));
}

#[test]
fn an_empty_hand_does_not_allow_an_invalid_count() {
    let plain = BAND.replace("Token | TokenScript$ test_fry", "GainLife | LifeAmount$ 3");
    assert!(
        forge_test_blockers(&plain).is_empty(),
        "{:?}",
        forge_test_blockers(&plain)
    );
    for count in ["4.1", "1.2", "0.0", "3.X", "3.1.1"] {
        assert!(
            !forge_test_blockers(&plain.replace("3.1", count)).is_empty(),
            "{count}"
        );
    }
}
