//! D-1360. CR 608.2b,h keeps both the source's last power and the target's last colors.
use card_model::{Color, Keyword, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HERALD: &str = "Name:Test Wind Herald\nManaCost:0\nTypes:Legendary Creature Bird\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Clear | TriggerDescription$ Text.\n\
SVar:Clear:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.OppCtrl+powerGTX | SubAbility$ Ward\n\
SVar:Ward:DB$ ProtectionAll | ValidCards$ Creature.YouCtrl+Legendary | Gains$ TargetedCardColor\n\
SVar:X:Count$CardPower\nOracle:Text.";
const BIRD: &str =
    "Name:Test Wind Singer\nManaCost:1\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:";
const BEAST: &str = "Name:Test Brush Beast\nManaCost:2 R G\nTypes:Creature Beast\nPT:4/5\nOracle:";
const COLORLESS: &str = "Name:Test Chalk Beast\nManaCost:2\nTypes:Creature Beast\nPT:4/5\nOracle:";
const SHIFT: &str = "Name:Test Salt Water\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetColor$ Blue | Description$ Text.\nOracle:Enchant creature";
const KILL: &str = "Name:Test Cloud Crash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Loft\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LATE: &str =
    "Name:Test Late Giant\nManaCost:0\nTypes:Legendary Creature Giant\nPT:1/4\nOracle:";
fn scene(model: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[HERALD, BIRD, BEAST, COLORLESS, SHIFT, KILL, GROW, LATE],
            &[],
        ),
        1360,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
        sc.card(p, Battlefield, "Test Wind Singer");
    }
    sc.card(A, Battlefield, "Test Chalk Beast");
    let target = sc.card(B, Battlefield, model);
    sc.cards(
        A,
        Hand,
        &[
            "Test Wind Herald",
            "Test Cloud Crash",
            "Test Loft",
            "Test Late Giant",
        ],
    );
    (sc, target)
}
fn enter(sc: Scenario, target: ObjectId) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Wind Herald").unwrap())).join(" ");
    assert!(
        text.contains("opponent controls with greater power")
            && text.contains("each of that creature's colors until end of turn"),
        "{text}"
    );
    s.cast("Test Wind Herald").pass_all();
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(target)
        }]
    );
    s.target_object(target);
    let source = s.find(A, Battlefield, "Test Wind Herald").unwrap();
    (s, source)
}
fn protected(s: &Script, id: ObjectId, color: Color) -> bool {
    chars(&s.st, id).has(Keyword::Protection(Quality::Color(color)))
}
#[test]
fn each_color_is_granted_once_to_current_matching_creatures_until_cleanup() {
    let (sc, target) = scene("Test Brush Beast");
    let (mut s, source) = enter(sc, target);
    let ally = s.find(A, Battlefield, "Test Wind Singer").unwrap();
    s.pass_all();
    assert!(s.find(B, Exile, "Test Brush Beast").is_some());
    s.cast("Test Late Giant").pass_all();
    for color in [Color::Red, Color::Green] {
        assert!(protected(&s, source, color) && protected(&s, ally, color));
        for (p, name) in [
            (A, "Test Chalk Beast"),
            (B, "Test Wind Singer"),
            (A, "Test Late Giant"),
        ] {
            assert!(!protected(&s, s.find(p, Battlefield, name).unwrap(), color));
        }
    }
    for _ in 0..60 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!protected(&s, source, Color::Green));
}
#[test]
fn read_the_targets_battlefield_colors_even_when_the_source_is_gone() {
    let (mut sc, target) = scene("Test Brush Beast");
    let aura = sc.card(A, Battlefield, "Test Salt Water");
    sc.attach(aura, target);
    let (mut s, source) = enter(sc, target);
    s.cast("Test Cloud Crash").target_object(source).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        let beast = game.find(B, Exile, "Test Brush Beast").unwrap();
        assert!(chars(&game.st, beast).colors.contains(&Color::Red));
        let ally = game.find(A, Battlefield, "Test Wind Singer").unwrap();
        assert!(protected(game, ally, Color::Blue));
        assert!(!protected(game, ally, Color::Red));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn equal_power_at_resolution_or_at_source_departure_invalidates_both_instructions() {
    for kill in [false, true] {
        let (sc, target) = scene("Test Brush Beast");
        let (mut s, source) = enter(sc, target);
        s.cast("Test Loft").target_object(source).pass_all();
        if kill {
            s.cast("Test Cloud Crash").target_object(source).pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(B, Battlefield, "Test Brush Beast"), Some(target));
        assert!(!protected(
            &s,
            s.find(A, Battlefield, "Test Wind Singer").unwrap(),
            Color::Red
        ));
    }
}
#[test]
fn colorless_gives_no_protection_and_unmatched_chains_fail() {
    let (sc, target) = scene("Test Chalk Beast");
    let (mut s, source) = enter(sc, target);
    s.pass_all();
    assert!(s.find(B, Exile, "Test Chalk Beast").is_some());
    assert!(
        !chars(&s.st, source)
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::Protection(_)))
    );
    for bad in [
        HERALD.replace("CardPower", "CardToughness"),
        HERALD.replace("powerGTX", "powerGEX"),
        HERALD.replace(
            "TargetedCardColor",
            "TargetedCardColor | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
