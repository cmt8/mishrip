//! D-2000. CR 608.2b. Count and grant only for the successful exile group.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Opening Lamp";
const LAMP:&str="Name:Test Opening Lamp
ManaCost:1
Types:Artifact
A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.YouOwn | TargetMin$ 0 | TargetMax$ Available | RememberChanged$ True | SubAbility$ Burn | SpellDescription$ Text.
SVar:Available:Count$ValidGraveyard Card.YouOwn
SVar:Burn:DB$ Mana | Amount$ Count | Produced$ G | SubAbility$ Window
SVar:Count:Remembered$Amount
SVar:Window:DB$ Effect | ForgetOnMoved$ Exile | RememberObjects$ Remembered | StaticAbilities$ Permit | SubAbility$ End
SVar:Permit:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlay$ True
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const ELF: &str = "Name:Test Lamp Elf\nManaCost:G\nTypes:Creature Elf\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Lamp Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const LIGHT: &str = "Name:Test Lamp Light\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Lamp Shade\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAMP, ELF, BIRD, LIGHT, OTHER], &[]),
        2000,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Lamp Shade");
    sc
}
fn offered(g: &Script, id: ObjectId) -> bool {
    g.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn done(g: &mut Script) {
    if matches!(g.kind(), ChoiceKind::ChooseTargets { .. }) {
        g.respond(Response::Pick(Vec::new()));
    }
}
fn mana(g: &Script) -> u32 {
    g.st.player(A).mana_pool.amounts[ManaType::Green.index()]
}

#[test]
fn cr_608_2b_an_illegal_target_exiled_by_another_spell_is_not_counted_or_granted() {
    let mut sc = setup();
    let elf = sc.card(A, Graveyard, "Test Lamp Elf");
    let bird = sc.card(A, Graveyard, "Test Lamp Bird");
    let land = sc.card(A, Graveyard, "Island");
    let enemy = sc.card(B, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert!(offered(&s, elf) && offered(&s, bird) && offered(&s, land) && !offered(&s, enemy));
    let answers = [elf, bird, land]
        .into_iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(answers));
    done(&mut s);
    assert_eq!(mana(&s), 0);
    s.cast("Test Lamp Shade").target_object(bird).pass_all();
    s.pass_all();
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(mana(&g), 2);
    assert!(g.find(A, Exile, "Test Lamp Bird").is_some());
    assert!(!g.can_cast("Test Lamp Bird"));
    g.cast("Test Lamp Elf").pay().pass_all();
    assert_eq!(mana(&g), 1);
    assert!(g.find(A, Battlefield, "Test Lamp Elf").is_some());
    let card = g.find(A, Exile, "Island").unwrap();
    g.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
    assert!(g.find(A, Battlefield, "Island").is_some());
}
#[test]
fn cr_601_2c_zero_or_only_illegal_targets_do_not_produce_mana() {
    for target in [false, true] {
        let mut sc = setup();
        let elf = sc.card(A, Graveyard, "Test Lamp Elf");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        if target {
            s.target_object(elf);
        }
        done(&mut s);
        if target {
            s.cast("Test Lamp Shade").target_object(elf).pass_all();
        }
        s.pass_all();
        assert_eq!(mana(&s), 0);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Graveyard, "Test Lamp Elf").is_some(), !target);
    }
}
#[test]
fn cr_611_2a_the_exile_permission_ends_even_for_an_instant() {
    let mut sc = setup();
    let light = sc.card(A, Graveyard, "Test Lamp Light");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("any number of target cards")
            && text.contains("your graveyard")
            && text.contains("this turn")
            && text.contains("{g} for each card exiled this way"),
        "{text}"
    );
    s.activate(NAME).target_object(light);
    done(&mut s);
    s.pass_all();
    assert!(s.can_cast("Test Lamp Light"));
    for _ in 0..100 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!s.can_cast("Test Lamp Light"));
}
#[test]
fn reject_other_limits_counts_zones_and_permissions() {
    for bad in [
        LAMP.replace(
            "Count$ValidGraveyard Card.YouOwn",
            "Count$ValidGraveyard Creature.YouOwn",
        ),
        LAMP.replace("Remembered$Amount", "Number$1"),
        LAMP.replace("Produced$ G", "Produced$ Any"),
        LAMP.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        LAMP.replace("Card.IsRemembered", "Card.YouOwn"),
        LAMP.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        LAMP.replace("TargetMin$ 0", "TargetMin$ 1"),
        LAMP.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Burn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
