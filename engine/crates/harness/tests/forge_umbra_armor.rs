//! D-357. CR 701.8, 702.89a. See docs/rules-notes/d357-umbra-armor.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BODY: &str = "Name:Test Quiet Gull\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nOracle:";
const VEIL: &str = "Name:Test Soft Veil\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Permanent:permanent\nK:Umbra armor\nOracle:Text.";
const HARD: &str = "Name:Test Hard Veil\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nK:Indestructible\nK:Umbra armor\nOracle:Text.";
const BOLT: &str = "Name:Test Large Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TICK: &str = "Name:Test Small Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Sever\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | NoRegen$ True | SpellDescription$ Text.\nOracle:Text.";
const WIPE: &str = "Name:Test Clearwater\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Fading\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumDef$ -3 | SpellDescription$ Text.\nOracle:Text.";
const MUTE: &str = "Name:Test Quiet Wind\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene(veil: &str) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, VEIL, HARD, BOLT, TICK, KILL, WIPE, FADE, MUTE], &[]),
        357,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let body = sc.card(B, Battlefield, "Test Quiet Gull");
    let aura = sc.card(A, Battlefield, veil);
    sc.attach(aura, body);
    (sc, body, aura)
}
fn survived(s: &Script, id: ObjectId) {
    assert_eq!(s.find(B, Battlefield, "Test Quiet Gull"), Some(id));
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert!(!s.st.object(id).tapped);
    assert_eq!(s.count(|e| matches!(e, Event::Regenerated { .. })), 0);
}

#[test]
fn cr_702_89a_lethal_damage_and_nonregenerable_destruction() {
    for spell in ["Test Large Spark", "Test Sever"] {
        let (mut sc, id, aura) = scene("Test Soft Veil");
        sc.cards(A, Hand, &["Test Small Spark", spell]);
        let mut s = Script::new(sc.build());
        s.cast("Test Small Spark")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.object(id).damage_marked, 1);
        s.cast(spell).target_object(id).pay().pass_all();
        survived(&s, id);
        assert_eq!(
            s.count(|e| matches!(e,Event::Replaced{source} if *source==aura)),
            1
        );
        assert!(s.find(A, Graveyard, "Test Soft Veil").is_some());
    }
}

#[test]
fn cr_616_1_enchanted_permanents_controller_selects_the_aura() {
    let (mut sc, id, first) = scene("Test Soft Veil");
    let second = sc.card(A, Battlefield, "Test Soft Veil");
    sc.attach(second, id);
    sc.card(A, Hand, "Test Large Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Large Spark")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 2);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pick(
            "second",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==second),
        );
        survived(game, id);
        assert_eq!(game.st.object(first).attached_to, Some(id));
        assert!(!game.st.objects.contains_key(&second));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_614_17c_indestructible_aura_still_clears_damage() {
    let (mut sc, id, aura) = scene("Test Hard Veil");
    sc.cards(A, Hand, &["Test Large Spark", "Test Large Spark"]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Large Spark")
            .target_object(id)
            .pay()
            .pass_all();
        survived(&s, id);
        assert_eq!(s.st.object(aura).attached_to, Some(id));
    }
}

#[test]
fn cr_614_5_aura_destruction_can_be_replaced_in_turn() {
    let (mut sc, id, aura) = scene("Test Soft Veil");
    let over = sc.card(B, Battlefield, "Test Soft Veil");
    sc.attach(over, aura);
    sc.card(A, Hand, "Test Sever");
    let mut s = Script::new(sc.build());
    s.cast("Test Sever").target_object(id).pay().pass_all();
    survived(&s, id);
    assert_eq!(s.st.object(aura).attached_to, Some(id));
    assert!(s.find(B, Graveyard, "Test Soft Veil").is_some());
}

#[test]
fn cr_122_1c_shield_counter_on_aura_can_replace_its_destruction() {
    let (mut sc, id, aura) = scene("Test Soft Veil");
    sc.counters(aura, CounterKind::SHIELD, 1);
    sc.card(A, Hand, "Test Large Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Large Spark")
        .target_object(id)
        .pay()
        .pass_all();
    survived(&s, id);
    assert_eq!(s.st.object(aura).counters_of(CounterKind::SHIELD), 0);
    assert_eq!(s.st.object(aura).attached_to, Some(id));
}

#[test]
fn cr_702_89a_simultaneous_destruction_still_saves_the_creature() {
    let (mut sc, id, _) = scene("Test Soft Veil");
    sc.card(A, Hand, "Test Clearwater");
    let mut s = Script::new(sc.build());
    s.cast("Test Clearwater").pay().pass_all();
    survived(&s, id);
    assert!(s.find(A, Graveyard, "Test Soft Veil").is_some());
}

#[test]
fn cr_701_8b_zero_toughness_or_a_silenced_aura_does_not_save_the_creature() {
    for silence in [false, true] {
        let (mut sc, id, aura) = scene("Test Soft Veil");
        sc.cards(A, Hand, &["Test Quiet Wind", "Test Sever", "Test Fading"]);
        let mut s = Script::new(sc.build());
        if silence {
            s.cast("Test Quiet Wind")
                .target_object(aura)
                .pay()
                .pass_all();
            s.cast("Test Sever").target_object(id).pay().pass_all();
        } else {
            s.cast("Test Fading").target_object(id).pay().pass_all();
        }
        assert!(s.find(B, Graveyard, "Test Quiet Gull").is_some());
        assert_eq!(
            s.count(|e| matches!(e,Event::Replaced{source} if *source==aura)),
            0
        );
    }
}

