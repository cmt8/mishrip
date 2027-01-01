//! D-958. See docs/rules-notes/d958-tap-symbol.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Test Wake Chime";
const CHIME: &str = "Name:Test Wake Chime\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Untap | Cost$ T | ValidTgts$ Creature.hasAbility Activated.hasTapCost | SpellDescription$ Text.\n\
 Oracle:{T}: Untap a creature with an ability that costs {T}.";
const ELF: &str = "Name:Test Wake Scout\nManaCost:1\nTypes:Creature Elf\nPT:1/1\n\
 A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Wake Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Wake Hawk\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 A:AB$ GainLife | Cost$ 3 T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TREE: &str =
    "Name:Test Wake Tree\nManaCost:no cost\nTypes:Land Creature Forest Dryad\nPT:0/1\nOracle:";
const EGG: &str = "Name:Test Wake Egg\nManaCost:2\nTypes:Creature Egg\nPT:0/2\n\
 A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const DRUM: &str = "Name:Test Wake Drum\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
 A:AB$ GainLife | Cost$ tapXType<1/Creature> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Wake Charm\nManaCost:2\nTypes:Artifact Equipment\n\
 S:Mode$ Continuous | AffectedDefined$ Equipped | AddAbility$ Power | Description$ Text.\n\
 SVar:Power:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HUSH: &str = "Name:Test Wake Silence\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHIME, ELF, BEAR, BIRD, TREE, EGG, DRUM, GIFT, HUSH], &[]),
        958,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, CALL);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn target(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if *t==id))
}
#[test]
fn cr_107_5_tap_symbols_even_on_tapped_or_new_creatures_or_unaffordable_abilities() {
    let mut sc = setup();
    let elf = sc.card(B, Battlefield, "Test Wake Scout");
    sc.tapped(elf);
    sc.sick(elf);
    let hawk = sc.card(A, Battlefield, "Test Wake Hawk");
    let tree = sc.card(A, Battlefield, "Test Wake Tree");
    let drum = sc.card(B, Battlefield, "Test Wake Drum");
    let egg = sc.card(A, Battlefield, "Test Wake Egg");
    let land = sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let chime = s.find(A, Battlefield, CALL).unwrap();
    let words = rules_text(s.st.card_def(chime)).join(" ");
    assert!(
        words.contains("activated ability with {T} in its cost"),
        "{words}"
    );
    s.activate(CALL);
    for id in [elf, hawk, tree] {
        assert!(target(&s, id));
    }
    for id in [egg, drum, land, chime] {
        assert!(!target(&s, id));
    }
    s.target_object(elf).pay().pass_all();
    assert!(s.st.object(chime).tapped && !s.st.object(elf).tapped);
}
#[test]
fn cr_613_1f_grants_count_and_ability_loss_matters_on_resolution() {
    let mut sc = setup();
    let bear = sc.card(A, Battlefield, "Test Wake Bear");
    let other = sc.card(A, Battlefield, "Test Wake Bear");
    let charm = sc.card(A, Battlefield, "Test Wake Charm");
    sc.attach(charm, bear);
    sc.tapped(bear);
    sc.card(B, Hand, "Test Wake Silence");
    let mut s = Script::new(sc.build());
    s.activate(CALL);
    assert!(target(&s, bear) && !target(&s, other));
    s.target_object(bear)
        .pay()
        .pass()
        .cast("Test Wake Silence")
        .target_object(bear)
        .pass_all()
        .pass_all();
    assert!(s.st.object(bear).tapped);
}
#[test]
fn cr_602_1_a_tap_payment_without_a_tap_symbol_never_opens_the_activation() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Wake Drum");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, CALL).unwrap();
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source)));
    s.pass();
}
#[test]
fn unknown_ability_conditions_are_blockers() {
    for bad in [
        "Activated",
        "Activated.!hasTapCost",
        "Activated.hasTapCost+Blue",
        "Triggered.hasTapCost",
    ] {
        assert!(!forge_test_blockers(&CHIME.replace("Activated.hasTapCost", bad)).is_empty());
    }
}
