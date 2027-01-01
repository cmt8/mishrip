//! D-1161. A destruction count uses controllers immediately before the move.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STORM: &str = "Name:Test Autumn Storm\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ GainLife | LifeAmount$ X | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:X:RememberedLKI$Valid Card.YouCtrl\nOracle:Text.";
const GOAT: &str = "Name:Test Autumn Goat\nManaCost:1\nTypes:Creature Goat\nPT:2/2\nOracle:Text.";
const IRON: &str = "Name:Test Autumn Elk\nManaCost:1\nTypes:Creature Elk\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const GUARD: &str = "Name:Test Autumn Guard\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Autumn Fog\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Out | Description$ Text.\n\
SVar:Out:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const LITTER: &str = "Name:Test Autumn Flock\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_autumn_kid | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Autumn Kid\nManaCost:no cost\nTypes:Creature Goat\nColors:white\nPT:1/1\nOracle:";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[STORM, GOAT, IRON, GUARD, EXILE, LITTER],
            &[("test_autumn_kid", TOKEN)],
        ),
        1161,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Autumn Storm");
    sc
}
#[test]
fn count_last_controllers_even_when_the_destination_changes() {
    for exile in [false, true] {
        let mut sc = board();
        if exile {
            sc.card(B, Battlefield, "Test Autumn Fog");
        }
        let taken = sc.cards(B, Battlefield, &["Test Autumn Goat"; 2]);
        let theirs = sc.card(A, Battlefield, "Test Autumn Goat");
        sc.card(B, Battlefield, "Test Autumn Goat");
        let mut st = sc.build();
        for id in taken {
            st.objects.get_mut(&id).unwrap().controller = A;
        }
        st.objects.get_mut(&theirs).unwrap().controller = B;
        let mut s = Script::new(st);
        let id = s.find(A, Hand, "Test Autumn Storm").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("number of creatures you controlled that were destroyed this way"),
            "{text}"
        );
        s.cast("Test Autumn Storm").pay();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all().keep_graveyard_order();
            assert_eq!(t.st.player(A).life, 42);
            assert_eq!(t.st.player(B).life, 40);
            for p in [A, B] {
                assert!(
                    t.find(p, if exile { Exile } else { Graveyard }, "Test Autumn Goat")
                        .is_some()
                );
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn only_successful_destructions_count_including_tokens() {
    let mut sc = board();
    let shield = sc.card(A, Battlefield, "Test Autumn Goat");
    sc.counters(shield, CounterKind::SHIELD, 1);
    let regen = sc.card(A, Battlefield, "Test Autumn Goat");
    sc.card(A, Battlefield, "Test Autumn Elk");
    sc.card(A, Hand, "Test Autumn Flock");
    sc.card(A, Battlefield, "Test Autumn Goat");
    sc.card(A, Hand, "Test Autumn Guard");
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn Flock").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Autumn Kid").is_some());
    s.cast("Test Autumn Guard")
        .target_object(regen)
        .pay()
        .pass_all()
        .cast("Test Autumn Storm")
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.st.object(regen).tapped);
    assert_eq!(s.st.object(shield).counters_of(CounterKind::SHIELD), 0);
    assert!(s.find(A, Battlefield, "Test Autumn Elk").is_some());
    assert!(s.find(A, Battlefield, "Test Autumn Kid").is_none());
}
#[test]
fn no_destructions_by_you_means_zero_life() {
    let mut sc = board();
    sc.card(B, Battlefield, "Test Autumn Goat");
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn Storm").pay().pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn ownership_unremembered_and_unqualified_card_queries_are_not_equivalent() {
    for bad in [
        STORM.replace("Card.YouCtrl", "Card.YouOwn"),
        STORM.replace("RememberDestroyed$ True | ", ""),
        STORM.replace("RememberedLKI", "Remembered"),
        STORM.replace("Card.YouCtrl", "Card.YouCtrl+attacking"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