#[test]
fn reject_unknown_parameters_and_non_aura_printings() {
    for bad in [
        VEIL.replace("armor", "armor:2"),
        BODY.replace("Oracle:", "K:Umbra armor\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_303_4e_aura_grant_checks_the_host_controller_and_live_grantor() {
    const GRANT: &str = "Name:Test Veil Keeper\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\n\
        S:Mode$ Continuous | Affected$ Aura.AttachedTo Permanent.YouCtrl | AddKeyword$ Umbra armor | Description$ Text.\nOracle:Text.";
    let plain = VEIL.replace("K:Umbra armor\n", "");
    for (owner, muted, saved) in [(B, false, true), (A, false, false), (B, true, false)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[BODY, &plain, GRANT, KILL, MUTE], &[]),
            357,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        let body = sc.card(B, Battlefield, "Test Quiet Gull");
        let aura = sc.card(A, Battlefield, "Test Soft Veil");
        sc.attach(aura, body);
        let grantor = sc.card(owner, Battlefield, "Test Veil Keeper");
        sc.cards(A, Hand, &["Test Quiet Wind", "Test Sever"]);
        let mut s = Script::new(sc.build());
        if muted {
            s.cast("Test Quiet Wind")
                .target_object(grantor)
                .pay()
                .pass_all();
        }
        s.cast("Test Sever").target_object(body).pay().pass_all();
        assert_eq!(s.find(B, Battlefield, "Test Quiet Gull").is_some(), saved);
        assert!(s.find(A, Graveyard, "Test Soft Veil").is_some());
    }
}

// D-2558. See docs/rules-notes/d2558-aura-combat-host.md.
const COAT: &str = "Test Narrow Coat";
const COATING:&str="Name:Test Narrow Coat
ManaCost:0
Types:Enchantment Aura
K:Flash
K:Enchant:Creature
S:Mode$ CantAttack,CantBlock | ValidCard$ Creature.EnchantedBy+ControlledBy Player.Other | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Self | IsPresent$ Creature.YouCtrl+EnchantedBy | AddKeyword$ Umbra armor | Secondary$ True | Description$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Gull Tamer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn coat_game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, COATING, KILL, TAKE], &[]),
        2558,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn cr_303_4e_only_the_host_another_player_controls_cannot_attack_or_block() {
    for owner in [A, B] {
        let mut sc = coat_game();
        let [host, other] = sc.cards(A, Battlefield, &["Test Quiet Gull", "Test Quiet Gull"])[..]
        else {
            unreachable!()
        };
        let [blocker, spare] =
            sc.cards(B, Battlefield, &["Test Quiet Gull", "Test Quiet Gull"])[..]
        else {
            unreachable!()
        };
        let attacking = sc.card(owner, Battlefield, COAT);
        let defending = sc.card(owner, Battlefield, COAT);
        sc.attach(attacking, host);
        sc.attach(defending, blocker);
        let words = card_model::describe::rules_text(sc.st.card_def(attacking)).join(" ");
        assert!(
            words.contains("an opponent controls enchanted creature, it can't attack"),
            "{words}"
        );
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        // The engine asks one creature at a time and skips those
        // with no legal declaration. The unrelated creature follows.
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Attack {attacker,..} if *attacker==host)),
            owner == A
        );
        if owner == A {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        s.pick("ordinary attacker", |_, o| {
            *o == OptionDesc::Attack {
                attacker: other,
                defender: B,
            }
        })
        .pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Block {blocker:id,..} if *id==blocker)),
            owner == B
        );
        if owner == B {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        assert!(s.has(|_, o| matches!(o,OptionDesc::Block {blocker:id,..} if *id==spare)));
    }
}

#[test]
fn changing_control_of_the_host_switches_armor_without_changing_the_aura() {
    for holder in [A, B] {
        for take in [false, true] {
            let mut sc = coat_game();
            let host = sc.card(B, Battlefield, "Test Quiet Gull");
            sc.card(holder, Hand, COAT);
            sc.cards(A, Hand, &["Test Gull Tamer", "Test Sever"]);
            let mut s = Script::new(sc.build());
            if holder == B {
                s.pass();
            }
            s.cast(COAT).target_object(host).pay().pass_all();
            if take {
                s.cast("Test Gull Tamer")
                    .target_object(host)
                    .pay()
                    .pass_all();
            }
            let aura = s.find(holder, Battlefield, COAT).unwrap();
            assert_eq!(s.st.object(aura).attached_to, Some(host));
            let controller = if take { A } else { B };
            assert_eq!(
                engine_core::layers::chars(&s.st, host).controller,
                controller
            );
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.cast("Test Sever").target_object(host).pay().pass_all();
            assert_eq!(
                s.find(B, Battlefield, "Test Quiet Gull").is_some(),
                holder == controller
            );
            assert!(s.find(holder, Graveyard, COAT).is_some());
            s.st.check_invariants().unwrap();
        }
    }
}

#[test]
fn the_enchanted_creature_controller_test_requires_the_exact_relation() {
    for rule in [
        COATING.replace("Player.Other", "Player.Other+Opponent"),
        COATING.replace("ControlledBy Player.Other", "OwnedBy Player.Other"),
        COATING.replace("K:Enchant:Creature", "K:Enchant:Land"),
        COATING.replace("Creature.EnchantedBy+", "Creature.EnchantedByOther+"),
    ] {
        assert!(!forge_test_blockers(&rule).is_empty(), "{rule}");
    }
}
