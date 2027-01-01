//! D-1212. See docs/rules-notes/d1212-shuffle-and-play.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{Event, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPIN: &str = "Name:Test Wind Chorus\nManaCost:1\nTypes:Sorcery\nK:Storm\n\
 A:SP$ Shuffle | SubAbility$ Lift | SpellDescription$ Text.\n\
 SVar:Lift:DB$ ChangeZone | Defined$ TopOfLibrary | Origin$ Library | Destination$ Exile | RememberChanged$ True | SubAbility$ Permit\n\
 SVar:Permit:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Access | SubAbility$ Stop | ExileOnMoved$ Exile\n\
 SVar:Access:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlayWithoutManaCost$ True | MayPlay$ True | Description$ Text.\n\
 SVar:Stop:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Shuffle your library. Exile the top card of your library. You may play that card without paying its mana cost until end of turn.\\nStorm";
const GIFT: &str = "Name:Test Grand Gift\nManaCost:9 B\nTypes:Sorcery\n\
 A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:You gain 5 life.";
const HUSH: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";

fn spin(top: &str, n: usize, gift: &str, prior: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPIN, gift, HUSH], &[]),
        1212,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, top, n);
    sc.library(B, "Swamp", 8);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Wind Chorus");
    for _ in 0..prior {
        sc.card(A, Hand, "Test Hush");
    }
    let mut s = Script::new(sc.build());
    for _ in 0..prior {
        s.cast("Test Hush").pass_all();
    }
    s.cast("Test Wind Chorus").pay().pass_all();
    assert_eq!(s.st.stack.len(), prior + 1);
    s
}

#[test]
fn cr_702_40_three_shuffles_three_grants_sorcery_timing() {
    let mut s = spin("Test Grand Gift", 3, GIFT, 2);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(!s.can_cast_with("Test Grand Gift"));
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 3);
    for left in (1..=3).rev() {
        assert_eq!(s.st.zones.exile.len(), left);
        assert!(!s.can_cast("Test Grand Gift"));
        s.cast_with("Test Grand Gift").pass_all();
    }
    assert_eq!(s.st.player(A).life, 37);
}

#[test]
fn cr_305_2_an_empty_library_and_a_single_land() {
    let mut s = spin("Forest", 1, GIFT, 1);
    s.pass_all();
    let card = s.st.zones.exile[0];
    assert!(!s.options().contains(&OptionDesc::PlayLand { card }));
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 2);
    assert_eq!(s.st.zones.exile.len(), 1);
    s.pick("exiled land", |_, o| o == &OptionDesc::PlayLand { card });
    assert!(s.find(A, Battlefield, "Forest").is_some());
}

#[test]
fn cr_118_9d_no_spare_discard() {
    let cost = GIFT.replace("LifeAmount$ 5", "Cost$ 9 B Discard<1/Card> | LifeAmount$ 5");
    let mut s = spin("Test Grand Gift", 1, &cost, 0);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(!s.can_cast_with("Test Grand Gift"));
}

#[test]
fn unverified_shuffle_exile_or_grant_fails_closed() {
    for bad in [
        SPIN.replace("Shuffle your library.", "Shuffle a library."),
        SPIN.replace("Shuffle |", "Shuffle | Defined$ Opponent |"),
        SPIN.replace("TopOfLibrary", "BottomOfLibrary"),
        SPIN.replace("RememberChanged$ True", "RememberChanged$ False"),
        SPIN.replace("Exile the top", "Exile face down the top"),
        SPIN.replace("Card.IsRemembered", "Card.IsRemembered+Red"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
