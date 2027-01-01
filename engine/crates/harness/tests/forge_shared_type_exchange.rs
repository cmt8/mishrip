//! D-2803. CR 110.4, 115.3, 115.7d, 205.2a, 601.2c, 608.2b,h and 701.12.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TIDE: &str = "Test Hill Tide";
const WAVE: &str = "Test Hill Wave";
const ECHO: &str = "Test Hill Echo";
const MIST: &str = "Test Hill Mist";
const FOX: &str = "Test Hill Fox";
const FISH: &str = "Test Hill Fish";
const STONE: &str = "Test Hill Stone";
const ROD: &str = "Test Hill Rod";
const POND: &str = "Test Hill Pond";
const SHRINE: &str = "Test Hill Shrine";
const CHANGE: &str = "Name:Test Hill Tide\nManaCost:0\nTypes:Instant\nA:SP$ ExchangeControl | ValidTgts$ Permanent | TargetMin$ 2 | TargetMax$ 2 | TargetsWithSameCardType$ True | SpellDescription$ Text.\nOracle:Select two permanents that share a permanent type.";
const COPY: &str = "Name:Test Hill Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const ALTER: &str = "Name:Test Hill Mist\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let card = CHANGE
        .replace(TIDE, WAVE)
        .replace("a permanent type", "a card type");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[
                CHANGE,
                &card,
                COPY,
                ALTER,
                "Name:Test Hill Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:",
                "Name:Test Hill Fish\nManaCost:0\nTypes:Artifact Creature Fish\nPT:1/1\nOracle:",
                "Name:Test Hill Stone\nManaCost:0\nTypes:Legendary Artifact\nOracle:",
                "Name:Test Hill Shrine\nManaCost:0\nTypes:Legendary Enchantment\nOracle:",
                "Name:Test Hill Rod\nManaCost:0\nTypes:Kindred Artifact Fish\nOracle:",
                "Name:Test Hill Pond\nManaCost:0\nTypes:Kindred Enchantment Fish\nOracle:",
            ],
            &[],
        ),
        2803,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(A, Hand, &[TIDE, WAVE, ECHO, MIST]);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(o)} if *o==id))
}
#[test]
fn kindred_is_a_card_type_only_and_legendary_is_neither() {
    let mut sc = scene();
    sc.card(B, Battlefield, STONE);
    sc.card(C, Battlefield, SHRINE);
    let s = Script::new(sc.build());
    assert!(!s.can_cast(TIDE) && !s.can_cast(WAVE));
    let mut sc = scene();
    let rod = sc.card(B, Battlefield, ROD);
    let pond = sc.card(C, Battlefield, POND);
    let mut s = Script::new(sc.build());
    for (name, label) in [(TIDE, "permanent"), (WAVE, "card")] {
        let text = rules_text(s.st.card_def(s.find(A, Hand, name).unwrap())).join(" ");
        assert!(
            text.contains(&format!("two target permanents that share a {label} type")),
            "{text}"
        );
    }
    assert!(!s.can_cast(TIDE));
    s.cast(WAVE)
        .target_object(rod)
        .target_object(pond)
        .pass_all();
    assert_eq!(
        (controller_of(&s.st, rod), controller_of(&s.st, pond)),
        (C, B)
    );
}
#[test]
fn first_pick_leaves_a_partner_and_a_pair_may_have_one_controller() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, FOX);
    let fish = sc.card(A, Battlefield, FISH);
    let stone = sc.card(C, Battlefield, STONE);
    let pond = sc.card(C, Battlefield, POND);
    let mut s = Script::new(sc.build());
    s.cast(TIDE);
    assert!(offered(&s, fox) && offered(&s, fish) && offered(&s, stone));
    assert!(!offered(&s, pond));
    s.target_object(fish);
    assert!(offered(&s, fox) && offered(&s, stone));
    assert!(!offered(&s, fish) && !offered(&s, pond));
    s.target_object(fox).pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::ControlChanged { .. } | Event::Fizzled { .. })),
        0
    );
}
#[test]
fn removing_the_only_common_type_in_response_invalidates_both_targets() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, FOX);
    let fish = sc.card(C, Battlefield, FISH);
    let mut s = Script::new(sc.build());
    s.cast(TIDE).target_object(fox).target_object(fish);
    s.cast(MIST).target_object(fox).pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(
        (controller_of(&s.st, fox), controller_of(&s.st, fish)),
        (B, C)
    );
}
#[test]
fn a_copy_may_change_both_targets_to_a_different_common_type() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, FOX);
    let fish = sc.card(C, Battlefield, FISH);
    let stone = sc.card(A, Battlefield, STONE);
    let rod = sc.card(B, Battlefield, ROD);
    let mut s = Script::new(sc.build());
    s.cast(TIDE).target_object(fox).target_object(fish);
    let spell = s.st.stack[0].id;
    s.cast(ECHO)
        .target_object(spell)
        .pass_all()
        .target_object(stone);
    assert!(!offered(&s, fox) && offered(&s, fish) && offered(&s, rod));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(rod).pass_all().pass_all();
        assert_eq!(
            (controller_of(&g.st, stone), controller_of(&g.st, rod)),
            (B, A)
        );
        assert_eq!(
            (controller_of(&g.st, fox), controller_of(&g.st, fish)),
            (C, B)
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn ambiguous_or_incomplete_type_restrictions_stay_blocked() {
    assert!(forge_test_blockers(CHANGE).is_empty());
    for bad in [
        CHANGE.replace("a permanent type", "a creature type"),
        CHANGE.replace(
            "a permanent type",
            "a permanent type and that share a card type",
        ),
        CHANGE.replace("TargetMin$ 2", "TargetMin$ 1"),
        CHANGE.replace(
            "TargetsWithSameCardType$ True",
            "TargetsWithSameCardType$ False",
        ),
        CHANGE.replace(
            "TargetsWithSameCardType$ True",
            "TargetsWithSharedCardType$ ParentTarget",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
