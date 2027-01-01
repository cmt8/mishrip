//! D-2293. See docs/rules-notes/d2293-graveyard-attachments.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Test Pine Gear";
const AURA: &str = "Test Pine Cloak";
const NINJA: &str = "Test Pine Scout";
const EQUIP: &str = "Name:Test Pine Gear\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2 | AddToughness$ 1 | Description$ Text.\n\
T:Mode$ ChangesZone | ValidCard$ Creature.powerEQ1+toughnessEQ1+YouCtrl | TriggerZones$ Graveyard | Origin$ Any | Destination$ Battlefield | OptionalDecider$ You | Execute$ Up | TriggerDescription$ Text.\n\
SVar:Up:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Self | SubAbility$ Join\n\
SVar:Join:DB$ Attach | Defined$ TriggeredCardLKICopy\nOracle:You may return this card from your graveyard to the battlefield, then attach it to that creature.";
const SPELL: &str = "Name:Test Pine Cloak\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 3 | Description$ Text.\n\
T:Mode$ ChangesZone | ValidCard$ Card.Ninja+YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Graveyard | Execute$ Up | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Up:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Self | AttachedTo$ TriggeredCardLKICopy\nOracle:You may return this card from your graveyard to the battlefield attached to that creature.";
const SCOUT: &str = "Name:Test Pine Scout\nManaCost:0\nTypes:Creature Ninja\nPT:1/1\nOracle:";
const SAFE: &str = "Name:Test Pine Guard\nManaCost:0\nTypes:Creature Ninja\nPT:1/1\nK:Protection:Artifact:artifacts\nK:Protection:Enchantment:enchantments\nOracle:Text.";
const KILL: &str = "Name:Test Pine Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Pine Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Pine Trade\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Pine Veil\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Pine Tide\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | NumDef$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene(item: &str, scout: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[EQUIP, SPELL, scout, SAFE, KILL, DUST, GROW, TAKE, VEIL],
            &[],
        ),
        2293,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, NINJA);
    sc.cards(
        A,
        Hand,
        &[
            "Test Pine Fall",
            "Test Pine Wind",
            "Test Pine Tide",
            "Test Pine Guard",
        ],
    );
    let source = sc.card(A, Graveyard, item);
    (sc, source)
}

fn accept(s: &mut Script) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("return", |_, o| *o == OptionDesc::Accept);
}

