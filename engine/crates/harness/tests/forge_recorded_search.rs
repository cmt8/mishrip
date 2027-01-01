//! D-1862. Freeze a search filter from an earlier optional sacrifice.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Name:Test Gear Bird\nManaCost:2\nTypes:Artifact Creature Bird\nPT:2/2\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_pearl | TokenOwner$ You | SubAbility$ Sac\n\
SVar:Sac:DB$ Sacrifice | SacValid$ Artifact.nonCreature | Optional$ True | RememberSacrificed$ True | SubAbility$ Upgrade\n\
SVar:Upgrade:DB$ ChangeZone | ConditionDefined$ Remembered | ConditionPresent$ Card | Origin$ Library | Destination$ Battlefield | ChangeType$ Artifact.cmcEQX | ChangeNum$ 1 | Tapped$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Remembered$CardManaCost/Plus.1\nOracle:Text.";
const PEARL: &str = "Name:Test Pearl\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:";
const BOX: &str = "Name:Test Parcel\nManaCost:1\nTypes:Artifact\nOracle:";
const LOCK: &str = "Name:Test Lock\nManaCost:3\nTypes:Artifact\nOracle:";
const CAGE: &str = "Name:Test Cage\nManaCost:4\nTypes:Artifact\nOracle:";

fn scene() -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GEAR, BOX, LOCK, CAGE], &[("test_pearl", PEARL)]),
        1862,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Gear Bird");
    let lock = sc.card(A, Battlefield, "Test Lock");
    sc.card(B, Battlefield, "Test Parcel");
    let ids = sc.cards(A, Library, &["Test Parcel", "Test Lock", "Test Cage"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        words.contains("mana value equal") && words.contains("plus") && words.contains("shuffle"),
        "{words}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    (s, lock, ids)
}

#[test]
fn cr_608_2h_only_one_more_than_the_selected_permanent_on_the_battlefield_qualifies() {
    for token in [false, true] {
        let (mut s, lock, ids) = scene();
        let source = if token {
            s.find(A, Battlefield, "Test Pearl").unwrap()
        } else {
            lock
        };
        s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: source });
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        let best = ids[if token { 0 } else { 2 }];
        assert_eq!(s.options(), [OptionDesc::Card { card: best }]);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pick("upgrade", |_, o| *o == OptionDesc::Card { card: best });
            let found = g
                .find(
                    A,
                    Battlefield,
                    if token { "Test Parcel" } else { "Test Cage" },
                )
                .unwrap();
            assert!(g.st.object(found).tapped);
            assert_eq!(g.find(A, Battlefield, "Test Lock").is_some(), token);
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn cr_701_23b_declining_a_sacrifice_skips_search_but_failing_to_find_still_shuffles() {
    for offer in [false, true] {
        let (mut s, lock, _) = scene();
        if offer {
            s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: lock });
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(offer)
        );
        assert!(s.find(A, Battlefield, "Test Pearl").is_some());
        assert!(s.find(A, Battlefield, "Test Cage").is_none());
    }
}

#[test]
fn unsupported_search_bounds_or_no_remembered_cards_are_rejected() {
    for bad in [
        GEAR.replace("RememberSacrificed$ True | ", ""),
        GEAR.replace("CardManaCost", "CardPower"),
        GEAR.replace("cmcEQX", "cmcLEX"),
    ] {
        let library = card_db::forge::Library::build(
            &[("test".into(), bad.clone())],
            &[("test_pearl".into(), PEARL.into())],
            None,
        );
        assert!(!library.blocked.is_empty(), "{bad}");
    }
}
