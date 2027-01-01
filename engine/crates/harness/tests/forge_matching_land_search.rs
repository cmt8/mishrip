//! D-2362. See docs/rules-notes/d2362-land-name-search.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOUT: &str = "Name:Test Mist Mapper\nManaCost:2\nTypes:Artifact Creature Scout\nPT:2/2\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | Description$ Text.\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Map | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Map:AB$ ChooseCard | Cost$ 3 Sac<1/CARDNAME> | Choices$ Land.YouCtrl | Mandatory$ True | SubAbility$ Find\n\
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic+sharesNameWith ChosenCard | ChangeNum$ 2 | Tapped$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearChosenCard$ True\nOracle:Text.";
const BASIC: &str = "Name:Test Green Reach\nManaCost:no cost\nTypes:Basic Land Forest\nOracle:";
const NONBASIC: &str = "Name:Test Outer Reach\nManaCost:no cost\nTypes:Land Forest\nOracle:";
const GEM: &str = "Name:Test Mist Gem\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Mist Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOUT, BASIC, NONBASIC, GEM, KILL], &[]),
        2362,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Forest", 4);
    sc.library(A, "Test Green Reach", 2);
    sc.library(A, "Test Outer Reach", 2);
    sc.library(B, "Forest", 8);
    sc.cards(A, Battlefield, &["Test Mist Gem"; 3]);
    sc.card(B, Battlefield, "Forest");
    let host = sc.card(A, Battlefield, "Test Mist Mapper");
    (sc, host)
}
fn hit(sc: Scenario, host: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: host,
            defender: B,
        }
    });
    for _ in 0..8 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority => s.pass_all(),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn pay(s: &mut Script) {
    s.pass_all()
        .pick("pay", |_, o| matches!(o, OptionDesc::Accept))
        .pay();
}
#[test]
fn paid_land_choice_is_public_before_private_search_for_basic_cards_by_name() {
    let (mut sc, host) = setup();
    let forest = sc.card(A, Battlefield, "Forest");
    let reach = sc.card(A, Battlefield, "Test Green Reach");
    let mut s = hit(sc, host);
    let words = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        words.contains("same name") && words.contains("tapped"),
        "{words}"
    );
    pay(&mut s);
    assert!(!s.st.still_there(host));
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: forest },
            OptionDesc::Card { card: reach }
        ]
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("land", |_, o| *o == OptionDesc::Card { card: forest });
        assert_eq!(g.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(g.options().len(), 4);
        assert!(
            g.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Forest"))
        );
        assert!(player_view(&g.st, B).decision.is_none());
        assert!(player_view(&g.st, B).revealed.is_empty());
        g.respond(Response::Pick(vec![0, 2]));
        assert_eq!(
            g.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        let entered = g
            .st
            .zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| *id != forest && g.name(*id) == "Forest" && g.st.object(*id).owner == A)
            .collect::<Vec<_>>();
        assert_eq!(entered.len(), 2);
        assert!(entered.iter().all(|id| g.st.object(*id).tapped));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_land_and_a_nonbasic_namesake_still_search_and_shuffle_but_match_nothing() {
    for nonbasic in [false, true] {
        let (mut sc, host) = setup();
        if nonbasic {
            sc.card(A, Battlefield, "Test Outer Reach");
        }
        let mut s = hit(sc, host);
        pay(&mut s);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert!(s.options().is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}
#[test]
fn decline_or_lost_source_skips_the_choice_and_search() {
    for remove in [false, true] {
        let (mut sc, host) = setup();
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Mist Fade");
        let mut s = hit(sc, host);
        if remove {
            s.cast("Test Mist Fade")
                .target_object(host)
                .pass_all()
                .pass_all();
        } else {
            s.pass_all()
                .pick("no", |_, o| matches!(o, OptionDesc::Decline));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.still_there(host), !remove);
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { .. } | Event::Shuffled { .. })),
            0
        );
    }
}
#[test]
fn malformed_land_choices_and_searches_stay_blocked() {
    for bad in [
        SCOUT.replace("Land.YouCtrl", "Land"),
        SCOUT.replace("Mandatory$ True", "Mandatory$ False"),
        SCOUT.replace("Land.Basic+", "Land."),
        SCOUT.replace("With ChosenCard", "With Self"),
        SCOUT.replace("ClearChosenCard", "ClearRemembered"),
        SCOUT.replace("ChangeNum$ 2", "ChangeNum$ 2 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
