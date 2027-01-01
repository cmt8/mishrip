//! D-1079. A prevention rule keeps watching new recipients.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, layers::chars, players::has_hexproof,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIND: &str = "Name:Test Winter Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | Defined$ You & Valid Permanent.YouCtrl | KW$ Hexproof | SubAbility$ Cold | SpellDescription$ Text.\n\
SVar:Cold:DB$ Effect | ReplacementEffects$ Snow | ExileOnLost$ True\n\
SVar:Snow:Event$ DamageDone | ValidSource$ Card.Red,Card.Black | ActiveZones$ Battlefield | Prevent$ True | ValidTarget$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
const BIRD: &str =
    "Name:Test Winter Bird\nManaCost:0\nTypes:Creature Bird\nPT:0/4\nK:Defender\nOracle:Defender";
const RAIN: &str = "Name:Test Warm Rain\nManaCost:R\nTypes:Instant\n\
A:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn board(rain: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WIND, BIRD, rain], &[]),
        1079,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
        sc.cards(
            p,
            Battlefield,
            &["Test Winter Bird", "Island", "Mountain", "Swamp"],
        );
        sc.card(p, Hand, "Test Warm Rain");
    }
    sc.cards(A, Hand, &["Test Winter Wind", "Test Winter Bird"]);
    Script::new(sc.build())
}
#[test]
fn checks_each_sources_colors_and_each_current_recipient() {
    for (cost, prevented) in [
        ("R", true),
        ("B", true),
        ("B R", true),
        ("U", false),
        ("1", false),
    ] {
        let mut s = board(&RAIN.replace("ManaCost:R", &format!("ManaCost:{cost}")));
        let old = s.find(A, Battlefield, "Test Winter Bird").unwrap();
        let enemy = s.find(B, Battlefield, "Test Winter Bird").unwrap();
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Winter Wind").unwrap())).join(" ");
        assert!(
            text.contains("hexproof")
                && text.contains("red")
                && text.contains("black")
                && text.contains("creatures you control"),
            "{text}"
        );
        s.cast("Test Winter Wind")
            .pass_all()
            .cast("Test Winter Bird")
            .pass_all();
        let new = *s.st.zones.battlefield.last().unwrap();
        assert_ne!(new, old);
        assert!(has_hexproof(&s.st, A));
        assert!(chars(&s.st, old).has(Keyword::Hexproof));
        assert!(!chars(&s.st, new).has(Keyword::Hexproof));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass().cast("Test Warm Rain").pay().pass_all();
        for id in [new, old] {
            assert_eq!(
                s.st.object(id).damage_marked,
                u32::from(!prevented),
                "{cost}"
            );
        }
        assert_eq!(s.st.object(enemy).damage_marked, 1);
        assert_eq!(s.st.player(A).life, 19);
        assert_eq!(
            s.count(|e| matches!(e, Event::DamagePrevented { amount: 1, .. })),
            if prevented { 2 } else { 0 }
        );
    }
}
#[test]
fn your_own_red_source_also_matches_but_the_rule_expires() {
    let mut s = board(RAIN);
    let bird = s.find(A, Battlefield, "Test Winter Bird").unwrap();
    s.cast("Test Winter Wind")
        .pass_all()
        .cast("Test Warm Rain")
        .pay()
        .pass_all();
    assert_eq!(s.st.object(bird).damage_marked, 0);
    for _ in 0..30 {
        if s.st.turn.active == B {
            assert!(!has_hexproof(&s.st, A));
            s.cast("Test Warm Rain").pay().pass_all();
            assert_eq!(s.st.object(bird).damage_marked, 1);
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("missed cleanup")
}
#[test]
fn only_your_creatures_only_this_turn_only_specified_colors() {
    for bad in [
        WIND.replace("Creature.YouCtrl", "Creature"),
        WIND.replace("Battlefield", "Hand"),
        WIND.replace("ExileOnLost$ True", "ExileOnLost$ False"),
        WIND.replace("Card.Red", "Card.Green+Other"),
        WIND.replace(
            "ExileOnLost$ True",
            "ExileOnLost$ True | Duration$ Permanent",
        ),
        WIND.replace("Prevent$ True", "Prevent$ True | IsCombat$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
