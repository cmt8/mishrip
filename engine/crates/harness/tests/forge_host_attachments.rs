//! D-786. Count the current attachments on an Equipment or Aura's host.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SUIT: &str = "Name:Test Living Coat\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ X | AddToughness$ X | AddKeyword$ Ward:2 | Description$ Text.\n\
SVar:X:Count$Valid Aura.AttachedTo Creature.EquippedBy/Plus.Y\n\
SVar:Y:Count$Valid Equipment.AttachedTo Creature.EquippedBy\n\
Oracle:Equipped creature gets +1/+1 for each Aura and Equipment attached to it and has ward {2}.\\nEquip {1}";
const CLOAK: &str = "Name:Test Bright Cloak\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ X | AddToughness$ X | Description$ Text.\n\
SVar:X:Count$Valid Aura.AttachedTo Creature.EnchantedBy,Equipment.AttachedTo Creature.EnchantedBy/Times.2\nOracle:Text.";
const FOX: &str = "Name:Test Rock Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const SILK: &str =
    "Name:Test Grey Silk\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const GEAR: &str =
    "Name:Test Shield\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const TAP: &str = "Name:Test Snare\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SUIT, CLOAK, FOX, SILK, GEAR, TAP], &[]),
        786,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc
}
#[test]
fn include_source_and_other_players_attachments_then_move_the_equipment() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Rock Fox");
    let b = sc.card(A, Battlefield, "Test Rock Fox");
    let gear = sc.card(A, Battlefield, "Test Living Coat");
    let shield = sc.card(B, Battlefield, "Test Shield");
    let silk = sc.card(B, Battlefield, "Test Grey Silk");
    sc.attach(gear, a);
    sc.attach(shield, a);
    sc.attach(silk, a);
    sc.card(B, Hand, "Test Snare");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("+1/+1 for each Aura and Equipment attached to it")
            && text.to_lowercase().contains("ward"),
        "{text}"
    );
    assert_eq!(chars(&s.st, a).power, Some(5));
    assert_eq!(chars(&s.st, b).power, Some(2));
    s.activate("Test Living Coat")
        .target_object(b)
        .pay()
        .pass_all();
    s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    assert_eq!(chars(&s.st, a).power, Some(2));
    assert_eq!(chars(&s.st, b).toughness, Some(3));
    s.pass().cast("Test Snare").target_object(b);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(!s.st.object(b).tapped);
}
#[test]
fn doubled_bonus_includes_the_enchanting_aura_and_updates_with_the_host() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Rock Fox");
    let b = sc.card(A, Battlefield, "Test Rock Fox");
    let aura = sc.card(A, Battlefield, "Test Bright Cloak");
    let shield = sc.card(A, Battlefield, "Test Shield");
    sc.attach(aura, a);
    sc.attach(shield, b);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, a).power, Some(4));
    s.activate("Test Shield").target_object(a).pay().pass_all();
    assert_eq!(chars(&s.st, a).power, Some(6));
    assert_eq!(chars(&s.st, a).toughness, Some(6));
}
#[test]
fn unrelated_hosts_further_qualifiers_and_unknown_arithmetic_are_not_accepted() {
    assert!(forge_test_blockers(SUIT).is_empty());
    for bad in [
        SUIT.replace("Creature.EquippedBy", "Creature.EnchantedBy"),
        SUIT.replace("Creature.EquippedBy", "Creature.EquippedBy+YouCtrl"),
        SUIT.replace("/Plus.Y", "/Plus.2x"),
        SUIT.replace("Equipment.AttachedTo", "Aura.AttachedTo"),
        CLOAK.replace("/Times.2", "/Times.0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2700. CR 302.6, 602.2b, 602.5b. Tapping a particular host is
// an Aura's payment, even if the host entered this turn.
const TIE: &str = "Test Ivory Tie";
const RIBBON:&str="Name:Test Ivory Tie
ManaCost:0
Types:Enchantment Aura
K:Enchant:Creature.YouCtrl:creature you control
A:AB$ Untap | Cost$ 0 | Defined$ Enchanted | ActivationLimit$ 1 | PlayerTurn$ True | SpellDescription$ Text.
A:AB$ Untap | Cost$ tapXType<1/Creature.AttachedBy+White> | CostDesc$ Tap host | ValidTgts$ Artifact,Creature,Land | ActivationLimit$ 1 | SpellDescription$ Text.
Oracle:Enchant creature you control. Untap target artifact, creature, or land.";
const MOUSE: &str = "Name:Test Ivory Mouse\nManaCost:W\nTypes:Creature Mouse\nPT:1/1\nOracle:";
fn ribbon_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RIBBON, MOUSE, FOX, TAP], &[]),
        2700,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn tap_host(s: &Script, o: &engine_core::OptionDesc) -> bool {
    matches!(o,engine_core::OptionDesc::ActivateAbility{source,ability}
        if s.name(*source)==TIE && matches!(s.st.catalog.ability(*ability),
            card_model::AbilityDef::Activated{cost,..} if cost.tap_others.is_some()))
}
#[test]
fn the_current_white_host_can_pay_while_sick_and_each_activation_has_its_own_limit() {
    use engine_core::{ChoiceKind, OptionDesc, Response};
    let mut sc = ribbon_scene();
    let other = sc.card(A, Battlefield, "Test Ivory Mouse");
    let land = sc.card(A, Battlefield, "Plains");
    sc.cards(A, Hand, &["Test Ivory Mouse", TIE]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ivory Mouse").pay().pass_all();
    let host = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != other && s.name(id) == "Test Ivory Mouse")
        .unwrap();
    s.cast(TIE).target_object(host).pass_all();
    let aura = s.find(A, Battlefield, TIE).unwrap();
    let words = rules_text(s.st.card_def(aura)).join(" ");
    assert!(words.contains("enchanted white creature"), "{words}");
    s.pick("use enchanted creature", tap_host)
        .target_object(land);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options(), &[OptionDesc::Card { card: host }]);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.st.object(host).tapped && g.st.object(land).tapped);
        assert!(!g.st.object(other).tapped);
        g.pass_all();
        assert!(!g.st.object(land).tapped);
        g.activate(TIE).pass_all();
        assert!(!g.st.object(host).tapped);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==aura)));
        for _ in 0..60 {
            if g.st.turn.active == B {
                break;
            }
            if g.kind() == ChoiceKind::DeclareAttackers {
                g.respond(Response::Pick(vec![]));
            } else {
                g.pass();
            }
        }
        g.pass();
        assert_eq!(g.who(), A);
        assert_eq!(
            g.options()
                .iter()
                .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==aura))
                .count(),
            1
        );
        g.pick("host targeting itself", tap_host)
            .target_object(host)
            .respond(Response::Pick(vec![0]));
        assert!(g.st.object(host).tapped);
        g.pass_all();
        assert!(!g.st.object(host).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_spare_white_creature_cannot_substitute_for_a_tapped_or_colorless_host() {
    for tapped in [false, true] {
        let mut sc = ribbon_scene();
        let host = sc.card(
            A,
            Battlefield,
            if tapped {
                "Test Ivory Mouse"
            } else {
                "Test Rock Fox"
            },
        );
        sc.card(A, Battlefield, "Test Ivory Mouse");
        let aura = sc.card(A, Battlefield, TIE);
        sc.attach(aura, host);
        if tapped {
            sc.tapped(host);
        }
        let mut s = Script::new(sc.build());
        assert!(!s.has(tap_host));
        s.activate(TIE).pass_all();
        assert_eq!(s.has(tap_host), tapped);
    }
}
#[test]
fn host_tap_costs_require_the_same_creature_and_an_unambiguous_control_check() {
    for bad in [
        RIBBON.replace(
            "Enchant:Creature.YouCtrl:creature you control",
            "Enchant:Creature",
        ),
        RIBBON.replace("1/Creature.AttachedBy", "2/Creature.AttachedBy"),
        RIBBON.replace("AttachedBy+White", "AttachedBy+White+Flying"),
        RIBBON.replace("AttachedBy+White", "AttachedBy+White+Black"),
        RIBBON.replace("AttachedBy+White", "AttachedBy+White+Other"),
        RIBBON.replace("1/Creature.AttachedBy", "1/Artifact.AttachedBy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
