//! D-938. CR 201.2, 608.2b, 701.8 and 708.2.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Storm";
const FOX: &str =
    "Name:Test Glass Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Morph:1\nOracle:Morph {1}";
const WOLF: &str = "Name:Test Glass Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const BELL: &str = "Name:Test Glass Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const SUN: &str = "Name:Test Glass Sun\nManaCost:1\nTypes:Enchantment\nOracle:";
const WAKE: &str = "Name:Test Glass Wake\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 3 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Glass Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Glass Shield\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Indestructible | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Glass Veil\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Glass Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn storm(kind: &str, dest: &str) -> String {
    let group = kind.split('.').next().unwrap();
    let action = match dest {
        "Destroy" => "DestroyAll | ValidCards".into(),
        _ => format!("ChangeZoneAll | Origin$ Battlefield | Destination$ {dest} | ChangeType"),
    };
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Sorcery\nA:SP$ Pump | ValidTgts$ {kind} | SubAbility$ Follow | SpellDescription$ Text.\nSVar:Follow:DB$ {action}$ TargetedCard.Self,{group}.NotDefinedTargeted+sharesNameWith Targeted\nOracle:Text."
    )
}
fn scene(kind: &str, dest: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &storm(kind, dest),
                FOX,
                WOLF,
                BELL,
                SUN,
                WAKE,
                BOUNCE,
                SHIELD,
                VEIL,
                COPY,
            ],
            &[],
        ),
        938,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn the_target_and_untargeted_hexproof_peers_move_together_with_copies() {
    let mut sc = scene("Permanent.nonLand", "Destroy");
    let first = sc.card(A, Battlefield, "Test Glass Fox");
    let other = sc.card(B, Battlefield, "Test Glass Fox");
    let wolf = sc.card(B, Battlefield, "Test Glass Wolf");
    sc.card(A, Hand, "Test Glass Mirror");
    sc.card(B, Hand, "Test Glass Veil");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target nonland permanent")
            && text.contains("other permanents with the same name"),
        "{text}"
    );
    s.cast("Test Glass Mirror")
        .target_object(first)
        .pay()
        .pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    s.cast(NAME)
        .target_object(first)
        .pay()
        .pass()
        .cast("Test Glass Veil")
        .target_object(other)
        .pay()
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.zones.battlefield.contains(&wolf));
        for id in [first, other, copy] {
            assert!(!g.st.zones.battlefield.contains(&id));
            assert_eq!(
                g.count(|e| matches!(e,Event::ZoneChange{old,to:Graveyard,..} if *old==id)),
                1
            );
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn losing_the_target_cancels_the_spell_but_an_indestructible_target_is_legal() {
    for remove in [true, false] {
        let mut sc = scene("Permanent.nonLand", "Destroy");
        let target = sc.card(A, Battlefield, "Test Glass Fox");
        let peer = sc.card(B, Battlefield, "Test Glass Fox");
        let reply = if remove {
            "Test Glass Lift"
        } else {
            "Test Glass Shield"
        };
        sc.card(A, Hand, reply);
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .target_object(target)
            .pay()
            .cast(reply)
            .target_object(target)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.battlefield.contains(&peer), remove);
        assert_eq!(s.st.zones.battlefield.contains(&target), !remove);
    }
}
#[test]
fn narrower_type_and_owner_destinations_are_preserved() {
    for (kind, object, dest, zone) in [
        ("Artifact", "Test Glass Bell", "Destroy", Graveyard),
        ("Enchantment", "Test Glass Sun", "Destroy", Graveyard),
        ("Land", "Island", "Destroy", Graveyard),
        ("Permanent.nonLand", "Test Glass Fox", "Hand", Hand),
        ("Creature", "Test Glass Fox", "Exile", Exile),
    ] {
        let mut sc = scene(kind, dest);
        let id = sc.card(A, Battlefield, object);
        sc.card(B, Battlefield, object);
        let wolf = sc.card(B, Battlefield, "Test Glass Wolf");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(id).pay().pass_all();
        for p in [A, B] {
            assert!(s.find(p, zone, object).is_some());
        }
        assert!(s.st.zones.battlefield.contains(&wolf));
    }
    let mut sc = scene("Creature", "Exile");
    let bell = sc.card(A, Battlefield, "Test Glass Bell");
    let peer = sc.card(B, Battlefield, "Test Glass Bell");
    sc.card(A, Hand, "Test Glass Wake");
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Wake")
        .target_object(bell)
        .pay()
        .pass_all();
    s.cast(NAME).target_object(bell).pay().pass_all();
    assert!(s.find(A, Exile, "Test Glass Bell").is_some());
    assert!(s.st.zones.battlefield.contains(&peer));
}
#[test]
fn nameless_permanents_do_not_share_a_name() {
    let mut sc = scene("Creature", "Exile");
    let cards = sc.cards(A, Hand, &["Test Glass Fox"; 2]);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    let mut s = Script::new(sc.build());
    for id in cards {
        s.pick(
            "morph",
            |_, o| matches!(o,OptionDesc::CastFaceDown{card,..}if *card==id),
        )
        .pay()
        .pass_all();
    }
    let hidden: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.st.object(*id).face_down.is_some())
            .collect();
    assert_eq!(hidden.len(), 2);
    s.cast(NAME).target_object(hidden[0]).pay().pass_all();
    assert!(s.find(A, Exile, "Test Glass Fox").is_some());
    assert!(s.st.zones.battlefield.contains(&hidden[1]));
}
#[test]
fn reject_broader_groups_and_mixed_zones() {
    let spell = storm("Creature", "Exile");
    for bad in [
        spell.replace("TargetedCard.Self,", ""),
        spell.replace(
            "Creature.NotDefinedTargeted",
            "Permanent.NotDefinedTargeted",
        ),
        spell.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        spell.replace("Destination$ Exile", "Destination$ Library"),
        spell.replace("sharesNameWith Targeted", "sharesNameWith Targeted+YouCtrl"),
        spell.replace("Pump |", "Pump | TargetMax$ 2 |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
