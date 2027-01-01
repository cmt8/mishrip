//! D-1693. See docs/rules-notes/d1693-enchanted-controller.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DRAIN: &str = "Name:Test Jade Balance\nManaCost:0\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.EnchantedPlayerCtrl | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.\n\
SVar:Drain:DB$ LoseLife | Defined$ TriggeredCardController | LifeAmount$ 2 | SubAbility$ Mend\n\
SVar:Mend:DB$ GainLife | Defined$ You | LifeAmount$ 1\nOracle:Whenever a creature enchanted player controls enters, that player loses 2 life and you gain 1 life.";
const LAND: &str = "Name:Test Jade Grove\nManaCost:0\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Land.EnchantedPlayerCtrl | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ Token | TokenScript$ g_1_1_test_jade | TokenOwner$ You\nOracle:Text.";
const SHRINK: &str = "Name:Test Jade Thorn\nManaCost:0\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
S:Mode$ Continuous | Affected$ Creature.EnchantedPlayerCtrl | AddPower$ -1 | AddToughness$ -1 | Description$ Text.\nOracle:Text.";
const CUB: &str =
    "Name:Test Jade Cub\nManaCost:no cost\nTypes:Creature Cat\nPT:1/1\nK:Decayed\nOracle:Decayed";
const TIGER: &str = "Name:Test Jade Tiger\nManaCost:0\nTypes:Creature Cat\nPT:3/3\nOracle:";
const STEAL: &str = "Name:Test Jade Exchange\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Jade Chisel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[DRAIN, LAND, SHRINK, TIGER, STEAL, BREAK],
            &[("g_1_1_test_jade", CUB)],
        ),
        1693,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc
}
#[test]
fn a_land_triggers_only_for_the_attached_player_and_the_aura_controller_creates() {
    for p in [A, B, C] {
        let mut sc = scene(p);
        let source = sc.card(A, Battlefield, "Test Jade Grove");
        sc.attach_to_player(source, B);
        sc.card(p, Hand, "Forest");
        sc.card(p, Hand, "Test Jade Tiger");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("land enchanted player controls"), "{text}");
        s.cast("Test Jade Tiger").pay().pass_all();
        assert!(s.st.stack.is_empty());
        s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        assert_eq!(s.st.stack.len(), usize::from(p == B));
        if p == B {
            s.pass_all();
            let token = *s.st.zones.battlefield.last().unwrap();
            assert!(s.st.object(token).is_token);
            let c = chars(&s.st, token);
            assert_eq!(c.controller, A);
            assert!(c.has(Keyword::Decayed));
        }
    }
}
#[test]
fn that_player_is_fixed_even_after_a_control_change_and_the_aura_leaves() {
    let mut sc = scene(B);
    let source = sc.card(A, Battlefield, "Test Jade Balance");
    sc.attach_to_player(source, B);
    sc.card(B, Hand, "Test Jade Tiger");
    sc.cards(C, Hand, &["Test Jade Exchange", "Test Jade Chisel"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Jade Tiger").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let tiger = s.find(B, Battlefield, "Test Jade Tiger").unwrap();
    s.pass()
        .cast("Test Jade Exchange")
        .target_object(tiger)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, tiger).controller, C);
    s.pass()
        .cast("Test Jade Chisel")
        .target_object(source)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(source));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [41, 38, 40]);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn static_effect_follows_current_control_not_owner_or_aura_controller() {
    let mut sc = scene(A);
    let first = sc.card(A, Battlefield, "Test Jade Tiger");
    let second = sc.card(B, Battlefield, "Test Jade Tiger");
    let third = sc.card(C, Battlefield, "Test Jade Tiger");
    sc.cards(A, Hand, &["Test Jade Thorn", "Test Jade Exchange"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Jade Thorn").target_player(B).pay().pass_all();
    let stats = |s: &Script| [first, second, third].map(|id| chars(&s.st, id).power.unwrap());
    assert_eq!(stats(&s), [3, 2, 3]);
    s.cast("Test Jade Exchange")
        .target_object(second)
        .pay()
        .pass_all();
    assert_eq!(stats(&s), [3, 3, 3]);
}
#[test]
fn reject_nonplayer_auras_unrelated_zones_and_ambiguous_controller_references() {
    assert!(forge_test_blockers(DRAIN).is_empty());
    for bad in [
        DRAIN.replace("Enchant:Player", "Enchant:Creature"),
        SHRINK.replace("Enchant:Player", "Enchant:Creature"),
        DRAIN.replace("Origin$ Any", "Origin$ Graveyard"),
        DRAIN.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        DRAIN.replace("that player", "its controller"),
        DRAIN.replace(
            "Creature.EnchantedPlayerCtrl",
            "Creature.EnchantedPlayerCtrl+nonToken",
        ),
        SHRINK.replace("EnchantedPlayerCtrl", "EnchantedPlayerOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2634. Check control immediately before death and resolve
// the two instructions independently.
const WEB: &str = "Name:Test Jade Net\nManaCost:1\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
T:Mode$ ChangesZone | ValidCard$ Creature.EnchantedPlayerCtrl+!token | TriggerZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | Execute$ Away | TriggerDescription$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredCard | SubAbility$ Hatch\n\
SVar:Hatch:DB$ Token | TokenScript$ g_1_1_test_jade\nOracle:Text.";
const KILL: &str = "Name:Test Jade Claw\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Jade Rescue\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Jade Wind\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature,Enchantment | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Test Jade Tiger";
const NET: &str = "Test Jade Net";
fn net_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[WEB, TIGER, KILL, LIFT, SWEEP, STEAL, BREAK, LAND],
            &[("g_1_1_test_jade", CUB)],
        ),
        2634,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let aura = sc.card(A, Battlefield, NET);
    sc.attach_to_player(aura, B);
    sc.cards(
        A,
        Hand,
        &["Test Jade Claw", "Test Jade Rescue", "Test Jade Wind"],
    );
    sc
}
fn cubs(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token && chars(&s.st, id).controller == A)
        .count()
}
#[test]
fn cr_603_10a_an_enchanted_players_controller_filter_looks_back_at_both_departures() {
    let mut sc = net_scene();
    sc.card(B, Battlefield, CAT);
    sc.card(C, Battlefield, CAT);
    let mut s = Script::new(sc.build());
    let aura = s.find(A, Battlefield, NET).unwrap();
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("nontoken creature enchanted player controls dies")
            && text.contains("exile")
            && text.contains("create"),
        "{text}"
    );
    s.cast("Test Jade Wind")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert!(s.find(A, Graveyard, NET).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(B, Exile, CAT).is_some());
    assert!(s.find(C, Graveyard, CAT).is_some());
    assert_eq!(cubs(&s), 1);
}

#[test]
fn cr_603_10a_enchanted_player_control_wins_over_ownership_in_both_directions() {
    for (owner, controller) in [(C, B), (B, C)] {
        let mut sc = net_scene();
        let creature = sc.card(owner, Battlefield, CAT);
        sc.card(controller, Hand, "Test Jade Exchange");
        let mut s = Script::new(sc.build());
        while s.who() != controller {
            s.pass();
        }
        s.cast("Test Jade Exchange")
            .target_object(creature)
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, creature).controller, controller);
        s.cast("Test Jade Claw")
            .target_object(creature)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(controller == B));
        if controller == B {
            s.pass_all();
            assert_eq!(cubs(&s), 1);
            assert!(s.find(owner, Exile, CAT).is_some());
        } else {
            assert!(s.find(owner, Graveyard, CAT).is_some());
        }
    }
}

