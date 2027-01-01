//! D-2438. CR 502.3, 611.2a, 614.12 and 706.3.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Coast Tide";
const TIDE: &str = "Name:Test Coast Tide\nManaCost:0\nTypes:Sorcery\n\
A:SP$ RollDice | Sides$ 3 | ResultSubAbilities$ 1:Tap,2:Chill,3:Deep | SpellDescription$ Text.\n\
SVar:Tap:DB$ TapAll | ValidCards$ Creature.OppCtrl\n\
SVar:Chill:DB$ TapAll | ValidCards$ Creature.OppCtrl | SubAbility$ Freeze\n\
SVar:Freeze:DB$ PumpAll | ValidCards$ Creature.OppCtrl | KW$ HIDDEN This card doesn't untap during your next untap step. | IsCurse$ True | Duration$ Permanent\n\
SVar:Deep:DB$ TapAll | ValidCards$ Creature.OppCtrl | SubAbility$ Ice\n\
SVar:Ice:DB$ PumpAll | ValidCards$ Creature.OppCtrl | KW$ HIDDEN This card doesn't untap during your next untap step. | IsCurse$ True | Duration$ Permanent | SubAbility$ Drift\n\
SVar:Drift:DB$ Effect | ReplacementEffects$ Entry | Duration$ UntilYourNextTurn\n\
SVar:Entry:Event$ Moved | ValidCard$ Creature.OppCtrl | Destination$ Battlefield | ReplaceWith$ Down | ReplacementResult$ Updated\n\
SVar:Down:DB$ Tap | ETB$ True | Defined$ ReplacedCard\n\
Oracle:Roll a d3.\\n1 | Tap all creatures your opponents control.\\n2 | Tap all creatures your opponents control. Those creatures don't untap during their controllers' next untap steps.\\n3 | Tap all creatures your opponents control. Those creatures don't untap during their controllers' next untap steps. Until your next turn, creatures your opponents control enter tapped.";
const BIRD: &str = "Name:Test Tide Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const ELF: &str =
    "Name:Test Tide Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Flash\nOracle:Flash";
const CAT: &str =
    "Name:Test Tide Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nK:Flash\nOracle:Flash";
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..200 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing upkeep");
}
#[test]
fn the_die_row_distinguishes_new_entries_from_the_original_group() {
    assert_eq!(forge_test_blockers(TIDE), Vec::<String>::new());
    let catalog = forge_test_catalog(&[TIDE, BIRD, ELF, CAT], &[]);
    let mut seen = [false; 3];
    for seed in 1..80 {
        let mut sc = Scenario::new(GameConfig::commander(3), catalog.clone(), seed);
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
            sc.card(p, Hand, "Test Tide Elf");
        }
        sc.card(B, Hand, "Test Tide Cat");
        let spell = sc.card(A, Hand, NAME);
        let own = sc.card(A, Battlefield, "Test Tide Bird");
        let fresh = sc.card(B, Battlefield, "Test Tide Bird");
        let tapped = sc.card(C, Battlefield, "Test Tide Bird");
        sc.tapped(tapped);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("next untap") && text.to_lowercase().contains("until your next turn"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        let roll = s
            .events
            .iter()
            .find_map(|e| match e {
                Event::DiceRolled { natural, .. } => Some(natural[0]),
                _ => None,
            })
            .unwrap();
        if std::mem::replace(&mut seen[roll as usize - 1], true) {
            continue;
        }
        assert!(!s.st.object(own).tapped);
        assert!(s.st.object(fresh).tapped && s.st.object(tapped).tapped);
        s.cast("Test Tide Elf").pass_all();
        assert!(
            !s.st
                .object(s.find(A, Battlefield, "Test Tide Elf").unwrap())
                .tapped
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass().cast("Test Tide Elf").pass_all();
            let late = g.find(B, Battlefield, "Test Tide Elf").unwrap();
            assert_eq!(g.st.object(late).tapped, roll == 3);
            upkeep(g, B);
            assert_eq!(g.st.object(fresh).tapped, roll >= 2);
            assert!(!g.st.object(late).tapped);
            g.pass().cast("Test Tide Elf").pass_all();
            let later = g.find(C, Battlefield, "Test Tide Elf").unwrap();
            assert_eq!(g.st.object(later).tapped, roll == 3);
            upkeep(g, C);
            assert_eq!(g.st.object(tapped).tapped, roll >= 2);
            assert!(!g.st.object(later).tapped);
            upkeep(g, A);
            g.pass().cast("Test Tide Cat").pass_all();
            let after = g.find(B, Battlefield, "Test Tide Cat").unwrap();
            assert!(!g.st.object(after).tapped);
            upkeep(g, B);
            assert!(!g.st.object(fresh).tapped);
            upkeep(g, C);
            assert!(!g.st.object(tapped).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        if seen == [true; 3] {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}
#[test]
fn malformed_or_diverging_entry_replacements_are_blocked() {
    for (old, new) in [
        ("UntilYourNextTurn", "UntilTheEndOfYourNextTurn"),
        ("ReplacedCard", "Self"),
        ("ETB$ True", "ETB$ False"),
        ("ValidCard$ Creature.OppCtrl", "ValidCard$ Land.OppCtrl"),
        ("ReplacementResult$ Updated", "ReplacementResult$ Replaced"),
        (
            "ReplacementEffects$ Entry",
            "ReplacementEffects$ Entry | RememberObjects$ Remembered",
        ),
    ] {
        assert!(
            !forge_test_blockers(&TIDE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
