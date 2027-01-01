//! D-1218. See docs/rules-notes/d1218-one-from-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Pair of Pages";
const SHINE: &str = "Test Bright Page";
const DARK: &str = "Test Dark Page";
const BOOK: &str = "Name:Test Pair of Pages\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Dig | Cost$ 0 | DigNum$ 2 | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Loan | SpellDescription$ Text.\n\
 SVar:Loan:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Read | ForgetOnMoved$ Exile | Duration$ UntilTheEndOfYourNextTurn | SubAbility$ Erase\n\
 SVar:Read:Mode$ Continuous | MayPlayLimit$ 1 | MayPlay$ True | Affected$ Instant.IsRemembered,Sorcery.IsRemembered | AffectedZone$ Exile,Stack | Description$ Text.\n\
 SVar:Erase:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BRIGHT: &str = "Name:Test Bright Page\nManaCost:W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BLACK: &str =
    "Name:Test Dark Page\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const ROAD: &str = "Name:Test Gold Road\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Gold Path\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const ECHO: &str = "Name:Test Torn Page\nManaCost:9 U\nTypes:Instant\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const REMOVE: &str = "Name:Test Last Chapter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BOOK, BRIGHT, BLACK, ROAD, ECHO, REMOVE], &[]),
        1218,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
fn next(s: &mut Script, p: PlayerId) {
    let turn = s.st.turn.turn_number;
    for _ in 0..200 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == p
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let Primitive::PickN { min, .. } = s.decision().prim else {
            panic!("{:?}", s.decision())
        };
        s.respond(Response::Pick((0..min).collect()));
    }
    panic!("no next main");
}
fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("one instant or sorcery") && text.contains("next turn"),
        "{text}"
    );
    s.activate(NAME).pass_all();
    s
}

#[test]
fn cr_611_2a_a_single_cast_never_refreshes_on_the_next_turn() {
    let mut sc = scene();
    let old = sc.card(A, Exile, DARK);
    sc.cards(A, Library, &[SHINE, DARK]);
    sc.card(A, Battlefield, "Plains");
    let mut s = begin(sc);
    assert!(s.can_cast(SHINE) && s.can_cast(DARK));
    assert!(!s.options().contains(&OptionDesc::CastSpell { card: old }));
    s.cast(SHINE).pay().pass_all();
    assert!(!s.can_cast(DARK));
    next(&mut s, A);
    assert!(!s.can_cast(DARK));
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn cr_601_3_normal_timing_cost_and_expiry_after_the_source_leaves() {
    let mut sc = scene();
    sc.cards(A, Library, &[SHINE, DARK]);
    sc.card(A, Hand, "Test Last Chapter");
    let mut s = begin(sc);
    assert!(!s.can_cast(SHINE));
    s.cast("Test Last Chapter").target(NAME);
    assert!(!s.can_cast(DARK));
    s.pass_all();
    assert!(s.can_cast(DARK));
    next(&mut s, A);
    assert!(s.can_cast(DARK));
    s.st = load_json(&save_json(&s.st)).unwrap();
    next(&mut s, A);
    assert!(!s.can_cast(DARK));
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn cr_611_2c_separate_resolutions_and_the_spell_face_only() {
    let mut sc = scene();
    sc.cards(
        A,
        Library,
        &[SHINE, "Test Torn Page", "Test Gold Road", DARK],
    );
    sc.card(A, Battlefield, "Plains");
    let mut s = begin(sc);
    s.activate(NAME).pass_all();
    let road = s.find(A, Exile, "Test Gold Road").unwrap();
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: road }));
    assert!(!s.can_cast("Test Torn Page"));
    s.cast_with("Test Torn Page").pass_all();
    assert!(!s.can_cast(SHINE));
    assert!(s.can_cast(DARK));
    s.pick("sorcery side", |_, o| {
        *o == OptionDesc::CastFace {
            card: road,
            face: 1,
        }
    })
    .pass_all();
    assert!(!s.can_cast(DARK));
    assert_eq!(s.st.player(A).life, 27);
}

#[test]
fn reject_unverified_price_use_count_zone_and_duration() {
    for bad in [
        BOOK.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        BOOK.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        BOOK.replace("Exile,Stack", "Graveyard,Stack"),
        BOOK.replace("UntilTheEndOfYourNextTurn", "UntilEndOfTurn"),
        BOOK.replace("Sorcery.IsRemembered", "Creature.IsRemembered"),
        BOOK.replace(" | RememberChanged$ True", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
