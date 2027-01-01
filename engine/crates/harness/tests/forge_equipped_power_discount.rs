//! D-2378. See docs/rules-notes/d2378-equipped-power.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR:&str="Name:Test Mirror Spear
ManaCost:2
Types:Artifact Equipment
S:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ Strength | Description$ Text.
K:Equip:2
AlternateMode:Adventure
SVar:Strength:Equipped$CardPower
Oracle:Text.

ALTERNATE

Name:Test Mirror Journey
ManaCost:3 U
Types:Sorcery Adventure
A:SP$ Mill | NumCards$ 6 | RememberMilled$ True | SubAbility$ Take | SpellDescription$ Text.
SVar:Take:DB$ ChangeZoneAll | ChangeType$ Instant.IsRemembered,Sorcery.IsRemembered | Origin$ Graveyard,Exile | Destination$ Hand | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const FOX: &str = "Name:Test Mirror Fox
ManaCost:3 U
Types:Creature Fox
PT:2/3
Oracle:Text.";
const FOG: &str = "Name:Test Mirror Fog
ManaCost:3 U
Types:Instant
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const WISH: &str = "Name:Test Mirror Wish
ManaCost:X U
Types:Sorcery
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
fn setup(fox: &str, islands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GEAR, fox, FOG, WISH], &[]),
        2378,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    for _ in 0..islands {
        sc.card(A, Battlefield, "Island");
    }
    sc
}
#[test]
fn adventure_mills_then_the_front_can_be_cast_equipped_and_reduce_the_recovered_spell() {
    let mut sc = setup(FOX, 9);
    sc.card(A, Hand, "Test Mirror Spear");
    let fox = sc.card(A, Battlefield, "Test Mirror Fox");
    sc.counters(fox, PlusOne, 1);
    sc.cards(A, Library, &["Test Mirror Fog", "Test Mirror Fox"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Mirror Journey")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert!(s.find(A, Exile, "Test Mirror Spear").is_some());
    assert!(s.find(A, Hand, "Test Mirror Fog").is_some());
    assert!(s.find(A, Graveyard, "Test Mirror Fox").is_some());
    s.cast("Test Mirror Spear").pay().pass_all();
    let gear = s.find(A, Battlefield, "Test Mirror Spear").unwrap();
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(text.contains("equipped creature's power"), "{text}");
    assert!(!s.can_cast("Test Mirror Fog"));
    s.activate("Test Mirror Spear")
        .target_object(fox)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(gear).attached_to, Some(fox));
    s.cast("Test Mirror Fog").pay();
    let spell = s.find(A, Stack, "Test Mirror Fog").unwrap();
    assert_eq!(chars(&s.st, spell).mana_value(), 4);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn the_equipment_controller_gets_the_discount_regardless_of_the_creature_controller() {
    for (controller, host, attached, blue, ok) in [
        (A, B, true, true, true),
        (A, A, true, true, true),
        (B, A, true, true, false),
        (A, A, false, true, false),
        (A, A, true, false, false),
    ] {
        let mut sc = setup(FOX, usize::from(blue));
        if !blue {
            sc.card(A, Battlefield, "Forest");
        }
        let gear = sc.card(controller, Battlefield, "Test Mirror Spear");
        let fox = sc.card(host, Battlefield, "Test Mirror Fox");
        sc.counters(fox, PlusOne, 4);
        if attached {
            sc.attach(gear, fox);
        }
        sc.cards(A, Hand, &["Test Mirror Fox", "Test Mirror Fog"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Mirror Fog"), ok);
        assert!(!s.can_cast("Test Mirror Fox"));
        if ok {
            s.cast("Test Mirror Fog").pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn hand_size_counts_the_announced_spell_on_the_stack() {
    let dynamic=FOX.replace("PT:2/3","PT:*/3\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ N | Description$ Text.\nSVar:N:Count$CardsInYourHand");
    for extra in [2, 3] {
        let mut sc = setup(&dynamic, 1);
        let gear = sc.card(A, Battlefield, "Test Mirror Spear");
        let fox = sc.card(A, Battlefield, "Test Mirror Fox");
        sc.attach(gear, fox);
        sc.card(A, Hand, "Test Mirror Fog");
        for _ in 0..extra {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Mirror Fog"), extra == 3);
        if extra == 3 {
            s.cast("Test Mirror Fog").pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn a_negative_power_neither_increases_nor_reduces_the_price() {
    let negative = FOX.replace("PT:2/3", "PT:-2/3");
    for islands in [3, 4] {
        let mut sc = setup(&negative, islands);
        let gear = sc.card(A, Battlefield, "Test Mirror Spear");
        let fox = sc.card(A, Battlefield, "Test Mirror Fox");
        sc.attach(gear, fox);
        sc.card(A, Hand, "Test Mirror Fog");
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Mirror Fog"), islands == 4);
    }
}
#[test]
fn sacrificing_the_host_for_mana_preserves_the_announced_value_and_discount() {
    let sacrifice = FOX.replace(
        "PT:2/3",
        "PT:3/3\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.",
    );
    let mut sc = setup(&sacrifice, 0);
    let gear = sc.card(A, Battlefield, "Test Mirror Spear");
    let fox = sc.card(A, Battlefield, "Test Mirror Fox");
    sc.attach(gear, fox);
    sc.card(A, Hand, "Test Mirror Wish");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Wish");
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.x(3).pay();
        assert!(g.find(A, Graveyard, "Test Mirror Fox").is_some());
        assert_eq!(g.st.object(gear).attached_to, None);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_source_expression_and_controller_must_match() {
    for bad in [
        GEAR.replace("Artifact Equipment", "Artifact")
            .replace("K:Equip:2\n", ""),
        GEAR.replace("Activator$ You", "Activator$ Opponent"),
        GEAR.replace("Equipped$CardPower", "Equipped$CardToughness"),
        GEAR.replace("Equipped$CardPower", "Equipped$CardPower/Minus.1"),
        GEAR.replace("Type$ Spell", "Type$ Spell | EffectZone$ Command"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