#[test]
fn exile_is_independent_of_token_creation_and_the_aura_can_leave_after_death() {
    let mut sc = net_scene();
    let creature = sc.card(B, Battlefield, CAT);
    sc.card(A, Hand, "Test Jade Chisel");
    let mut s = Script::new(sc.build());
    let aura = s.find(A, Battlefield, NET).unwrap();
    s.cast("Test Jade Claw")
        .target_object(creature)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let card = s.find(B, Graveyard, CAT).unwrap();
    s.cast("Test Jade Rescue")
        .target_object(card)
        .pay()
        .pass_all()
        .cast("Test Jade Chisel")
        .target_object(aura)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert!(game.find(B, Hand, CAT).is_some());
        assert_eq!(cubs(game), 1);
        assert!(game.find(B, Exile, CAT).is_none());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_trigger_per_nontoken_creature_even_when_a_token_dies_in_the_same_batch() {
    let mut sc = net_scene();
    let source = sc.card(B, Battlefield, "Test Jade Grove");
    sc.attach_to_player(source, A);
    sc.card(A, Hand, "Forest");
    sc.cards(B, Battlefield, &[CAT, CAT]);
    let mut s = Script::new(sc.build());
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }))
        .pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).is_token && chars(&s.st, id).controller == B)
    );
    s.cast("Test Jade Wind")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    if s.kind() == engine_core::ChoiceKind::OrderTriggers {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(cubs(&s), 2);
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn ownership_typo_and_conditional_rewards_are_not_generic_controller_death_filters() {
    for bad in [
        WEB.replace("EnchantedPlayerCtrl", "EnchantedPlayerCtr"),
        WEB.replace("Enchant:Player", "Enchant:Creature"),
        WEB.replace("Defined$ TriggeredCard", "Defined$ Self"),
        WEB.replace("TokenScript$", "ConditionPresent$ Card | TokenScript$"),
        WEB.replace("Origin$ Graveyard", "Origin$ Hand"),
    ] {
        assert!(
            !harness::forge_test_blockers_with_tokens(&bad, &[("g_1_1_test_jade", CUB)]).is_empty(),
            "{bad}"
        );
    }
}
