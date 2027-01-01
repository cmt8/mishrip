//! D-1280. CR 506.8, 601.3, 700.2, 702.42 and 500.8–10.
use card_model::{Keyword, OptionalCostKind::Entwine};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rally Song";
const RALLY: &str = "Name:Test Rally Song\nManaCost:1\nTypes:Instant\nText:Cast this spell only during your turn and only during combat.\nK:Entwine:1\n\
A:SP$ Charm | Choices$ Strike,Wake | ActivationPhases$ BeginCombat->EndCombat | PlayerTurn$ True\n\
SVar:Strike:DB$ PumpAll | ValidCards$ Creature.YouCtrl | KW$ Double Strike | SpellDescription$ Text.\n\
SVar:Wake:DB$ UntapAll | ValidCards$ Creature.YouCtrl | SubAbility$ Extra | SpellDescription$ Text.\n\
SVar:Extra:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\nOracle:Text.";
const BAT: &str = "Name:Test Rally Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:";
fn setup(active: PlayerId, step: Step) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RALLY, BAT], &[]),
        1280,
    );
    for p in [A, B] {
        sc.library(p, "Swamp", 12);
        let id = sc.card(p, Battlefield, "Test Rally Bat");
        sc.tapped(id);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Island"; 2]);
    sc.turn(active, step);
    let mut s = Script::new(sc.build());
    if active != A {
        s.pass();
    }
    s
}

#[test]
fn timing_restriction_applies_before_choosing_modes() {
    for (active, step, ok) in [
        (A, Step::PrecombatMain, false),
        (A, Step::BeginningOfCombat, true),
        (B, Step::BeginningOfCombat, false),
        (A, Step::EndOfCombat, true),
        (A, Step::PostcombatMain, false),
    ] {
        let s = setup(active, step);
        assert_eq!(s.can_cast(NAME), ok, "{active:?} {step:?}");
    }
}
#[test]
fn choose_one_or_entwine_then_start_the_added_phase_at_the_right_boundary() {
    for (first, second) in [(true, false), (false, true), (true, true)] {
        let mut s = setup(A, Step::EndOfCombat);
        let bat = s.find(A, Battlefield, "Test Rally Bat").unwrap();
        let other = s.find(B, Battlefield, "Test Rally Bat").unwrap();
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Entwine));
        s.pick("entwine", |_, o| {
            if first && second {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                matches!(o, OptionDesc::Decline)
            }
        });
        if !first || !second {
            s.respond(Response::Pick(vec![usize::from(second)]));
        }
        s.pay().pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        assert_eq!(s.st.turn.step, Step::EndOfCombat);
        assert_eq!(
            chars(&s.st, bat).keywords.contains(&Keyword::DoubleStrike),
            first
        );
        assert_eq!(s.st.object(bat).tapped, !second);
        assert!(s.st.object(other).tapped);
        assert!(
            !chars(&s.st, other)
                .keywords
                .contains(&Keyword::DoubleStrike)
        );
        s.pass_all();
        assert_eq!(
            s.st.turn.step,
            if second {
                Step::BeginningOfCombat
            } else {
                Step::PostcombatMain
            }
        );
    }
}
#[test]
fn reject_the_same_modes_without_a_matching_checked_boundary() {
    for bad in [
        RALLY.replace(" | PlayerTurn$ True", ""),
        RALLY.replace("BeginCombat->EndCombat", "Upkeep"),
        RALLY
            .replace(
                "Text:Cast this spell only during your turn and only during combat.\n",
                "",
            )
            .replace(" | ActivationPhases$ BeginCombat->EndCombat", ""),
        RALLY.replace("EndCombat\nOracle", "Main2\nOracle"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
