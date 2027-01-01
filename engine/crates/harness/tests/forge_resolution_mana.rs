//! D-2717. A targeted activation offers mana only on its third resolution.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, mana::ManaType::Red,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cinder Gull";
const GULL: &str = "Name:Test Cinder Gull\nManaCost:2\nTypes:Creature Bird\nPT:2/1\n\
A:AB$ Pump | Cost$ 2 | ValidTgts$ Creature | KW$ Trample | SubAbility$ Reward | SpellDescription$ Text.\n\
SVar:Reward:DB$ Mana | Produced$ R R R R R R R R | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ3 | Optional$ True\n\
SVar:N:Count$ResolvedThisTurn\nOracle:Text.";
const LENS: &str = "Name:Test Glass Prism\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card,Emblem | TargetType$ Activated.YouCtrl | SpellDescription$ Text.\nOracle:{T}: Copy target activated ability you control.";
const STOP: &str = "Name:Test Red Tape\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Erosion\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn start() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GULL, LENS, STOP, RETURN], &[]),
        2717,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 18]);
    sc.cards(A, Battlefield, &[NAME, NAME, "Test Glass Prism"]);
    sc.cards(A, Hand, &["Test Red Tape", "Test Erosion"]);
    Script::new(sc.build())
}
fn use_gull(s: &mut Script) {
    s.activate(NAME).target(NAME).pay();
}
fn reward(s: &mut Script, accept: bool) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("the mana offer", |_, o| {
        matches!(
            (o, accept),
            (OptionDesc::Accept, true) | (OptionDesc::Decline, false)
        )
    });
}
#[test]
fn targeted_and_optional_only_on_third_successful_resolution() {
    let mut s = start();
    let gull = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(gull)).join(" ");
    assert!(
        text.contains("exactly 3") && text.to_lowercase().contains("may add"),
        "{text}"
    );
    for _ in 0..3 {
        use_gull(&mut s);
    }
    assert_eq!(s.st.stack.len(), 3);
    assert!(!chars(&s.st, gull).has(Keyword::Trample));
    s.pass_all().pass_all().pass_all();
    assert!(chars(&s.st, gull).has(Keyword::Trample));
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    reward(&mut s, true);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 8);
    reward(&mut other, false);
    assert!(chars(&other.st, gull).has(Keyword::Trample));
    for _ in 4..=6 {
        use_gull(&mut other);
        other.pass_all();
        assert_ne!(other.kind(), ChoiceKind::MayAbility);
        assert_eq!(other.st.player(A).mana_pool.total(), 0);
    }
}
#[test]
fn copied_ability_counts_for_the_same_source() {
    let mut s = start();
    use_gull(&mut s);
    s.pass_all();
    use_gull(&mut s);
    let id = s.st.stack.last().unwrap().id;
    s.activate("Test Glass Prism")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    reward(&mut s, true);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 8);
}
#[test]
fn no_count_for_countered_activation_or_illegal_target_and_no_shared_count_between_sources() {
    let mut s = start();
    let gull = s.find(A, Battlefield, NAME).unwrap();
    let other = s
        .options()
        .iter()
        .find_map(|o| match o {
            OptionDesc::ActivateAbility { source, .. }
                if *source != gull && s.name(*source) == NAME =>
            {
                Some(*source)
            }
            _ => None,
        })
        .unwrap();
    let activate = |s: &mut Script, src, target| {
        s.pick(
            "the specified gull",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==src),
        )
        .target_object(target)
        .pay();
    };
    activate(&mut s, gull, gull);
    let id = s.st.stack.last().unwrap().id;
    s.cast("Test Red Tape").target_object(id).pass_all();
    activate(&mut s, gull, gull);
    s.pass_all();
    activate(&mut s, other, gull);
    s.pass_all();
    activate(&mut s, gull, other);
    s.cast("Test Erosion")
        .target_object(other)
        .pass_all()
        .pass_all();
    activate(&mut s, gull, gull);
    s.pass_all();
    assert_ne!(s.kind(), ChoiceKind::MayAbility);
    activate(&mut s, gull, gull);
    s.pass_all();
    reward(&mut s, true);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 8);
}
#[test]
fn malformed_mana_and_unsupported_recipients_stay_blocked() {
    for bad in [
        GULL.replace("Optional$ True", "Optional$ Maybe"),
        GULL.replace("DB$ Mana", "DB$ Mana | Defined$ Opponent"),
        GULL.replace("DB$ Mana", "DB$ Mana | RestrictValid$ Spell.Creature"),
        GULL.replace("Count$ResolvedThisTurn", "Count$Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
