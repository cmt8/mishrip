//! D-2126. The number of graveyard targets is bounded by twice the mana X.
use card_model::{VariableTargets, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunfall";
const SPELL: &str = "Name:Test Sunfall\nManaCost:X G\nTypes:Instant\n\
A:SP$ Charm | Choices$ Dim,Dust\n\
SVar:Dim:DB$ Pump | ValidTgts$ Creature | NumAtt$ -X | NumDef$ -X | IsCurse$ True | SubAbility$ Heal | SpellDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
SVar:Dust:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | TargetMin$ 0 | TargetMax$ Max | ValidTgts$ Card | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nSVar:Max:SVar$X/Twice\nOracle:Choose one —\\n• Text.\\n• Text.";
const CAT: &str = "Name:Test Mistcat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const COPY: &str = "Name:Test Afterglow\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, CAT, COPY], &[]),
        2126,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Graveyard, &["Forest", "Test Mistcat", "Island"]);
    }
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.cards(A, Hand, &[NAME, "Test Afterglow"]);
    sc.card(B, Battlefield, "Test Mistcat");
    sc
}
#[test]
fn cr_601_2c_mixed_graveyards_and_a_distinct_upper_bound() {
    let mut s = Script::new(setup().build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("up to twice X target cards"), "{text}");
    s.cast(NAME).mode(1).x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 4 });
    for bad in [vec![0, 0], vec![0, 1, 2, 3, 4]] {
        let h = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(s.st.state_hash(), h);
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 2, 3, 5])).pay();
        assert_eq!(g.st.stack[0].x, 2);
        g.pass_all();
        assert_eq!(g.st.zones.exile.len(), 4);
        for p in [A, B] {
            assert!(
                g.st.zones
                    .exile
                    .iter()
                    .any(|&id| g.st.object(id).owner == p)
            );
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(VariableTargets::UpToTwiceX.bounds(u32::MAX, 10), (0, 10));
}
#[test]
fn zero_targets_at_zero_and_positive_x_and_other_mode_uses_the_single_x() {
    for x in [0, 3] {
        let mut s = Script::new(setup().build());
        s.cast(NAME).mode(1).x(x);
        if x > 0 {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert!(s.st.zones.exile.is_empty());
    }
    let mut s = Script::new(setup().build());
    s.cast(NAME)
        .mode(0)
        .x(2)
        .target("Test Mistcat")
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 22);
    assert!(s.find(B, Battlefield, "Test Mistcat").is_none());
}
#[test]
fn cr_707_10_a_copy_cannot_add_targets_and_partial_illegality_keeps_the_rest() {
    let mut s = Script::new(setup().build());
    s.cast(NAME)
        .mode(1)
        .x(2)
        .respond(Response::Pick(vec![0, 1]))
        .pay();
    let original = s.st.stack[0].id;
    let other = s.find(B, Graveyard, "Island").unwrap();
    s.cast("Test Afterglow").target_object(original).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    s.target_object(other);
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 1, .. }));
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(other)
    }));
    let kept = s.st.stack[0].targets[0][1];
    s.pick("keep second target", |_, o| {
        *o == OptionDesc::Target { target: kept }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack[1].x, 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn require_an_announced_x_and_the_same_exile_link() {
    for bad in [
        SPELL.replace("X/Twice", "X/Plus.2"),
        SPELL.replace("Count$xPaid", "Count$YourLifeTotal"),
        SPELL.replace("Destination$ Exile", "Destination$ Hand"),
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
