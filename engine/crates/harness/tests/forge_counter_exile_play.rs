//! D-1867. A counter-removal outcome feeds a fresh exile group.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mountain Guide";
const GUIDE: &str = "Name:Test Mountain Guide\nManaCost:2\nTypes:Planeswalker Guide\nLoyalty:3\n\
A:AB$ RemoveCounter | Cost$ AddCounter<0/LOYALTY> | Choices$ Permanent.YouCtrl | CounterType$ LOYALTY | CounterNum$ 1 | ChoiceOptional$ True | Planeswalker$ True | SubAbility$ Look | RememberAmount$ True | SpellDescription$ Text.\n\
SVar:Look:DB$ Dig | Defined$ You | DigNum$ Removed | ChangeNum$ All | DestinationZone$ Exile | Imprint$ True | SubAbility$ Window\n\
SVar:Window:DB$ Effect | StaticAbilities$ Permit | ForgetOnMoved$ Exile | RememberObjects$ Imprinted | SubAbility$ Clear\n\
SVar:Permit:Mode$ Continuous | Affected$ Card.IsRemembered | MayPlay$ True | AffectedZone$ Exile | Description$ Text.\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\n\
SVar:Removed:Count$RememberedNumber\nOracle:[0]: Remove a loyalty counter from each of any number of permanents you control. Exile that many cards from the top of your library. You may play them this turn.";
const FOX: &str = "Name:Test Mountain Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SPELL: &str = "Name:Test Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, FOX, SPELL], &[]),
        1867,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let guide = sc.card(A, Battlefield, NAME);
    sc.counters(guide, C::LOYALTY, 3);
    let fox = sc.card(A, Battlefield, "Test Mountain Fox");
    sc.counters(fox, C::LOYALTY, 2);
    sc.card(A, Battlefield, "Test Mountain Fox");
    let other = sc.card(B, Battlefield, "Test Mountain Fox");
    sc.counters(other, C::LOYALTY, 1);
    sc.card(A, Exile, "Test Mountain Fox");
    sc.cards(A, Library, &["Island", "Test Breeze"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(guide)).join(" ");
    assert!(
        words.contains("loyalty counter") && words.contains("exile") && words.contains("play"),
        "{words}"
    );
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(
        s.options(),
        [guide, fox].map(|card| OptionDesc::Card { card })
    );
    s
}

#[test]
fn cr_608_2c_only_cards_exiled_after_the_choice_can_be_played() {
    let mut s = scene();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        let guide = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(guide).counters_of(C::LOYALTY), 2);
        assert_eq!(g.st.zones.exile.len(), 3);
        assert!(!g.can_cast("Test Mountain Fox"));
        let card = g.find(A, Exile, "Island").unwrap();
        g.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
        g.cast("Test Breeze").pay().pass_all();
        assert!(g.find(A, Graveyard, "Test Breeze").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn removing_nothing_exiles_nothing_and_permissions_expire_after_cleanup() {
    for pick in [vec![], vec![1]] {
        let mut s = scene();
        let n = pick.len();
        s.respond(Response::Pick(pick));
        assert_eq!(s.st.zones.exile.len(), 1 + n);
        assert_eq!(s.can_cast("Test Breeze"), n == 1);
        if n == 1 {
            for _ in 0..90 {
                if s.st.turn.active == B && s.kind() == ChoiceKind::Priority {
                    break;
                }
                match s.kind() {
                    ChoiceKind::Priority => s.pass(),
                    ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                        s.respond(Response::Pick(vec![]))
                    }
                    other => panic!("{other:?}"),
                };
            }
            assert_eq!(s.st.turn.active, B);
            if s.who() == B {
                s.pass();
            }
            assert_eq!(s.who(), A);
            assert!(s.find(A, Exile, "Test Breeze").is_some() && !s.can_cast("Test Breeze"));
        }
    }
}

#[test]
fn reject_mismatched_numeric_and_exile_links() {
    for bad in [
        GUIDE.replace("Count$RememberedNumber", "Count$RememberedSize"),
        GUIDE.replace("DigNum$ Removed", "DigNum$ 4"),
        GUIDE.replace("Imprint$ True", "Imprint$ False"),
        GUIDE.replace("RememberObjects$ Imprinted", "RememberObjects$ Remembered"),
        GUIDE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        GUIDE.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
