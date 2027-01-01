//! D-1033. The owner orders a public group privately after the moves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tidal Vault";
const VAULT:&str="Name:Test Tidal Vault
ManaCost:2
Types:Artifact
A:AB$ Charm | Cost$ T | Choices$ Heal,Store
SVar:Heal:DB$ GainLife | LifeAmount$ 1
SVar:Store:DB$ ChangeZone | ValidTgts$ Card.YouOwn | TargetMin$ 0 | TargetMax$ 3 | Origin$ Graveyard | Destination$ Library | LibraryPosition$ -1
Oracle:Text.";
const BANISH: &str = "Name:Test Salt Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Tidal Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Land | TargetMin$ 3 | TargetMax$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VAULT, BANISH, RISE], &[]),
        1033,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Tidal Return");
    sc.card(A, Hand, "Test Salt Wind");
    sc
}
#[test]
fn order_only_the_surviving_targets_on_bottom_and_keep_the_old_library_above() {
    let mut sc = scene();
    let cards = sc.cards(A, Graveyard, &["Swamp", "Island", "Plains"]);
    sc.card(B, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to three target cards")
            && text.contains("bottom of your library in any order"),
        "{text}"
    );
    let old = s.st.zones.libraries[A.index()].clone();
    s.activate(NAME).mode(1);
    assert_eq!(s.options().len(), 3);
    for &card in &cards {
        s.target_object(card);
    }
    s.pay()
        .cast("Test Salt Wind")
        .target_object(cards[1])
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Island").is_some());
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderBottom, A));
    assert!(player_view(&s.st, B).decision.is_none());
    let swamp = s.find(A, Library, "Swamp").unwrap();
    let plains = s.find(A, Library, "Plains").unwrap();
    assert_eq!(
        s.options(),
        [swamp, plains].map(|card| OptionDesc::Card { card })
    );
    let snapshot = save_json(&s.st);
    for order in [[1, 0], [0, 1]] {
        let mut g = Script::new(load_json(&snapshot).unwrap());
        g.respond(Response::Order(order.to_vec()));
        let lib = &g.st.zones.libraries[A.index()];
        assert_eq!(&lib[2..], &old);
        assert_eq!([lib[1], lib[0]], order.map(|i| [swamp, plains][i]));
    }
}
#[test]
fn zero_and_singleton_groups_need_no_order() {
    for single in [false, true] {
        let mut sc = scene();
        let first = sc.card(A, Graveyard, "Plains");
        let second = sc.card(A, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        s.activate(NAME).mode(1);
        if single {
            s.target_object(first);
        }
        s.respond(Response::Pick(vec![])).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.still_there(first), !single);
        assert!(s.st.still_there(second));
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn top_placement_groups_by_owner_after_all_targets_have_moved() {
    let mut sc = scene();
    let one = sc.card(B, Battlefield, "Swamp");
    let ours = sc.card(A, Battlefield, "Plains");
    let two = sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Tidal Return")
        .target_object(one)
        .target_object(ours)
        .target_object(two)
        .pay()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderAtDepth, B));
    assert!(player_view(&s.st, A).decision.is_none());
    assert_eq!(
        s.st.zones.libraries[A.index()].last().copied(),
        s.find(A, Library, "Plains")
    );
    let swamp = s.find(B, Library, "Swamp").unwrap();
    let island = s.find(B, Library, "Island").unwrap();
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(&s.st.zones.libraries[B.index()][6..], &[swamp, island]);
}
#[test]
fn require_supported_depth_and_default_ordering_player() {
    for bad in [
        VAULT.replace("LibraryPosition$ -1", "LibraryPosition$ -2"),
        VAULT.replace(
            "LibraryPosition$ -1",
            "LibraryPosition$ -1 | Chooser$ Opponent",
        ),
        RISE.replace("LibraryPosition$ 0", "LibraryPosition$ 0 | Chooser$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
