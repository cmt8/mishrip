//! D-573. See docs/rules-notes/d573-attach-many.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quartermaster";
const SHARE: &str = "Name:Test Quartermaster\nManaCost:0\nTypes:Creature Fox\nPT:1/3\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Dress | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Dress:DB$ Attach | Defined$ Targeted | ValidTgts$ Permanent,Player | Object$ Valid Aura.YouCtrl,Equipment.YouCtrl | Optional$ True\nOracle:At the beginning of combat on your turn, you may attach any number of Auras and Equipment you control to target permanent or player.";
const GOWN: &str = "Name:Test Gown\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:2\nK:Shroud\nS:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | SetPower$ 6 | SetToughness$ 6 | Description$ Text.\nOracle:Equip {2}. Shroud.";
const BIRD: &str = "Name:Test Wing\nManaCost:1\nTypes:Artifact Creature Equipment Bird\nPT:1/1\nK:Reconfigure:1\nOracle:Reconfigure {1}";
const IRON: &str =
    "Name:Test Iron Bird\nManaCost:1\nTypes:Artifact Creature Equipment Bird\nPT:1/1\nOracle:";
const GLOVE: &str = "Name:Test Glove\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetPower$ 4 | SetToughness$ 4 | Description$ Text.\nOracle:Enchant creature";
const BELT: &str = "Name:Test Belt\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\nOracle:Enchant creature you control";
const WOLF: &str = "Test Reed Wolf";
const CUB: &str = "Name:Test Reed Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const DROP: &str = "Name:Test Scratch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
// D-1377. Several attachments can move to different hosts.
const SORT: &str = "Name:Test Gear Swap\nManaCost:0\nTypes:Instant\n\
K:Split second\n\
A:SP$ RepeatEach | RepeatCards$ Aura.YouCtrl,Equipment.YouCtrl | RepeatSubAbility$ Move | SpellDescription$ Text.\n\
SVar:Move:DB$ Attach | Choices$ Creature.YouCtrl | ChoiceTitle$ Move where? | Object$ Remembered | Optional$ True\nOracle:Split second. You may move each of your Auras and Equipment to a creature you control.";
const SHADE: &str =
    "Name:Test Shade\nManaCost:1\nTypes:Creature Shade\nPT:1/3\nK:Shroud\nOracle:Shroud";
