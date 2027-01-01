//! D-924. CR 115.10, 120.9, 400.7 and 608.2h.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Echo Mage";
const MAGE: &str = "Name:Test Echo Mage\nManaCost:1 R\nTypes:Creature Wizard\nPT:1/4\n\
 T:Mode$ DamageDone | ValidSource$ Card.Other+YouCtrl,Emblem.YouCtrl | ValidTarget$ Player,Permanent | TriggerZones$ Battlefield | DamageAmount$ EQ1 | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ DealDamage | NumDmg$ 2 | Defined$ TriggeredTarget\n\
 A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Reed Ping\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Reed Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ALL: &str = "Name:Test Reed Flood\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature.OppCtrl | ValidPlayers$ Opponent | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Reed Ice\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Reed Sneak\nManaCost:0\nTypes:Creature Fox\nPT:2/4\nK:Hexproof\nOracle:Text.";
const WALKER: &str = "Name:Test Reed Seer\nManaCost:0\nTypes:Legendary Planeswalker Toy\nLoyalty:4\n\
 A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FLICKER: &str = "Name:Test Reed Blink\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MAGE, ONE, TWO, ALL, SHIELD, FOX, WALKER, FLICKER], &[]),
        924,
    );
    for p in [A, B, C] {
        sc.library(p, "Mountain", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Reed Ping", "Test Reed Ice", "Test Reed Blink"],
    );
    sc
}
#[test]
fn untargeted_followups_identify_each_recipient_including_hexproof() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Reed Flood");
    let fox = sc.card(C, Battlefield, "Test Reed Sneak");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("another source you control deals exactly 1 damage to a permanent or player"),
        "{text}"
    );
    assert!(text.contains("to that permanent or player"));
    s.cast("Test Reed Flood").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 3);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Order(vec![2, 1, 0]))
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(B).life, 37);
        assert_eq!(g.st.player(C).life, 37);
        assert_eq!(g.st.object(fox).damage_marked, 3);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn two_equal_names_are_distinct_sources_but_the_same_object_is_excluded() {
    for another in [true, false] {
        let mut sc = scene();
        if another {
            sc.card(A, Battlefield, NAME);
        }
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_player(B).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(another));
        if another {
            s.pass_all();
        }
        assert_eq!(s.st.player(B).life, if another { 37 } else { 39 });
    }
}
#[test]
fn use_actual_damage_check_source_controller_and_reapply_prevention() {
    for (source, prevent, expected) in [(A, true, 38), (A, false, 38), (B, true, 39)] {
        let mut sc = scene();
        sc.turn(source, Step::PrecombatMain);
        sc.cards(source, Hand, &["Test Reed Ice", "Test Reed Bolt"]);
        let mut s = Script::new(sc.build());
        if prevent {
            s.cast("Test Reed Ice").target_player(C).pay().pass_all();
        }
        s.cast("Test Reed Bolt").target_player(C).pay().pass_all();
        if prevent && source == A {
            assert_eq!(s.st.stack.len(), 1);
            s.cast("Test Reed Ice")
                .target_player(C)
                .pay()
                .pass_all()
                .pass_all();
        }
        assert_eq!(s.st.player(C).life, expected);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn ignore_a_new_permanent_but_allow_a_departed_source() {
    for blink_source in [true, false] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Reed Sneak");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, NAME).unwrap();
        s.cast("Test Reed Ping").target_object(fox).pay().pass_all();
        s.cast("Test Reed Blink")
            .target_object(if blink_source { source } else { fox })
            .pay()
            .pass_all();
        s.pass_all();
        let current = s.find(A, Battlefield, "Test Reed Sneak").unwrap();
        assert_eq!(current == fox, blink_source);
        assert_eq!(
            s.st.object(current).damage_marked,
            if blink_source { 3 } else { 0 }
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn a_planeswalker_loses_loyalty() {
    let mut sc = scene();
    let walker = sc.card(B, Battlefield, "Test Reed Seer");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    s.cast("Test Reed Ping")
        .target_object(walker)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 1);
}
#[test]
fn a_departed_player_is_not_replaced_by_the_dealer() {
    let mut sc = scene();
    sc.life(B, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Reed Ping").target_player(B).pay().pass_all();
    assert!(s.st.player(B).has_lost);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(C).life), (40, 40));
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unmatched_source_filters_and_assumptions_about_the_recipient() {
    for card in [
        MAGE.replace("Emblem.YouCtrl", "Emblem.OppCtrl"),
        MAGE.replace("Player,Permanent", "Player,Creature"),
        MAGE.replace("DealDamage | NumDmg$ 2", "GainLife | LifeAmount$ 2"),
        MAGE.replace("TriggeredTarget", "TriggeredTargetController"),
        MAGE.replace("TriggeredTarget", "TriggeredCard"),
        MAGE.replace("EQ1", "EQX"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
