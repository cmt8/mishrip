//! D-429. See docs/rules-notes/d429-enter-untapped.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FLOW:&str="Name:Test Rapid Flow
ManaCost:0
Types:Enchantment
R:Event$ Moved | ValidCard$ Land.YouCtrl | Destination$ Battlefield | ReplaceWith$ Set | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.
SVar:Set:DB$ Untap | ETB$ True | Defined$ ReplacedCard
Oracle:Text.";
const GATE:&str="Name:Test Cavern Gate
ManaCost:no cost
Types:Land Cave Gate
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Tap | ReplacementResult$ Updated | Description$ Text.
SVar:Tap:DB$ Tap | ETB$ True | Defined$ Self
Oracle:Text.";
const VISIT:&str="Name:Test Cave Visit
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | Tapped$ True | SpellDescription$ Text.
Oracle:Text.";
const CREATE: &str = "Name:Test Grow
ManaCost:0
Types:Instant
A:SP$ Token | TokenScript$ test_seed | TokenTapped$ True | TokenOwner$ You | SpellDescription$ Text.
Oracle:Text.";
fn scene(flow: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                flow,
                GATE,
                VISIT,
                CREATE,
                "Name:Test Pine\nManaCost:no cost\nTypes:Land Forest\nOracle:",
            ],
            &[(
                "test_seed",
                "Name:Test Seed\nManaCost:no cost\nTypes:Creature Plant\nPT:1/1\nOracle:",
            )],
        ),
        429,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn gate(mut sc: Scenario) -> (ObjectId, Script) {
    let id = sc.card(A, Hand, "Test Cavern Gate");
    let mut s = Script::new(sc.build());
    s.pick(
        "play",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
    );
    (id, s)
}
fn tapped(s: &Script, name: &str) -> bool {
    s.st.object(s.find(A, Battlefield, name).unwrap()).tapped
}
#[test]
fn cr_616_1_order_even_if_already_untapped() {
    for untap_first in [false, true] {
        let mut sc = scene(FLOW);
        let flow = sc.card(A, Battlefield, "Test Rapid Flow");
        let (gate, mut s) = gate(sc);
        let first = if untap_first { flow } else { gate };
        assert!(s.find(A, Battlefield, "Test Cavern Gate").is_none());
        assert_eq!(s.who(), A);
        let text = rules_text(s.st.card_def(flow)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("land you control enters untapped"),
            "{text}"
        );
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pick(
                "replacement",
                |_, o| matches!(o, OptionDesc::Replacement{source,..} if *source==first),
            );
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(tapped(g, "Test Cavern Gate"), untap_first);
            assert_eq!(
                g.count(|e| matches!(e, Event::Untapped { .. } | Event::Tapped { .. })),
                0
            );
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_614_12_controller_subtype_and_active_zone_matter() {
    for (selector, p, zone, offered) in [
        ("Gate", A, Battlefield, true),
        ("Gate", B, Battlefield, false),
        ("Forest", A, Battlefield, false),
        ("Gate", A, Hand, false),
    ] {
        let mut sc = scene(&FLOW.replace("Land.YouCtrl", &format!("{selector}.YouCtrl")));
        sc.card(p, zone, "Test Rapid Flow");
        let (_, s) = gate(sc);
        assert_eq!(
            s.options()
                .iter()
                .any(|o| matches!(o, OptionDesc::Replacement { .. })),
            offered
        );
        if !offered {
            assert!(tapped(&s, "Test Cavern Gate"));
        }
    }
}
#[test]
fn cr_110_5b_initial_tapped_instruction_is_overridden() {
    for active in [false, true] {
        let mut sc = scene(FLOW);
        if active {
            sc.card(A, Battlefield, "Test Rapid Flow");
        }
        sc.cards(A, Hand, &["Test Cave Visit", "Forest"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Cave Visit").pay().pass_all();
        if s.kind() == ChoiceKind::ChooseCards {
            s.pick("land", |_, o| matches!(o, OptionDesc::Card { .. }));
        }
        assert_eq!(tapped(&s, "Forest"), !active);
        assert_eq!(s.count(|e| matches!(e, Event::Untapped { .. })), 0);
    }
}
#[test]
fn cr_111_tapped_tokens_are_entries_too() {
    let mut sc = scene(&FLOW.replace("Land.YouCtrl", "Creature.YouCtrl"));
    sc.card(A, Battlefield, "Test Rapid Flow");
    sc.card(A, Hand, "Test Grow");
    let mut s = Script::new(sc.build());
    s.cast("Test Grow").pay().pass_all();
    assert!(!tapped(&s, "Test Seed"));
}
#[test]
fn refuse_unrelated_untaps_and_unsupported_conditions() {
    for bad in [
        "ETB$ False | Defined$ ReplacedCard",
        "ETB$ True | Defined$ Self",
        "ETB$ True | Defined$ ReplacedCard | UnlessCost$ PayLife<1>",
    ] {
        assert!(
            !forge_test_blockers(&FLOW.replace("ETB$ True | Defined$ ReplacedCard", bad))
                .is_empty(),
            "{bad}"
        );
    }
}
#[test]
fn cr_614_12_active_when_its_own_trigger_puts_a_cave_into_play() {
    let card=FLOW.replace("Oracle:Text.", "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Find | TriggerDescription$ Text.
SVar:Find:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ Place
SVar:Place:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | Optional$ You | RememberChanged$ True | SubAbility$ Gain
SVar:Gain:DB$ GainLife | LifeAmount$ 4 | ConditionDefined$ Remembered | ConditionPresent$ Card.Cave | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.");
    let mut sc = scene(&card);
    sc.card(A, Hand, "Test Rapid Flow");
    sc.card(A, Hand, "Test Cavern Gate");
    let mut s = Script::new(sc.build());
    s.cast("Test Rapid Flow").pay().pass_all().pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
    if s.options().contains(&OptionDesc::Accept) {
        s.pick("yes", |_, o| *o == OptionDesc::Accept);
    }
    s.pick(
        "cave",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Cavern Gate"),
    );
    s.pick("tap first",|s,o|matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)=="Test Cavern Gate"));
    assert!(!tapped(&s, "Test Cavern Gate"));
    assert_eq!(s.st.player(A).life, 44);
}
