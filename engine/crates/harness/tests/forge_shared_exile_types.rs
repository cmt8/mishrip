//! D-1797. Spell types shared with the current source's linked exiles.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TRACKER: &str = "Test Ivory Tracker";
const GOLEM: &str = "Test Quartz Golem";
const BIRD: &str = "Test Quartz Hawk";
const IDOL: &str = "Test Quartz Idol";
const HOST: &str = "Name:Test Ivory Tracker\nManaCost:0\nTypes:Creature Human Scout\nPT:1/2\nK:Haste\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Claim | TriggerDescription$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Claim | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Claim:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | Hidden$ True\n\
S:Mode$ ReduceCost | ValidCard$ Card | Type$ Spell | Amount$ Cut | Activator$ You | Description$ Text.\n\
SVar:Cut:Count$TypesSharedWith ValidExile Card.ExiledWithSource\nOracle:Text.";
const METAL: &str = "Name:Test Quartz Golem\nManaCost:2\nTypes:Artifact Creature Golem\nPT:1/1\nK:Flash\nOracle:Flash";
const HAWK: &str =
    "Name:Test Quartz Hawk\nManaCost:2\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Flash";
const TOOL: &str = "Name:Test Quartz Idol\nManaCost:1\nTypes:Artifact\nOracle:";
const GIFT: &str = "Name:Test Quartz Seal\nManaCost:1\nTypes:Enchantment\nS:Mode$ ReduceCost | ValidCard$ Creature | Activator$ You | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Quartz Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(body: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, body, HAWK, TOOL, GIFT, RETURN], &[]),
        1797,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, GOLEM);
    }
    sc.cards(A, Hand, &[TRACKER, BIRD, IDOL]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, name: &str) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
#[test]
fn cr_607_2a_one_card_can_supply_two_types_across_graveyards_and_only_for_this_controller() {
    let mut sc = scene(METAL);
    sc.card(A, Graveyard, BIRD);
    sc.card(B, Graveyard, GOLEM);
    let mut s = Script::new(sc.build());
    s.cast(TRACKER).pass_all();
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, GOLEM);
        assert!(g.find(B, Exile, GOLEM).is_some());
        assert!(g.can_cast(IDOL));
        assert!(!g.can_cast(BIRD));
        g.cast(GOLEM).pass();
        assert!(!g.can_cast(GOLEM));
        g.pass();
        assert!(g.find(A, Battlefield, GOLEM).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_205_2a_entry_and_attack_share_a_set_and_never_double_count_creature() {
    for second in [IDOL, BIRD] {
        let mut sc = scene(METAL);
        sc.card(A, Graveyard, BIRD);
        sc.cards(B, Graveyard, &[second, "Island"]);
        let mut s = Script::new(sc.build());
        s.cast(TRACKER).pass_all().pass_all();
        choose(&mut s, BIRD);
        assert!(!s.can_cast(GOLEM));
        s.pass_all()
            .pass_all()
            .pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
            )
            .pass_all();
        choose(&mut s, second);
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(s.can_cast(GOLEM), second == IDOL);
        assert!(!s.can_cast(BIRD));
    }
}
#[test]
fn cr_118_7a_add_to_existing_reductions_without_paying_for_a_colored_symbol() {
    for (cost, land, can) in [
        ("3", None, true),
        ("2 G", Some("Forest"), true),
        ("2 G", Some("Island"), false),
    ] {
        let mut sc = scene(&METAL.replace("ManaCost:2", &format!("ManaCost:{cost}")));
        if let Some(name) = land {
            sc.card(A, Battlefield, name);
        }
        sc.card(A, Battlefield, "Test Quartz Seal");
        sc.cards(A, Graveyard, &[GOLEM, "Island"]);
        let mut s = Script::new(sc.build());
        s.cast(TRACKER).pass_all().pass_all();
        choose(&mut s, GOLEM);
        assert_eq!(s.can_cast(GOLEM), can);
        if can {
            s.cast(GOLEM).pay().pass_all();
            assert!(s.find(A, Battlefield, GOLEM).is_some());
        }
    }
}
#[test]
fn cr_400_7_a_new_source_and_empty_graveyards_give_no_reduction() {
    let mut sc = scene(METAL);
    sc.card(A, Hand, "Test Quartz Recall");
    sc.card(B, Graveyard, GOLEM);
    let mut s = Script::new(sc.build());
    s.cast(TRACKER).pass_all().pass_all();
    if s.kind() == ChoiceKind::ChooseCards {
        choose(&mut s, GOLEM);
    }
    assert!(s.can_cast(GOLEM));
    // Use a fresh source. The old linked object still sits in exile.
    s.cast("Test Quartz Recall").target(TRACKER).pass_all();
    assert!(!s.can_cast(GOLEM));
    s.cast(TRACKER).pass_all().pass_all();
    if s.kind() == ChoiceKind::ChooseCards {
        choose(&mut s, "Test Quartz Recall");
    }
    assert!(!s.can_cast(GOLEM));
    assert!(s.find(B, Exile, GOLEM).is_some());
    let mut s = Script::new(scene(METAL).build());
    s.cast(TRACKER).pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast(GOLEM));
}
#[test]
fn reject_mismatched_sources_pools_or_duplicate_triggers() {
    assert!(
        forge_test_blockers(HOST).is_empty(),
        "{:?}",
        forge_test_blockers(HOST)
    );
    for bad in [
        HOST.replace("Mandatory$ True", "Mandatory$ True | DefinedPlayer$ You"),
        HOST.replace("ExiledWithSource", "IsRemembered"),
        HOST.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        HOST.replace("Activator$ You", "Activator$ Opponent"),
        HOST.replace(
            "ChangesZone | Origin$ Any | Destination$ Battlefield",
            "Attacks",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
