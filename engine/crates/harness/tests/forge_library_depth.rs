//! D-554. See docs/rules-notes/d554-library-depth.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Undercurrent";
const WAVE:&str="Name:Test Undercurrent
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 2 | ValidTgts$ Permanent.nonLand+OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount
Oracle:For each opponent, put up to one target nonland permanent that player controls into its owner's library third from the top.";
const STEAL: &str = "Name:Test Tide Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FIRST: &str = "Test Pond Crab";
const SECOND: &str = "Test Brook Crab";
const POND: &str = "Name:Test Pond Crab\nManaCost:1\nTypes:Creature Crab\nPT:1/1\nOracle:";
const BROOK: &str = "Name:Test Brook Crab\nManaCost:2\nTypes:Creature Crab\nPT:2/2\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WAVE, STEAL, POND, BROOK], &[]),
        554,
    );
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 6);
    sc.library(C, "Forest", 1);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(C, Hand, "Test Tide Theft");
    sc.card(B, Battlefield, FIRST);
    sc
}
#[test]
fn cr_401_7_place_each_card_separately_and_use_the_bottom_when_short() {
    let mut sc = setup();
    sc.card(C, Battlefield, SECOND);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("third from the top") && text.contains("each opponent"),
        "{text}"
    );
    s.cast(NAME).target(FIRST).target(SECOND).pay().pass_all();
    assert_eq!(
        s.st.zones.libraries[B.index()][4],
        s.find(B, Library, FIRST).unwrap()
    );
    assert_eq!(
        s.st.zones.libraries[C.index()][0],
        s.find(C, Library, SECOND).unwrap()
    );
}
#[test]
fn cr_401_4_one_owner_orders_both_stolen_and_unstolen_permanents_privately() {
    let mut sc = setup();
    let stolen = sc.card(B, Battlefield, SECOND);
    let mut s = Script::new(sc.build());
    s.pass()
        .pass()
        .cast("Test Tide Theft")
        .target_object(stolen)
        .pay()
        .pass_all();
    assert_eq!(controller_of(&s.st, stolen), C);
    s.cast(NAME).target(FIRST).target(SECOND).pay().pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderAtDepth));
    assert!(player_view(&s.st, C).decision.is_none());
    let first = s.find(B, Library, FIRST).unwrap();
    let second = s.find(B, Library, SECOND).unwrap();
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: first },
            OptionDesc::Card { card: second }
        ]
    );
    let json = save_json(&s.st);
    for order in [[0, 1], [1, 0]] {
        let mut g = Script::new(load_json(&json).unwrap());
        g.respond(Response::Order(order.to_vec()));
        let lib = &g.st.zones.libraries[B.index()];
        assert_eq!(lib.len(), 8);
        assert_eq!([lib[5], lib[4]], order.map(|i| [first, second][i]));
        assert_eq!(g.st.zones.libraries[C.index()].len(), 1);
    }
}
#[test]
fn reject_wrong_zone_or_added_shuffle() {
    for bad in [
        WAVE.replace("LibraryPosition$ 2", "LibraryPosition$ 2 | Shuffle$ True"),
        WAVE.replace("Origin$ Battlefield", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
