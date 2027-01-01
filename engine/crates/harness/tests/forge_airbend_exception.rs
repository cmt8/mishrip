//! D-714. See docs/rules-notes/d714-airbend-exception.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, objects::SpecialExile, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Scouring Wind";
const SPELL: &str = "Name:Test Scouring Wind\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Pump | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Sweep | SpellDescription$ Text.\n\
SVar:Sweep:DB$ Airbend | Defined$ Valid Creature.NotDefinedTargeted | SubAbility$ Restrict\n\
SVar:Restrict:DB$ Effect | StaticAbilities$ OnlyHand | Duration$ UntilYourNextTurn | SubAbility$ Away\n\
SVar:OnlyHand:Mode$ CantBeCast | ValidCard$ Card.!wasCastFromTheirHand | Caster$ Opponent | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\nOracle:Choose up to one target creature, then airbend all other creatures. Until your next turn, your opponents can't cast spells from anywhere other than their hands. Exile this spell.";
const BEAR: &str =
    "Name:Test Ready Bear\nManaCost:5 G\nTypes:Creature Bear\nPT:4/4\nK:Flash\nOracle:Flash";
const CUB: &str = "Name:Test Wind Cub\nManaCost:G\nTypes:Creature Bear\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Wind Dagger\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, BEAR, CUB, KILL], &[]),
        714,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.cards(p, Battlefield, &["Forest"; 2]);
        sc.card(p, Battlefield, "Test Ready Bear");
    }
    sc.card(A, Battlefield, "Test Wind Cub");
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Wind Dagger");
    Script::new(sc.build())
}
#[test]
fn cr_101_2_no_target_sweeps_every_creature_and_the_prohibition_overrides_opponents_permissions() {
    for choose in [true, false] {
        let mut s = scene();
        let spell = s.find(A, Hand, NAME).unwrap();
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("Choose up to one target creature, then airbend all other creatures")
                && words.to_lowercase().contains("until your next turn")
                && words.contains("hands"),
            "{words}"
        );
        s.cast(NAME);
        if choose {
            s.target("Test Wind Cub");
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, "Test Wind Cub").is_some(), choose);
        assert!(s.find(A, Exile, NAME).is_some());
        assert_eq!(
            s.st.zones
                .exile
                .iter()
                .filter(|&&id| s.st.object(id).special_exile == Some(SpecialExile::Airbent))
                .count(),
            if choose { 2 } else { 3 }
        );
        assert!(s.can_cast_with("Test Ready Bear"));
        s.pass();
        assert!(!s.can_cast_with("Test Ready Bear"));
        assert_eq!(s.can_cast("Test Wind Dagger"), choose);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        let this_turn = g.st.turn.turn_number;
        for _ in 0..120 {
            if g.st.turn.turn_number != this_turn
                && g.st.turn.active == A
                && g.who() == B
                && g.kind() == ChoiceKind::Priority
            {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => g.pass(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    g.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert_eq!((g.who(), g.st.turn.active), (B, A));
        assert!(g.can_cast_with("Test Ready Bear"));
    }
}
#[test]
fn cr_608_2b_removing_the_sole_target_stops_every_instruction() {
    let mut s = scene();
    s.cast(NAME)
        .target("Test Wind Cub")
        .pass()
        .cast("Test Wind Dagger")
        .target("Test Wind Cub")
        .pass_all()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
    for p in [A, B] {
        assert!(s.find(p, Battlefield, "Test Ready Bear").is_some());
    }
}
#[test]
fn reject_mismatched_exclusions() {
    for bad in [
        SPELL.replace("ValidTgts$ Creature", "ValidTgts$ Artifact"),
        SPELL.replace(
            "Valid Creature.NotDefinedTargeted",
            "Valid Creature.YouCtrl",
        ),
        SPELL.replace("TargetMax$ 1", "TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
