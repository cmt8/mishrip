//! D-2108. See docs/rules-notes/d2108-graveyard-mill-permission.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEER: &str = "Test Dredge Dial";
const BIRD: &str = "Test Silt Finch";
const FLARE: &str = "Test Silt Flare";
const DIAL: &str = "Name:Test Dredge Dial\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Card.nonLand+milledThisTurn+YouOwn | MayPlayLimit$ 1 | MayPlay$ True | AffectedZone$ Graveyard | Condition$ PlayerTurn | Description$ Text.\n\
 A:AB$ Mill | Cost$ T | NumCards$ 1 | Defined$ Player | SpellDescription$ Text.\nOracle:Text.";
const FINCH: &str = "Name:Test Silt Finch\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const LIGHT: &str = "Name:Test Silt Flare\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Ash Surge\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 2 | Defined$ Player | SpellDescription$ Text.\nOracle:Each player mills two cards.";
const DUST: &str = "Name:Test Grey Dust\nManaCost:3\nTypes:Enchantment\n\
 R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Shift | Description$ Text.\n\
 SVar:Shift:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Hidden$ True | Destination$ Exile\nOracle:Text.";
fn scene(active: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DIAL, FINCH, LIGHT, MILL, DUST], &[]),
        2108,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Library, &[BIRD, FLARE]);
    }
    sc.cards(A, Graveyard, &[BIRD, FLARE]);
    sc.cards(A, Hand, &["Test Ash Surge", SEER]);
    sc
}
fn mills(g: &mut Script) {
    g.cast("Test Ash Surge").pass_all();
    while g.kind() == ChoiceKind::OrderGraveyard {
        g.respond(Response::Order((0..g.options().len()).collect()));
    }
}
fn choices(g: &Script) -> Vec<ObjectId> {
    g.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
#[test]
fn each_permission_spends_once_and_an_instant_does_not_stay_milled() {
    let mut sc = scene(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &[SEER, "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    assert!(choices(&s).is_empty());
    mills(&mut s);
    let cards = choices(&s);
    assert_eq!(cards.len(), 2);
    for &card in &cards {
        let obj = s.st.object(card);
        assert!(obj.owner == A && obj.arrived.milled);
    }
    s.pick(
        "cast milled instant",
        |s, o| matches!(o,OptionDesc::ZoneCast{card,..} if s.name(*card)==FLARE),
    );
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay().pass_all();
        assert!(choices(g).is_empty());
        g.cast(SEER).pass_all();
        let eligible = choices(g);
        assert_eq!(eligible.len(), 1);
        assert_eq!(g.name(eligible[0]), BIRD);
        g.pick("cast milled bird", |_, o| {
            matches!(o, OptionDesc::ZoneCast { .. })
        })
        .pass_all();
        assert!(g.find(A, Battlefield, BIRD).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn permissions_respect_timing_payment_zone_and_turn() {
    for (active, step, forest, exiled, expected) in [
        (A, Step::End, true, false, 1),
        (A, Step::End, false, false, 0),
        (A, Step::PrecombatMain, false, false, 1),
        (A, Step::PrecombatMain, true, true, 0),
        (B, Step::PrecombatMain, true, false, 0),
    ] {
        let mut sc = scene(active, step);
        sc.card(A, Battlefield, SEER);
        if forest {
            sc.card(A, Battlefield, "Forest");
        }
        if exiled {
            sc.card(B, Battlefield, "Test Grey Dust");
        }
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        mills(&mut s);
        if active == B {
            s.pass();
        }
        assert_eq!(choices(&s).len(), expected);
        if exiled {
            assert!(s.find(A, Exile, BIRD).is_some());
        }
    }
}
#[test]
fn expiry_checks_the_turn_of_the_mill_and_lands_are_never_cast() {
    let mut sc = scene(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &[SEER, "Forest"]);
    sc.card(A, Library, "Island");
    let mut s = Script::new(sc.build());
    s.activate(SEER).pay().pass_all();
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(choices(&s).is_empty());
    mills(&mut s);
    assert_eq!(choices(&s).len(), 2);
    let turn = s.st.turn.turn_number;
    for _ in 0..100 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => {
                s.pass();
            }
        }
    }
    assert!(
        s.st.turn.turn_number > turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
    );
    assert!(choices(&s).is_empty());
}
#[test]
fn keep_scope_limit_and_turn_condition() {
    for bad in [
        DIAL.replace("milledThisTurn", "discardedThisTurn"),
        DIAL.replace("PlayerTurn", "NotPlayerTurn"),
        DIAL.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        DIAL.replace("YouOwn", "OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