#[test]
fn optional_attachment_follows_the_entry_without_targeting() {
    for item in [GEAR, AURA] {
        let (sc, source) = scene(item, SCOUT);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("from your graveyard") && text.contains("that creature"),
            "{text}"
        );
        s.cast(NINJA).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let entrant = s.find(A, Battlefield, NINJA).unwrap();
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            accept(game);
            let attached = game.find(A, Battlefield, item).unwrap();
            assert_ne!(attached, source);
            assert_eq!(game.st.object(attached).attached_to, Some(entrant));
            assert_eq!(
                chars(&game.st, entrant).power,
                Some(if item == GEAR { 3 } else { 4 })
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn illegal_or_missing_host_leaves_only_the_aura_in_the_graveyard() {
    for item in [GEAR, AURA] {
        for protected in [true, false] {
            let (sc, source) = scene(item, SCOUT);
            let mut s = Script::new(sc.build());
            s.cast(if protected { "Test Pine Guard" } else { NINJA })
                .pass_all();
            assert_eq!(s.st.stack.len(), 1);
            if !protected {
                s.cast("Test Pine Fall").target(NINJA).pass_all();
            }
            s.pass_all();
            if item == GEAR {
                accept(&mut s);
                let id = s.find(A, Battlefield, GEAR).unwrap();
                assert_eq!(s.st.object(id).attached_to, None);
            } else {
                assert_eq!(s.kind(), ChoiceKind::Priority);
                assert_eq!(s.find(A, Graveyard, AURA), Some(source));
            }
        }
    }
}

#[test]
fn the_entering_creatures_size_is_checked_once() {
    let (sc, _) = scene(GEAR, SCOUT);
    let mut s = Script::new(sc.build());
    s.cast(NINJA)
        .pass_all()
        .cast("Test Pine Tide")
        .target(NINJA)
        .pass_all();
    let id = s.find(A, Battlefield, NINJA).unwrap();
    assert_eq!(chars(&s.st, id).power, Some(2));
    s.pass_all();
    accept(&mut s);
    assert_eq!(
        s.st.object(s.find(A, Battlefield, GEAR).unwrap())
            .attached_to,
        Some(id)
    );
    for sizes in ["2/1", "1/2"] {
        let (sc, _) = scene(GEAR, &SCOUT.replace("1/1", sizes));
        let mut s = Script::new(sc.build());
        s.cast(NINJA).pass_all();
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn decline_or_exiling_the_source_in_response_prevents_both_returns() {
    for item in [GEAR, AURA] {
        for removed in [true, false] {
            let (sc, source) = scene(item, SCOUT);
            let mut s = Script::new(sc.build());
            s.cast(NINJA).pass_all();
            if removed {
                s.cast("Test Pine Wind")
                    .target_object(source)
                    .pass_all()
                    .pass_all();
                assert_eq!(s.kind(), ChoiceKind::Priority);
                assert!(s.find(A, Exile, item).is_some());
            } else {
                s.pass_all()
                    .pick("decline", |_, o| *o == OptionDesc::Decline);
                assert_eq!(s.find(A, Graveyard, item), Some(source));
            }
            assert!(s.find(A, Battlefield, item).is_none());
        }
    }
}

#[test]
fn invalid_forge_links_cannot_change_the_attachment_timing() {
    for card in [EQUIP, SPELL] {
        assert!(forge_test_blockers(card).is_empty());
        for (was, now) in [
            ("TriggeredCardLKICopy", "Targeted"),
            ("OptionalDecider$ You", "OptionalDecider$ Opponent"),
            ("YouCtrl", "OppCtrl"),
            ("Defined$ Self", "Defined$ TriggeredCard"),
            ("Defined$ Self", "Defined$ Self | Tapped$ True"),
        ] {
            assert!(
                !forge_test_blockers(&card.replace(was, now)).is_empty(),
                "{now}"
            );
        }
    }
}

#[test]
fn control_change_and_hexproof_do_not_stop_the_untargeted_attachment() {
    for item in [GEAR, AURA] {
        let (mut sc, _) = scene(item, SCOUT);
        sc.cards(B, Hand, &["Test Pine Trade", "Test Pine Veil"]);
        let mut s = Script::new(sc.build());
        s.cast(NINJA).pass_all();
        let id = s.find(A, Battlefield, NINJA).unwrap();
        s.pass()
            .cast("Test Pine Trade")
            .target_object(id)
            .pass_all();
        s.pass().cast("Test Pine Veil").target_object(id).pass_all();
        assert_eq!(engine_core::layers::controller_of(&s.st, id), B);
        assert!(chars(&s.st, id).has(card_model::Keyword::Hexproof));
        s.pass_all();
        accept(&mut s);
        let returned = s.find(A, Battlefield, item).unwrap();
        assert_eq!(s.st.object(returned).attached_to, Some(id));
        assert_eq!(engine_core::layers::controller_of(&s.st, returned), A);
    }
}

#[test]
fn size_includes_entry_counters_and_only_your_entrant_qualifies() {
    for (sizes, hits) in [("0/0", true), ("1/1", false)] {
        let script = SCOUT
            .replace("1/1", sizes)
            .replace("Oracle:", "K:etbCounter:P1P1:1\nOracle:Text.");
        let (sc, _) = scene(GEAR, &script);
        let mut s = Script::new(sc.build());
        s.cast(NINJA).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(hits));
    }
    for item in [GEAR, AURA] {
        let (mut sc, _) = scene(item, SCOUT);
        sc.turn(B, Step::PrecombatMain);
        sc.card(B, Hand, NINJA);
        let mut s = Script::new(sc.build());
        s.cast(NINJA).pass_all();
        assert!(s.st.stack.is_empty());
    }
}

// D-2814. CR 113.6m, 303.4i, 400.7, 602.5d, 608.2b, 702.16b–c.
// An activated ability targets the host, unlike the entry trigger above.
const SASH: &str = "Test Pine Sash";
const LIFT: &str = "Name:Test Pine Sash\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | AddKeyword$ Flying | Description$ Text.\n\
A:AB$ Pump | Cost$ 1 W | ActivationZone$ Graveyard | ValidTgts$ Creature | SorcerySpeed$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Self | AttachedTo$ ParentTarget\nOracle:Text.";
const RAISE: &str = "Name:Test Pine Sprout\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Enchantment.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Pine Rip\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn sash_scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LIFT, SCOUT, SAFE, KILL, DUST, VEIL, RAISE, BREAK], &[]),
        2814,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Graveyard, SASH);
    let target = sc.card(B, Battlefield, NINJA);
    sc.cards(A, Battlefield, &["Plains"; 2]);
    (sc, source, target)
}
#[test]
fn target_a_creature_and_enter_attached_under_the_activators_control() {
    let (mut sc, source, target) = sash_scene();
    sc.card(A, Battlefield, "Test Pine Guard");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("from your graveyard")
            && text.contains("attached to target creature")
            && text.contains("as a sorcery"),
        "{text}"
    );
    s.activate(SASH);
    assert_eq!(s.options().len(), 1);
    s.target_object(target).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let aura = g.find(A, Battlefield, SASH).unwrap();
        assert_ne!(source, aura);
        assert_eq!(g.st.object(aura).attached_to, Some(target));
        let c = chars(&g.st, target);
        assert_eq!(c.controller, B);
        assert_eq!(c.power, Some(3));
        assert!(c.has(card_model::Keyword::Flying));
        assert!(!can_raise(g, aura));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
fn can_raise(s: &Script, id: ObjectId) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn no_graveyard_activation_outside_sorcery_timing_or_without_the_price() {
    for step in [Step::Upkeep, Step::PrecombatMain] {
        let (mut sc, source, _) = sash_scene();
        sc.turn(A, step);
        if step == Step::PrecombatMain {
            let id = sc
                .st
                .zones
                .battlefield
                .iter()
                .copied()
                .find(|id| sc.st.object(*id).owner == A)
                .unwrap();
            sc.st.objects.get_mut(&id).unwrap().tapped = true;
        }
        let s = Script::new(sc.build());
        assert!(!can_raise(&s, source));
    }
}
#[test]
fn a_missing_or_hexproof_target_invalidates_the_ability_without_refunding_payment() {
    for spell in ["Test Pine Fall", "Test Pine Veil"] {
        let (mut sc, source, target) = sash_scene();
        sc.card(B, Hand, spell);
        let mut s = Script::new(sc.build());
        s.activate(SASH)
            .target_object(target)
            .pay()
            .pass()
            .cast(spell)
            .target_object(target)
            .pass_all()
            .pass_all();
        assert_eq!(s.find(A, Graveyard, SASH), Some(source));
        assert_eq!(
            s.count(|e| matches!(e, engine_core::Event::Fizzled { .. })),
            1
        );
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.st.object(**id).tapped && s.st.object(**id).owner == A)
                .count(),
            2
        );
    }
}
#[test]
fn a_second_trip_to_the_graveyard_cannot_restore_the_activation_source() {
    let (mut sc, source, target) = sash_scene();
    sc.cards(A, Hand, &["Test Pine Sprout", "Test Pine Rip"]);
    let mut s = Script::new(sc.build());
    s.activate(SASH)
        .target_object(target)
        .pay()
        .cast("Test Pine Sprout")
        .target_object(source)
        .pass_all();
    if s.kind() == ChoiceKind::AuraHost {
        s.pick("host", |_, o| *o == OptionDesc::Card { card: target });
    }
    let aura = s.find(A, Battlefield, SASH).unwrap();
    s.cast("Test Pine Rip").target_object(aura).pass_all();
    let again = s.find(A, Graveyard, SASH).unwrap();
    assert_ne!(again, source);
    s.pass_all();
    assert_eq!(s.find(A, Graveyard, SASH), Some(again));
    assert_eq!(chars(&s.st, target).power, Some(1));
}
#[test]
fn reject_an_unrelated_move_a_real_pump_or_a_different_activation() {
    assert!(forge_test_blockers(LIFT).is_empty());
    for bad in [
        LIFT.replace("AB$ Pump", "AB$ Pump | NumAtt$ 1"),
        LIFT.replace("Defined$ Self", "Defined$ Targeted"),
        LIFT.replace("ParentTarget", "Self"),
        LIFT.replace("ActivationZone$ Graveyard", "ActivationZone$ Hand"),
        LIFT.replace("SorcerySpeed$ True", "SorcerySpeed$ False"),
        LIFT.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        LIFT.replace("K:Enchant:Creature", "K:Enchant:Land"),
        LIFT.replace("Destination$ Battlefield", "Destination$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
