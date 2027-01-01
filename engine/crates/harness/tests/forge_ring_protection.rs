//! D-1172. Check the Ring's current designation, including a source's last known information.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, protection::may_block, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WARD: &str = "Name:Test Reed Ward\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.Spirit+YouCtrl | AddKeyword$ Protection:Card.IsRingbearer:Ring-bearers | Description$ Text.\nOracle:Text.";
const SPIRIT: &str =
    "Name:Test Reed Spirit\nManaCost:3\nTypes:Creature Spirit\nPT:2/5\nOracle:Text.";
const FOX: &str = "Name:Test Reed Fox\nManaCost:3\nTypes:Legendary Creature Fox\nPT:2/5\n\
 A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOMB: &str = "Name:Test Reed Spark\nManaCost:3\nTypes:Creature Elemental\nPT:2/5\n\
 A:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RING: &str = "Name:Test Reed Wish\nManaCost:0\nTypes:Instant\nA:SP$ RingTemptsYou | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reed Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WARD, SPIRIT, FOX, BOMB, RING, COPY], &[]),
        1172,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Battlefield, "Test Reed Ward");
    sc.cards(
        A,
        Hand,
        &["Test Reed Wish", "Test Reed Wish", "Test Reed Twin"],
    );
    sc
}
fn tempt(s: &mut Script, object: ObjectId) {
    s.cast("Test Reed Wish")
        .pass_all()
        .pick("bearer", |_, o| *o == OptionDesc::Card { card: object });
    assert_eq!(s.st.ring_bearer(A), Some(object));
}
#[test]
fn legendary_alone_does_not_block_targeting_and_changing_the_bearer_updates_protection() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Reed Fox");
    let other = sc.card(A, Battlefield, "Test Reed Spark");
    let spirit = sc.card(B, Battlefield, "Test Reed Spirit");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(B, Battlefield, "Test Reed Ward").unwrap())).join(" ");
    assert!(text.contains("protection from Ring-bearers"), "{text}");
    assert!(may_block(&s.st, fox, spirit));
    s.activate("Test Reed Fox").target_object(spirit);
    tempt(&mut s, fox);
    assert!(!may_block(&s.st, fox, spirit));
    s.pass_all();
    assert_eq!(s.st.object(spirit).damage_marked, 0);
    s.activate("Test Reed Fox");
    assert!(
        !s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==spirit))
    );
    s.target_player(B).pass_all();
    tempt(&mut s, other);
    assert!(may_block(&s.st, fox, spirit));
    assert!(!may_block(&s.st, other, spirit));
    s.activate("Test Reed Fox").target_object(spirit).pass_all();
    assert_eq!(s.st.object(spirit).damage_marked, 2);
}
#[test]
fn sacrificing_the_bearer_keeps_its_quality_for_damage_through_save_and_restore() {
    for protected in [false, true] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Reed Fox");
        let source = sc.card(A, Battlefield, "Test Reed Spark");
        let spirit = sc.card(B, Battlefield, "Test Reed Spirit");
        let mut s = Script::new(sc.build());
        tempt(&mut s, if protected { source } else { fox });
        s.activate("Test Reed Spark").pay();
        assert!(s.find(A, Graveyard, "Test Reed Spark").is_some());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all();
            assert_eq!(
                t.st.object(spirit).damage_marked,
                if protected { 0 } else { 2 }
            );
            assert_eq!(t.st.object(fox).damage_marked, 2);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn copying_a_bearer_does_not_copy_the_designation() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Reed Spark");
    sc.card(A, Battlefield, "Test Reed Fox");
    let spirit = sc.card(B, Battlefield, "Test Reed Spirit");
    let mut s = Script::new(sc.build());
    tempt(&mut s, source);
    s.cast("Test Reed Twin").target_object(source).pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| s.st.object(**id).is_token)
        .unwrap();
    assert!(may_block(&s.st, copy, spirit));
    assert!(!may_block(&s.st, source, spirit));
}
#[test]
fn reject_other_predicates_and_aura_exceptions() {
    for bad in [
        WARD.replace("IsRingbearer", "!IsRingbearer"),
        WARD.replace("IsRingbearer", "IsRingbearer+YouCtrl"),
        WARD.replace("Ring-bearers", "Ring-bearers:Except"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
