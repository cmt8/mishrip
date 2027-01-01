//! D-2616. Current counters and a separate set of nontoken attachments.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE:&str="Name:Test Sky Artisan
ManaCost:1
Types:Creature Human
PT:2/2
T:Mode$ Attacks | ValidCard$ Creature.modified+YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ MultiplyCounter | Defined$ TriggeredAttackerLKICopy | SubAbility$ Make
SVar:Make:DB$ CopyPermanent | Defined$ Valid Permanent.!token+AttachedTo TriggeredAttackerLKICopy | AttachedTo$ TriggeredAttackerLKICopy
Oracle:Text.";
const HOST: &str = "Name:Test Sky Rider\nManaCost:1\nTypes:Creature Knight\nPT:3/3\nOracle:";
const GEAR: &str =
    "Name:Test Sky Spur\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nK:Shroud\nOracle:Text.";
const AURA: &str =
    "Name:Test Sky Rain\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const FOE: &str = "Name:Test Sky Fog\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature.OppCtrl:creature an opponent controls\nOracle:Text.";
const REMOVE: &str = "Name:Test Sky Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
const ENCHANT: &str = "Name:Test Sky Gift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SubAbility$ Make\nSVar:Make:DB$ Token | TokenScript$ test_sky_wings | AttachedTo$ Targeted\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_sky_wings",
    "Name:Test Sky Wings\nManaCost:no cost\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.",
);
const DOUBLE: &str = "Name:Test Sky Stars\nManaCost:1\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    attack_scene(false)
}
fn attack_scene(self_attack: bool) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GUIDE, HOST, GEAR, AURA, FOE, REMOVE, ENCHANT, DOUBLE],
            &[TOKEN],
        ),
        2616,
    );
    for player in [A, B] {
        sc.library(player, "Island", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let guide = sc.card(A, Battlefield, "Test Sky Artisan");
    let host = if self_attack {
        guide
    } else {
        sc.tapped(guide);
        sc.card(A, Battlefield, "Test Sky Rider")
    };
    sc.cards(A, Hand, &["Test Sky Gust", "Test Sky Gift"]);
    (sc, host)
}
fn attach(sc: &mut Scenario, player: PlayerId, name: &str, host: ObjectId) -> ObjectId {
    let id = sc.card(player, Battlefield, name);
    sc.attach(id, host);
    id
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn equipment_of_either_player_qualifies_and_all_non_token_attachments_are_copied() {
    let (mut sc, host) = scene();
    let gear = attach(&mut sc, B, "Test Sky Spur", host);
    sc.counters(gear, CounterKind::CHARGE, 4);
    attach(&mut sc, B, "Test Sky Rain", host);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Sky Artisan").unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("nontoken") && text.contains("attached") && text.contains("double"),
        "{text}"
    );
    attack(&mut s, host);
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let ids = tokens(g);
        assert_eq!(ids.len(), 2);
        for id in ids {
            assert_eq!(g.st.object(id).attached_to, Some(host));
            assert_eq!(chars(&g.st, id).controller, A);
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
        }
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn opponents_aura_alone_is_insufficient_and_an_illegal_aura_copy_is_not_created() {
    for modified in [false, true] {
        let (mut sc, host) = scene();
        attach(&mut sc, B, "Test Sky Fog", host);
        if modified {
            sc.counters(host, CounterKind::CHARGE, 1);
        }
        let mut s = Script::new(sc.build());
        attack(&mut s, host);
        assert_eq!(s.st.stack.len(), usize::from(modified));
        if modified {
            s.pass_all();
            assert_eq!(s.st.object(host).counters_of(CounterKind::CHARGE), 2);
        }
        assert!(tokens(&s).is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn earlier_counter_doubling_uses_normal_replacements() {
    let (mut sc, host) = scene();
    sc.card(A, Battlefield, "Test Sky Stars");
    sc.counters(host, CounterKind::CHARGE, 1);
    sc.counters(host, CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    attack(&mut s, host);
    s.pass_all();
    assert_eq!(s.st.object(host).counters_of(CounterKind::CHARGE), 3);
    assert_eq!(s.st.object(host).counters_of(CounterKind::PlusOne), 6);
}
#[test]
fn a_token_aura_modifies_but_is_not_copied() {
    let (sc, host) = scene();
    let mut s = Script::new(sc.build());
    s.cast("Test Sky Gift").target_object(host).pass_all();
    let before = tokens(&s);
    assert_eq!(before.len(), 1);
    attack(&mut s, host);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), before);
}
#[test]
fn a_departed_attacker_supplies_equipment_but_no_attachment_destination() {
    let (mut sc, host) = scene();
    attach(&mut sc, A, "Test Sky Spur", host);
    attach(&mut sc, A, "Test Sky Rain", host);
    let mut s = Script::new(sc.build());
    attack(&mut s, host);
    s.cast("Test Sky Gust").target_object(host).pass_all();
    assert!(s.find(A, Hand, "Test Sky Rider").is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    let copies = tokens(&s);
    assert_eq!(copies.len(), 1);
    assert_eq!(chars(&s.st, copies[0]).name, "Test Sky Spur");
    assert_eq!(s.st.object(copies[0]).attached_to, None);
}
#[test]
fn attached_objects_are_determined_as_the_ability_resolves() {
    let (mut sc, host) = scene();
    let id = attach(&mut sc, A, "Test Sky Rain", host);
    let mut s = Script::new(sc.build());
    attack(&mut s, host);
    s.cast("Test Sky Gust").target_object(id).pass_all();
    assert!(s.find(A, Hand, "Test Sky Rain").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}
#[test]
fn reject_different_host_token_scope_and_copy_count() {
    assert!(forge_test_blockers(GUIDE).is_empty());
    for bad in [
        GUIDE.replace("AttachedTo$ TriggeredAttackerLKICopy", "AttachedTo$ Self"),
        GUIDE.replace("!token+", ""),
        GUIDE.replace("Permanent.!token", "Equipment.!token"),
        GUIDE.replace("CopyPermanent |", "CopyPermanent | NumCopies$ 2 |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_abilitys_own_source_can_be_the_attacker() {
    let (mut sc, id) = attack_scene(true);
    attach(&mut sc, A, "Test Sky Rain", id);
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let made = tokens(&s);
    assert_eq!(made.len(), 1);
    assert_eq!(s.st.object(made[0]).attached_to, Some(id));
}
