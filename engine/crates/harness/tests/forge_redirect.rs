//! D-266. See docs/rules-notes/d266-redirect.md.
use engine_core::events::DamageTarget;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD: &str = "Name:Test Glaze Watcher\nManaCost:0\nTypes:Creature Human\nPT:1/12\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | DamageTarget$ Self | ReplaceWith$ Take | Description$ Text.\n\
    SVar:Take:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Self\nOracle:Text.";
const AURA: &str = "Name:Test Frozen Link\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.EnchantedBy | DamageTarget$ ReplacedTargetController | ReplaceWith$ Link | Description$ Text.\n\
    SVar:Link:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedTargetController\nOracle:Text.";
const SHIELD: &str = "Name:Test Hollow Plate\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | DamageTarget$ Equipped | IsPresent$ Card.equipping | PresentDefined$ Self | ReplaceWith$ Plate | Description$ Text.\n\
    SVar:Plate:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Equipped\nOracle:Text.";
const STONE: &str = "Name:Test Core Stone\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const SENTRY: &str =
    "Name:Test Soft Sentry\nManaCost:0\nTypes:Creature Human\nPT:4/8\nK:Lifelink\nOracle:Text.";
const DRAW: &str = "Name:Test False Beacon\nManaCost:0\nTypes:Instant\n\
    A:SP$ Effect | ValidTgts$ Creature | ReplacementEffects$ Watch | RememberObjects$ Targeted | SpellDescription$ Text.\n\
    SVar:Watch:Event$ DamageDone | ValidTarget$ You | DamageTarget$ Remembered | ReplaceWith$ Move | Description$ Text.\n\
    SVar:Move:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Remembered\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![STONE, SENTRY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        266,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Core Stone");
    sc
}

#[test]
fn redirect_preserves_combat_source_lifelink_and_checks_unblocked() {
    let guard=GUARD.replace("ValidTarget$ You","IsPresent$ Card.Self+untapped | IsCombat$ True | ValidSource$ Creature.unblocked | ValidTarget$ You");
    for block in [false, true] {
        let mut sc = scene(&[&guard]);
        let attacker = sc.card(A, Battlefield, "Test Soft Sentry");
        let guard = sc.card(B, Battlefield, "Test Glaze Watcher");
        let other = sc.card(B, Battlefield, "Test Soft Sentry");
        let mut s = Script::new(sc.build());
        for _ in 0..80 {
            if s.st.turn.step == Step::EndOfCombat {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                    matches!(o, OptionDesc::Attack { defender: B, .. })
                }),
                ChoiceKind::DeclareBlockers
                    if block
                        && s.has(
                            |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==other),
                        ) =>
                {
                    s.pick(
                        "block",
                        |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==other),
                    )
                }
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
                kind => panic!("{kind:?}"),
            };
        }
        let recipient = if block { other } else { guard };
        assert_eq!(s.st.player(A).life, 44);
        assert_eq!(s.st.object(recipient).damage_marked, 4);
        assert!(s.events.iter().any(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Object(id),combat:true,amount:4} if *source==attacker && *id==recipient)));
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::DamagePrevented { .. }))
        );
    }
}

#[test]
fn two_redirects_do_not_repeat_on_the_same_damage() {
    let mut sc = scene(&[GUARD, AURA]);
    let guard = sc.card(B, Battlefield, "Test Glaze Watcher");
    let aura = sc.card(A, Battlefield, "Test Frozen Link");
    sc.attach(aura, guard);
    let mut s = Script::new(sc.build());
    s.cast("Test Core Stone").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.object(guard).damage_marked, 0);
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::Replaced { .. }))
            .count(),
        2
    );
}

