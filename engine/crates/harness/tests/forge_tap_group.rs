//! D-1162. A set changes together, regardless of how many members match.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::TapCause,
    mana::ManaType::Green, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD: &str = "Name:Test Elm Field\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ TapAll | ValidCards$ Elf.!token+YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ Token | TokenScript$ test_sapling\nOracle:Text.";
const ELF: &str = "Name:Test Elm Scout\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str =
    "Name:Test Elm Watch\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nK:Vigilance\nOracle:Vigilance";
const SAPLING: &str =
    "Name:Test Elm Sapling\nManaCost:no cost\nTypes:Creature Elf\nColors:green\nPT:1/1\nOracle:";
const RAIN: &str = "Name:Test Elm Rain\nManaCost:0\nTypes:Instant\nA:SP$ TapAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Elm Duet\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Draw | Cost$ tapXType<2/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SINGLE: &str = "Name:Test Elm Drums\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Taps | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[FIELD, ELF, WATCH, RAIN, PAIR, SINGLE],
            &[("test_sapling", SAPLING)],
        ),
        1162,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    sc.card(A, Battlefield, "Test Elm Field");
    sc
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Elm Sapling")
        .count()
}
#[test]
fn one_for_a_mass_tap_then_none_for_a_token_or_repeat_taps() {
    let mut sc = scene(Step::PrecombatMain);
    let idle = sc.card(A, Battlefield, "Test Elm Scout");
    sc.tapped(idle);
    sc.cards(A, Battlefield, &["Test Elm Scout"; 2]);
    sc.cards(A, Hand, &["Test Elm Rain"; 2]);
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Elm Field").unwrap())).join(" ");
    assert!(
        text.contains("Whenever one or more nontoken Elves you control become tapped"),
        "{text}"
    );
    s.cast("Test Elm Rain").pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Tapped {
                cause: TapCause::Effect,
                ..
            }
        )),
        2
    );
    assert_eq!(s.st.stack.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.pass_all();
        assert_eq!(tokens(t), 1);
        let token = t.find(A, Battlefield, "Test Elm Sapling").unwrap();
        t.cast("Test Elm Rain").pay().pass_all();
        assert!(t.st.object(token).tapped);
        assert!(t.st.stack.is_empty());
        assert_eq!(tokens(t), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn no_match_for_others_or_already_tapped_permanents() {
    let mut sc = scene(Step::PrecombatMain);
    let idle = sc.card(A, Battlefield, "Test Elm Scout");
    sc.tapped(idle);
    sc.card(B, Battlefield, "Test Elm Scout");
    sc.card(A, Hand, "Test Elm Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Elm Rain").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(tokens(&s), 0);
}
#[test]
fn attackers_tap_together_but_individual_triggers_keep_both() {
    let mut sc = scene(Step::BeginningOfCombat);
    let vigilant = sc.card(A, Battlefield, "Test Elm Watch");
    sc.cards(A, Battlefield, &["Test Elm Scout"; 2]);
    sc.card(A, Battlefield, "Test Elm Drums");
    let mut s = Script::new(sc.build());
    s.pass_all();
    for _ in 0..3 {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert!(!s.st.object(vigilant).tapped);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Tapped {
                cause: TapCause::Attack,
                ..
            }
        )),
        2
    );
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1, 2]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(tokens(&s), 1);
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn a_group_cost_is_one_event_and_mana_activations_are_separate() {
    for grouped in [true, false] {
        let mut sc = scene(Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Elm Duet");
        sc.cards(A, Battlefield, &["Test Elm Scout"; 2]);
        let mut s = Script::new(sc.build());
        if grouped {
            s.activate("Test Elm Duet");
            assert_eq!(s.kind(), ChoiceKind::TapForCost);
            s.respond(Response::Pick(vec![0, 1]));
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all().pass_all();
            assert_eq!(tokens(&s), 1);
            assert_eq!(s.st.player(A).drawn_this_turn, 1);
        } else {
            for n in 1..=2 {
                s.tap("Test Elm Scout", Green).pass_all();
                assert_eq!(tokens(&s), n);
            }
        }
    }
}
#[test]
fn extra_qualifiers_and_single_subject_references_are_closed() {
    let input = FIELD.replace(
        "Token | TokenScript$ test_sapling",
        "GainLife | LifeAmount$ 1",
    );
    assert!(forge_test_blockers(&input).is_empty());
    for bad in [
        input.replace("ValidCards$", "ValidCard$"),
        input.replace("Execute$", "ValidPlayer$ Opponent | Execute$"),
        input.replace("Battlefield", "Graveyard"),
        input.replace("GainLife | LifeAmount$ 1", "Untap | Defined$ TriggeredCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
