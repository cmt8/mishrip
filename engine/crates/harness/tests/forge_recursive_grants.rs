//! D-1838. Refuse a cyclic grant before lowering another copy of its effect.
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::Battlefield};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

#[test]
fn reject_recursive_activated_grants_on_an_eight_mib_stack() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let ability = "AB$ PutCounter | Cost$ 1 | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Share | SpellDescription$ Text.";
        let face = format!("Name:Test Mirror Tutor\nManaCost:2\nTypes:Creature Wizard\nPT:1/2\n\
            A:{ability}\n\
            SVar:Share:DB$ Animate | Defined$ Targeted | Abilities$ Teach\n\
            SVar:Teach:{ability}\nOracle:Text.");
        let why = forge_test_blockers(&face);
        assert!(why.iter().any(|x| x == "granted:recursive ability"), "{why:?}");
        let indirect = face.replace("Oracle:", "SVar:Other:AB$ Animate | Cost$ 0 | ValidTgts$ Creature | Abilities$ Teach | SpellDescription$ Text.\nOracle:").replacen("Abilities$ Teach", "Abilities$ Other", 1);
        let why = forge_test_blockers(&indirect);
        assert!(why.iter().any(|x| x == "granted:recursive ability"), "{why:?}");
    }).unwrap().join().unwrap();
}

#[test]
fn independent_grants_can_share_one_svar() {
    let gift = "Name:Test Shared Lesson\nManaCost:1\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Elf.YouCtrl | AddAbility$ Learn | Description$ Text.\n\
        S:Mode$ Continuous | Affected$ Wizard.YouCtrl | AddAbility$ Learn | Description$ Text.\n\
        SVar:Learn:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let elf = "Name:Test Oak Pupil\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
    let wiz = "Name:Test Pine Pupil\nManaCost:1\nTypes:Creature Wizard\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[gift, elf, wiz], &[]),
        1838,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Shared Lesson");
    sc.card(A, Battlefield, "Test Oak Pupil");
    sc.card(A, Battlefield, "Test Pine Pupil");
    let mut s = Script::new(sc.build());
    let life = s.st.player(A).life;
    s.activate("Test Oak Pupil").pay().pass_all();
    s.activate("Test Pine Pupil").pay().pass_all();
    assert_eq!(s.st.player(A).life, life + 4);
}
