//! D-278. A triggered ability with no mode chosen is removed.
//! See docs/rules-notes/d278-zero-modes.md. All fixtures are invented.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, events::StackExit,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Gatehouse\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Menu | TriggerDescription$ Text.\n\
    SVar:Menu:DB$ Charm | MinCharmNum$ 0 | Choices$ One,Two\n\
    SVar:One:DB$ GainLife | LifeAmount$ 2\n\
    SVar:Two:DB$ Draw | NumCards$ 1\nOracle:Text.";
const EMPTY: &str = "Name:Test Silent Scroll\nManaCost:1\nTypes:Instant\n\
    A:SP$ Charm | MinCharmNum$ 0 | Choices$ One,Two\n\
    SVar:One:DB$ Tap | ValidTgts$ Creature\n\
    SVar:Two:DB$ Destroy | ValidTgts$ Artifact\nOracle:Choose up to one.";

fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[card], &[]),
        278,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn choosing_nothing_removes_a_trigger_before_priority() {
    let mut sc = setup(GIFT);
    let source = sc.card(A, Zone::Hand, "Test Gatehouse");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(source))[0]
            .to_lowercase()
            .contains("choose up to one")
    );
    s.cast("Test Gatehouse").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved {
                reason: StackExit::Abandoned,
                ..
            }
        )),
        1
    );
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.st.zones.hands[0].is_empty());
}

#[test]
fn any_number_resolves_nonempty_modes_in_printed_order() {
    let card = GIFT.replace("MinCharmNum$ 0", "MinCharmNum$ 0 | CharmNum$ 2");
    let mut sc = setup(&card);
    let id = sc.card(A, Zone::Hand, "Test Gatehouse");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))[0]
            .to_lowercase()
            .contains("choose any number")
    );
    s.cast("Test Gatehouse").pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    s.respond(Response::Pick(vec![1, 0]));
    assert_eq!(s.st.stack[0].modes, [0, 1]);
    assert_eq!(s.st.player(A).life, 20);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn no_legal_target_means_no_trigger_on_the_stack() {
    let card = GIFT
        .replace("GainLife | LifeAmount$ 2", "Tap | ValidTgts$ Creature")
        .replace("Draw | NumCards$ 1", "Destroy | ValidTgts$ Artifact");
    let mut sc = setup(&card);
    sc.card(A, Zone::Hand, "Test Gatehouse");
    let mut s = Script::new(sc.build());
    s.cast("Test Gatehouse").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved {
                reason: StackExit::Abandoned,
                ..
            }
        )),
        1
    );
}

#[test]
fn the_same_spell_still_pays_its_cost_and_resolves() {
    for available in [false, true] {
        let card = if available {
            EMPTY.replace("Creature", "Land")
        } else {
            EMPTY.to_owned()
        };
        let mut sc = setup(&card);
        sc.card(A, Zone::Hand, "Test Silent Scroll");
        let land = sc.card(A, Zone::Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Silent Scroll");
        if available {
            assert_eq!(s.kind(), ChoiceKind::ChooseModes);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![]));
        }
        s.pay();
        assert!(s.st.object(land).tapped);
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.stack[0].modes.is_empty());
        assert!(s.st.stack[0].targets.is_empty());
        s.pass_all();
        assert!(s.find(A, Zone::Graveyard, "Test Silent Scroll").is_some());
    }
}

#[test]
fn still_require_at_least_one_possible_mode_and_a_valid_range() {
    for bad in [
        GIFT.replace("MinCharmNum$ 0", "MinCharmNum$ 0 | CharmNum$ 0"),
        GIFT.replace("MinCharmNum$ 0", "MinCharmNum$ 2 | CharmNum$ 1"),
        GIFT.replace("MinCharmNum$ 0", "MinCharmNum$ 0 | CharmNum$ 3"),
        GIFT.replace("One,Two", "One"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