#[test]
fn current_attachment_and_other_replacements_checked_again_on_redirect() {
    let veil = "Name:Test Clear Ice\nManaCost:0\nTypes:Artifact\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature.YouCtrl | PreventionEffect$ True | ReplaceWith$ Chill | Description$ Text.\n\
        SVar:Chill:DB$ ReplaceDamage | Amount$ 2\nOracle:Text.";
    for attached in [true, false] {
        let mut sc = scene(&[SHIELD, veil]);
        let shield = sc.card(B, Battlefield, "Test Hollow Plate");
        let body = sc.card(B, Battlefield, "Test Soft Sentry");
        sc.card(B, Battlefield, "Test Clear Ice");
        if attached {
            sc.attach(shield, body);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Core Stone").target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).life, if attached { 40 } else { 35 });
        assert_eq!(
            s.st.object(body).damage_marked,
            if attached { 3 } else { 0 }
        );
    }
}

#[test]
fn lasting_uses_object_identity_and_ignores_a_departed_recipient() {
    let retreat = "Name:Test Fallen Trail\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for leaves in [true, false] {
        let mut sc = scene(&[DRAW, retreat]);
        let id = sc.card(A, Battlefield, "Test Soft Sentry");
        sc.cards(A, Hand, &["Test False Beacon", "Test Fallen Trail"]);
        let mut s = Script::new(sc.build());
        s.cast("Test False Beacon")
            .target_object(id)
            .pay()
            .pass_all();
        if leaves {
            s.cast("Test Fallen Trail")
                .target_object(id)
                .pay()
                .pass_all();
            s.cast("Test Soft Sentry").pay().pass_all();
        }
        s.cast("Test Core Stone").target_player(A).pay().pass_all();
        let after = s.find(A, Battlefield, "Test Soft Sentry").unwrap();
        assert_eq!(s.st.player(A).life, if leaves { 35 } else { 40 });
        assert_eq!(s.st.object(after).damage_marked, if leaves { 0 } else { 5 });
    }
}

#[test]
fn the_affected_player_chooses_one_recipient_and_can_replay() {
    let second = GUARD.replace("Glaze Watcher", "Ice Watcher");
    let mut sc = scene(&[GUARD, &second]);
    let first = sc.card(B, Battlefield, "Test Glaze Watcher");
    let other = sc.card(B, Battlefield, "Test Ice Watcher");
    let mut s = Script::new(sc.build());
    s.cast("Test Core Stone").target_player(B).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for play in [&mut s, &mut restored] {
        play.pick(
            "take",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==other),
        );
        assert_eq!(play.st.object(first).damage_marked, 0);
        assert_eq!(play.st.object(other).damage_marked, 5);
        assert_eq!(play.st.player(B).life, 40);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn reject_disagreement_partial_and_optional_forms() {
    for card in [
        GUARD.replace("VarValue$ Self", "VarValue$ You"),
        GUARD.replace("VarType$ Card", "VarType$ Player"),
        GUARD.replace("DamageTarget$ Self", "DamageTarget$ Self | Optional$ True"),
        GUARD.replace("VarValue$ Self", "VarValue$ Self | SubAbility$ Again"),
        GUARD.replace("DB$ ReplaceEffect", "DB$ ReplaceSplitDamage"),
        GUARD.replace("DamageTarget$ Self", "DamageTarget$ Remembered"),
        DRAW.replace("RememberObjects$ Targeted | ", ""),
        SHIELD.replace("Card.equipping", "Card.tapped"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn spell_controller_and_damage_recipient_are_independent() {
    let mirror = "Name:Test Ice Mirror\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Instant,Sorcery | ValidTarget$ You | DamageTarget$ ReplacedSourceController | ReplaceWith$ Send | Description$ Text.\n\
        SVar:Send:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedSourceController\nOracle:Text.";
    let mut sc = scene(&[mirror]);
    sc.card(B, Battlefield, "Test Ice Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Core Stone").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(A).life, 35);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn an_aura_redirects_to_an_enchanted_creature_controlled_by_an_opponent() {
    let aura = AURA
        .replace("Card.EnchantedBy", "You")
        .replace("ReplacedTargetController", "Enchanted")
        .replace("VarType$ Player", "VarType$ Card");
    let mut sc = scene(&[&aura]);
    let id = sc.card(A, Battlefield, "Test Soft Sentry");
    let aura = sc.card(B, Battlefield, "Test Frozen Link");
    sc.attach(aura, id);
    let mut s = Script::new(sc.build());
    s.cast("Test Core Stone").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.object(id).damage_marked, 5);
}

#[test]
fn text_specifies_unblocked_and_the_controller_of_the_original_recipient() {
    let fog = "Name:Test Frozen Shore\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | Prevent$ True | ValidSource$ Creature.unblocked | IsCombat$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[fog, AURA]);
    let id = sc.card(A, Battlefield, "Test Frozen Shore");
    let creature = sc.card(A, Battlefield, "Test Soft Sentry");
    let aura = sc.card(B, Battlefield, "Test Frozen Link");
    sc.attach(aura, creature);
    let s = Script::new(sc.build());
    let text = |id| card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(text(id).contains("by unblocked creatures"), "{}", text(id));
    assert!(
        text(aura).contains("to enchanted creature is dealt to its controller instead"),
        "{}",
        text(aura)
    );
}
