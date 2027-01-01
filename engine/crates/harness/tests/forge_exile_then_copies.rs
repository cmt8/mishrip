//! D-1591. CR 111.2, 608.2b,h, 707.2. One copy per other player.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Harbor";
const SPELL: &str = "Name:Test Glass Harbor\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand | Origin$ Battlefield | Destination$ Exile | RememberLKI$ True | SubAbility$ Share | SpellDescription$ Text.\n\
 SVar:Share:DB$ CopyPermanent | Defined$ Remembered | Controller$ NonRememberedController | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FISH: &str = "Name:Test Silver Fish\nManaCost:2\nTypes:Creature Fish\nPT:2/3\nOracle:";
const TAKE: &str = "Name:Test Net\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Release\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Forge\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const MIRROR: &str = "Name:Test Fish Mirror\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
 K:ETBReplacement:Copy:Enter:Optional\nSVar:Enter:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SPELL, FISH, TAKE, LIFT, DOUBLE, MIRROR], &[]),
        1591,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Swamp", 12);
    }
    sc.cards(A, Hand, &[NAME, "Test Release"]);
    sc
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn the_last_controller_is_excluded_and_each_creator_applies_their_replacements() {
    let mut sc = scene();
    let model = sc.card(C, Battlefield, "Test Silver Fish");
    sc.counters(model, CounterKind::PlusOne, 3);
    sc.tapped(model);
    sc.card(B, Hand, "Test Net");
    sc.card(C, Battlefield, "Test Forge");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target nonland permanent") && text.contains("other than its controller"),
        "{text}"
    );
    s.cast(NAME)
        .target_object(model)
        .pass()
        .cast("Test Net")
        .target_object(model);
    s.pass_all();
    assert_eq!(chars(&s.st, model).controller, B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(C, Exile, "Test Silver Fish").is_some());
        let mut owners = Vec::new();
        for id in copies(g) {
            let owner = g.st.object(id).owner;
            let c = chars(&g.st, id);
            assert_eq!(
                (c.controller, c.power, c.toughness),
                (owner, Some(2), Some(3))
            );
            assert!(!g.st.object(id).tapped);
            owners.push(owner);
        }
        owners.sort();
        assert_eq!(owners, [A, C, C]);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_copy_effect_on_the_original_and_a_departing_token_both_supply_copiable_values() {
    let mut sc = scene();
    let fish = sc.card(B, Battlefield, "Test Silver Fish");
    sc.cards(A, Hand, &["Test Fish Mirror", NAME]);
    let mut s = Script::new(sc.build());
    s.cast("Test Fish Mirror").pass_all();
    s.pick("fish", |_, o| *o == OptionDesc::Card { card: fish });
    let mirror = s.find(A, Battlefield, "Test Fish Mirror").unwrap();
    s.cast(NAME).target_object(mirror).pass_all();
    assert!(s.find(A, Exile, "Test Fish Mirror").is_some());
    assert_eq!(copies(&s).len(), 2);
    for id in copies(&s) {
        assert_eq!(chars(&s.st, id).name, "Test Silver Fish");
        assert_ne!(s.st.object(id).owner, A);
    }
    let copy = copies(&s)[0];
    s.cast(NAME).target_object(copy).pass_all();
    assert!(!s.st.still_there(copy));
    assert_eq!(copies(&s).len(), 3);
    assert!(
        copies(&s)
            .iter()
            .all(|&id| chars(&s.st, id).name == "Test Silver Fish")
    );
}

#[test]
fn lands_are_not_targets_and_an_illegal_target_gives_nobody_a_copy() {
    let mut sc = scene();
    let fish = sc.card(A, Battlefield, "Test Silver Fish");
    sc.card(C, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(fish)
        .cast("Test Release")
        .target_object(fish)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Silver Fish").is_some());
    assert!(copies(&s).is_empty());
}

#[test]
fn the_exile_and_copy_instructions_must_refer_to_the_same_departed_permanent() {
    for bad in [
        SPELL.replace("RememberLKI", "RememberChanged"),
        SPELL.replace("Defined$ Remembered", "Defined$ Self"),
        SPELL.replace("DB$ CopyPermanent", "DB$ CopyPermanent | NumCopies$ 2"),
        SPELL.replace("Destination$ Exile", "Destination$ Graveyard"),
        SPELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SPELL.replace("Origin$ Battlefield", "Origin$ Battlefield | TargetMin$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