const WALL: &str = "Name:Test Wall\nManaCost:1\nTypes:Creature Wall\nPT:2/4\nK:Protection:Artifact:artifacts\nOracle:Protection from artifacts";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SHARE, GOWN, BIRD, IRON, GLOVE, BELT, CUB, DROP, SORT, SHADE, WALL, GATHER,
            ],
            &[],
        ),
        573,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn picked(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Card { card } => *card,
            _ => panic!("not an attachment"),
        })
        .collect()
}
#[test]
fn cr_613_7m_choose_legal_attachments_then_order_their_timestamps() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let host = sc.card(B, Battlefield, WOLF);
    let gaze = sc.card(A, Battlefield, "Test Glove");
    let gown = sc.card(A, Battlefield, "Test Gown");
    let belt = sc.card(A, Battlefield, "Test Belt");
    sc.attach(gaze, source);
    sc.attach(belt, source);
    sc.card(B, Battlefield, "Test Gown");
    sc.card(A, Battlefield, "Test Iron Bird");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("any number of Auras and Equipment you control")
            && !words.contains("you may you may"),
        "{words}"
    );
    s.pass_all().target_object(host).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseAttachments { host });
    assert_eq!(picked(&s), [gaze, gown]);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
    assert_eq!(s.st.object(gaze).attached_to, Some(source));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.object(belt).attached_to, Some(source));
        for id in [gaze, gown] {
            assert_eq!(g.st.object(id).attached_to, Some(host));
            assert_eq!(chars(&g.st, id).controller, A);
        }
        assert!(g.st.object(gaze).timestamp > g.st.object(gown).timestamp);
        assert_eq!(chars(&g.st, host).power, Some(4));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_701_3_zero_or_one_and_reconfigure() {
    for take in [false, true] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, NAME);
        let wing = sc.card(A, Battlefield, "Test Wing");
        let gown = sc.card(A, Battlefield, "Test Gown");
        sc.attach(gown, host);
        let mut s = Script::new(sc.build());
        let stamp = s.st.object(gown).timestamp;
        s.pass_all().target_object(host).pass_all();
        assert_eq!(picked(&s), [wing]);
        s.respond(Response::Pick(if take { vec![0] } else { vec![] }));
        assert_eq!(s.st.object(wing).attached_to, take.then_some(host));
        assert_eq!(chars(&s.st, wing).is(CardType::Creature), !take);
        assert_eq!(s.st.object(gown).timestamp, stamp);
    }
}
#[test]
fn cr_115_1_player_is_legal_but_no_equipment_can_attach() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let gown = sc.card(A, Battlefield, "Test Gown");
    let mut s = Script::new(sc.build());
    s.pass_all().target_player(B).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(gown).attached_to, None);
}
#[test]
fn cr_608_2b_departed_target_stops_before_choosing() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let host = sc.card(B, Battlefield, WOLF);
    let gown = sc.card(A, Battlefield, "Test Gown");
    sc.card(A, Hand, "Test Scratch");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .target_object(host)
        .cast("Test Scratch")
        .target_object(host)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(gown).attached_to, None);
}
#[test]
fn reject_mixed_controllers_other_objects_or_mandatory_moves() {
    for bad in [
        SHARE.replace("Aura.YouCtrl", "Aura.OppCtrl"),
        SHARE.replace("Equipment.YouCtrl", "Artifact.YouCtrl"),
        SHARE.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_608_2f_assign_independent_hosts_before_moving_anything() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, WOLF);
    sc.card(B, Battlefield, WOLF);
    let wall = sc.card(A, Battlefield, "Test Wall");
    let shade = sc.card(A, Battlefield, "Test Shade");
    let glove = sc.card(A, Battlefield, "Test Glove");
    let gown = sc.card(A, Battlefield, "Test Gown");
    let belt = sc.card(A, Battlefield, "Test Belt");
    let theirs = sc.card(B, Battlefield, "Test Gown");
    for object in [glove, gown, belt] {
        sc.attach(object, old);
    }
    let spell = sc.card(A, Hand, "Test Gear Swap");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("each Aura and Equipment") && !text.contains("target"),
        "{text}"
    );
    let belt_stamp = s.st.object(belt).timestamp;
    s.cast("Test Gear Swap").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseAttachmentHost { object: glove });
    assert_eq!(picked(&s), [wall, shade]);
    assert!(
        harness::text::decision_prompt(&engine_core::player_view(&s.st, A), s.decision())
            .contains("Test Glove")
    );
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ChooseAttachmentHost { object: gown });
    assert_eq!(picked(&s), [shade]);
    assert_eq!(s.st.object(glove).attached_to, Some(old));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut saved] {
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.kind(), ChoiceKind::ChooseAttachmentHost { object: belt });
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
        assert_eq!(picked(s), [glove, gown]);
        assert_eq!(s.st.object(gown).attached_to, Some(old));
        s.respond(Response::Order(vec![1, 0]));
        assert_eq!(s.st.object(gown).attached_to, Some(shade));
        assert_eq!(s.st.object(glove).attached_to, Some(wall));
        assert!(s.st.object(glove).timestamp > s.st.object(gown).timestamp);
        assert_eq!(s.st.object(belt).attached_to, Some(old));
        assert_eq!(s.st.object(belt).timestamp, belt_stamp);
        assert_eq!(s.st.object(theirs).attached_to, None);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_701_3_same_host_is_a_no_op_and_a_new_host_can_receive_both() {
    for move_count in 0..=2 {
        let mut sc = scene();
        let first = sc.card(A, Battlefield, WOLF);
        let glove = sc.card(A, Battlefield, "Test Glove");
        let gown = sc.card(A, Battlefield, "Test Gown");
        sc.attach(glove, first);
        sc.attach(gown, first);
        let other = (move_count > 0).then(|| sc.card(A, Battlefield, "Test Shade"));
        sc.card(A, Hand, "Test Gear Swap");
        let mut s = Script::new(sc.build());
        let stamp = s.st.object(gown).timestamp;
        s.cast("Test Gear Swap").pass_all();
        if let Some(other) = other {
            assert_eq!(picked(&s), [other]);
            s.respond(Response::Pick(vec![0]));
            assert_eq!(picked(&s), [other]);
            if move_count == 1 {
                s.respond(Response::Pick(vec![]));
            } else {
                s.respond(Response::Pick(vec![0]));
                assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
                s.respond(Response::Order(vec![0, 1]));
                assert_eq!(chars(&s.st, other).power, Some(6));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(glove).attached_to, other.or(Some(first)));
        assert_eq!(
            s.st.object(gown).attached_to,
            if move_count == 2 { other } else { Some(first) }
        );
        assert_eq!(s.st.object(gown).timestamp == stamp, move_count < 2);
    }
}

#[test]
fn reject_incompatible_attachment_bodies() {
    for bad in [
        SORT.replace("Equipment.YouCtrl", "Equipment.OppCtrl"),
        SORT.replace("Creature.YouCtrl", "Creature"),
        SORT.replace("Optional$ True", "Optional$ False"),
        SORT.replace("Object$ Remembered", "Object$ Self"),
        SORT.replace("Optional$ True", "Optional$ True | SubAbility$ Move"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2513. Moving every eligible piece is mandatory, ordering still matters.
const GATHER: &str = "Name:Test Gear Caller\nManaCost:2 W\nTypes:Creature Knight\nPT:3/3\nK:First Strike\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Double Strike | IsPresent$ Equipment.Attached | PresentCompare$ GE2 | Description$ Text.\n\
A:AB$ RepeatEach | Cost$ 1 W | RepeatSubAbility$ Gather | RepeatCards$ Equipment.YouCtrl | SpellDescription$ Text.\n\
SVar:Gather:DB$ Attach | Object$ Remembered | Defined$ Self\nOracle:Text.";

#[test]
fn attach_every_legal_controlled_equipment_without_an_optional_pick() {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, "Test Gear Caller");
    let old = sc.card(A, Battlefield, WOLF);
    let first = sc.card(A, Battlefield, "Test Gown");
    let second = sc.card(A, Battlefield, "Test Wing");
    let aura = sc.card(A, Battlefield, "Test Belt");
    let creature = sc.card(A, Battlefield, "Test Iron Bird");
    let theirs = sc.card(B, Battlefield, "Test Gown");
    sc.attach(aura, old);
    sc.attach(first, old);
    sc.cards(A, Battlefield, &["Plains"; 2]);
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, host).has(card_model::Keyword::DoubleStrike));
    s.activate("Test Gear Caller").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
    assert_eq!(picked(&s), [first, second]);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.respond(Response::Order(vec![1, 0]));
        for object in [first, second] {
            assert_eq!(g.st.object(object).attached_to, Some(host));
        }
        assert_eq!(g.st.object(aura).attached_to, Some(old));
        for object in [theirs, creature] {
            assert_eq!(g.st.object(object).attached_to, None);
        }
        assert!(g.st.object(first).timestamp > g.st.object(second).timestamp);
        assert!(chars(&g.st, host).has(card_model::Keyword::DoubleStrike));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn already_attached_equipment_keeps_timestamp_and_a_departed_source_moves_nothing() {
    for removed in [false, true] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, "Test Gear Caller");
        let held = sc.card(A, Battlefield, "Test Gown");
        let loose = sc.card(A, Battlefield, "Test Gown");
        sc.attach(held, host);
        sc.cards(A, Battlefield, &["Plains"; 2]);
        sc.card(A, Hand, "Test Scratch");
        let mut s = Script::new(sc.build());
        let timestamp = s.st.object(held).timestamp;
        s.activate("Test Gear Caller").pay();
        if removed {
            s.cast("Test Scratch").target_object(host).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.object(loose).attached_to, (!removed).then_some(host));
        if !removed {
            assert_eq!(s.st.object(held).timestamp, timestamp);
            assert!(chars(&s.st, host).has(card_model::Keyword::DoubleStrike));
        }
    }
}
#[test]
fn mandatory_attachment_rejects_other_hosts_and_optional_subsets() {
    for bad in [
        GATHER.replace("Object$ Remembered", "Object$ Self"),
        GATHER.replace("Defined$ Self\nOracle", "Defined$ Targeted\nOracle"),
        GATHER.replace(
            "Defined$ Self\nOracle",
            "Defined$ Self | Optional$ True\nOracle",
        ),
        GATHER.replace("Equipment.YouCtrl", "Equipment.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2822. CR 115.1a,d, 506.4, 508.1k, 608.2b–d, 611.2c, 613.7m, 701.3.
// See docs/rules-notes/d2822-equipment-hosts.md.
const GUIDE: &str = "Test Forge Guide";
const MARCH: &str = "Test Forge March";
const BLESS: &str = "Test Forge Blessing";
const TAKE: &str = "Test Forge Swap";
const CART: &str = "Test Forge Cart";
const DWARF: &str = "Test Forge Smith";
const SHIFTER: &str = "Test Forge Ghost";
const LEAD:&str="Name:Test Forge Guide
ManaCost:2
Types:Creature Knight
PT:2/2
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Dress | TriggerDescription$ Text.
SVar:Dress:DB$ Attach | ValidTgts$ Creature.YouCtrl | Object$ Valid Equipment.YouCtrl | Optional$ True | Defined$ Targeted
Oracle:At combat, you may outfit target creature you control.";
const RALLY:&str="Name:Test Forge March
ManaCost:0
Types:Instant
A:SP$ AnimateAll | ValidCards$ Vehicle.YouCtrl | Types$ Creature,Artifact | SubAbility$ Dress | SpellDescription$ Text.
SVar:Dress:DB$ Attach | Defined$ Valid Dwarf.YouCtrl | Object$ Valid Equipment.YouCtrl | Optional$ True
Oracle:Text.";
const SIGN:&str="Name:Test Forge Blessing
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +2 | SubAbility$ Gear | SpellDescription$ Text.
SVar:Gear:DB$ Attach | Object$ Valid Equipment.YouCtrl | Optional$ True | Defined$ ParentTarget.attacking
Oracle:Text.";
fn forge_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                LEAD,
                RALLY,
                SIGN,
                GOWN,
                BIRD,
                IRON,
                GLOVE,
                CUB,
                WALL,
                "Name:Test Forge Smith\nManaCost:1\nTypes:Creature Dwarf\nPT:1/2\nK:Shroud\nOracle:Shroud",
                "Name:Test Forge Ghost\nManaCost:1\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling",
                "Name:Test Forge Cart\nManaCost:0\nTypes:Artifact Vehicle\nPT:3/4\nOracle:",
                "Name:Test Forge Swap\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2822,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
#[test]
fn only_your_creature_is_a_target_and_a_control_change_invalidates_it() {
    for take in [false, true] {
        let mut sc = forge_scene();
        let guide = sc.card(A, Battlefield, GUIDE);
        let host = sc.card(A, Battlefield, WOLF);
        let gown = sc.card(A, Battlefield, "Test Gown");
        let aura = sc.card(A, Battlefield, "Test Glove");
        sc.attach(aura, guide);
        sc.cards(B, Battlefield, &[WOLF, "Test Gown"]);
        sc.card(B, Hand, TAKE);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ").to_lowercase();
        assert_eq!(text.matches("you may").count(), 1, "{text}");
        assert!(text.contains("target creature you control"), "{text}");
        s.pass_all();
        assert_eq!(s.options().len(), 2);
        s.target_object(host);
        if take {
            s.pass().cast(TAKE).target_object(host).pass_all();
        }
        s.pass_all();
        if take {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        } else {
            assert_eq!(picked(&s), [gown]);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.object(gown).attached_to, (!take).then_some(host));
        assert_eq!(s.st.object(aura).attached_to, Some(guide));
    }
}
fn attack_alone(s: &mut Script, attacker: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn the_bonus_always_applies_but_the_attack_check_is_live() {
    for (attack, take) in [(true, false), (true, true), (false, false)] {
        let mut sc = forge_scene();
        let wolf = sc.card(A, Battlefield, WOLF);
        let gown = sc.card(A, Battlefield, "Test Gown");
        sc.card(B, Hand, TAKE);
        let card = sc.card(A, Hand, BLESS);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ").to_lowercase();
        assert!(
            text.contains("if that creature is attacking")
                && text.matches("target creature").count() == 1,
            "{text}"
        );
        if attack {
            attack_alone(&mut s, wolf);
        }
        s.cast(BLESS).target_object(wolf);
        if take {
            s.pass().cast(TAKE).target_object(wolf).pass_all();
        }
        s.pass_all();
        assert_eq!(chars(&s.st, wolf).power, Some(4));
        if attack && !take {
            assert_eq!(s.kind(), ChoiceKind::ChooseAttachments { host: wolf });
            assert_eq!(picked(&s), [gown]);
            s.respond(Response::Pick(vec![]));
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.object(gown).attached_to, None);
    }
}
#[test]
fn the_defender_can_move_their_equipment_to_an_opponents_attacker() {
    let mut sc = forge_scene();
    let wolf = sc.card(A, Battlefield, WOLF);
    let gown = sc.card(B, Battlefield, "Test Gown");
    sc.card(B, Hand, BLESS);
    let mut s = Script::new(sc.build());
    attack_alone(&mut s, wolf);
    s.pass().cast(BLESS).target_object(wolf).pass_all();
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(gown).attached_to, Some(wolf));
    assert_eq!(chars(&s.st, gown).controller, B);
}

#[test]
fn choosing_a_dwarf_does_not_target_and_one_host_receives_the_whole_group() {
    let mut sc = forge_scene();
    let smith = sc.card(A, Battlefield, DWARF);
    let ghost = sc.card(A, Battlefield, SHIFTER);
    sc.card(B, Battlefield, DWARF);
    let gear = sc.cards(A, Battlefield, &["Test Gown", "Test Wing"]);
    sc.card(A, Battlefield, "Test Iron Bird");
    sc.card(B, Battlefield, "Test Gown");
    let spell = sc.card(A, Hand, MARCH);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        text.contains("choose a dwarf you control") && !text.contains("target"),
        "{text}"
    );
    s.cast(MARCH).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(picked(&s), [smith, ghost]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.kind(), ChoiceKind::ChooseAttachments { host: smith });
        assert_eq!(picked(g), gear);
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!(g.kind(), ChoiceKind::OrderAttachments);
        g.respond(Response::Order(vec![1, 0]));
        for &item in &gear {
            assert_eq!(g.st.object(item).attached_to, Some(smith));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn vehicle_animation_is_independent_and_limited_to_current_vehicles() {
    let mut sc = forge_scene();
    let ours = sc.card(A, Battlefield, CART);
    let theirs = sc.card(B, Battlefield, CART);
    sc.cards(A, Hand, &[MARCH, CART]);
    let mut s = Script::new(sc.build());
    s.cast(MARCH).pass_all();
    assert!(chars(&s.st, ours).is(CardType::Creature));
    assert!(!chars(&s.st, theirs).is(CardType::Creature));
    s.cast(CART).pass_all();
    let later =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| *id != ours && *id != theirs)
            .unwrap();
    assert!(!chars(&s.st, later).is(CardType::Creature));
}
#[test]
fn artifact_protection_allows_the_host_target_but_no_equipment_can_move() {
    let mut sc = forge_scene();
    sc.card(A, Battlefield, GUIDE);
    let wall = sc.card(A, Battlefield, "Test Wall");
    let gown = sc.card(A, Battlefield, "Test Gown");
    let mut s = Script::new(sc.build());
    s.pass_all().target_object(wall).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(gown).attached_to, None);
}
#[test]
fn attachment_restrictions_do_not_generalize_to_unhandled_qualifiers() {
    for good in [LEAD, SIGN] {
        assert_eq!(forge_test_blockers(good), Vec::<String>::new());
    }
    let helpers = [
        "Name:Test Vehicle\nManaCost:1\nTypes:Artifact Vehicle\nPT:1/1\nOracle:",
        "Name:Test Dwarf\nManaCost:1\nTypes:Creature Dwarf\nPT:1/1\nOracle:",
    ];
    let check = |card: &str| harness::forge_test_blockers_in(&[card, helpers[0], helpers[1]], &[]);
    assert_eq!(check(RALLY), Vec::<String>::new());
    for bad in [
        RALLY.replace("Dwarf.YouCtrl", "Dwarf.OppCtrl"),
        RALLY.replace("Dwarf.YouCtrl", "Dwarf.YouCtrl+tapped"),
        SIGN.replace("ParentTarget.attacking", "ParentTarget.blocking"),
        SIGN.replace("Equipment.YouCtrl", "Equipment.OppCtrl"),
        SIGN.replace("NumDef$ +2", "NumDef$ +2 | TargetMax$ 2"),
        LEAD.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}
