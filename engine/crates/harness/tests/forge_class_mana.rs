//! D-1576. See docs/rules-notes/d1576-class-mana.md.
use card_model::{AbilityDef, Condition, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROOM: &str = "Name:Test Fire School\nManaCost:U\nTypes:Enchantment Class\n\
A:AB$ GainLife | Cost$ U | LifeAmount$ 1 | SpellDescription$ Text.\n\
K:Class:2:0:AddStaticAbility$ Tutors\n\
SVar:Tutors:Mode$ Continuous | EffectZone$ Battlefield | Affected$ Creature.YouCtrl | AddAbility$ Produce | Secondary$ True | Description$ Text.\n\
SVar:Produce:AB$ Mana | Cost$ T | Produced$ Combo U R | Amount$ 1 | RestrictValid$ Spell.Instant,Spell.Sorcery,Activated.ClassLevelUp | SpellDescription$ Text.\n\
K:Class:3:U R:AddTrigger$ Lesson\n\
SVar:Lesson:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Hurt | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Hurt:DB$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ X | DamageSource$ TriggeredCard\n\
SVar:X:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl\nOracle:Text.";
const OTHER: &str = "Name:Test Grove School\nManaCost:0\nTypes:Enchantment Class\n\
K:Class:2:U:AddStaticAbility$ Practice\n\
SVar:Practice:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | Description$ Text.\nK:Class:3:U:AddStaticAbility$ Practice\nOracle:Text.";
const BAT: &str = "Name:Test Fire Bat\nManaCost:U\nTypes:Creature Bat\nPT:1/1\nOracle:";
const INSTANT: &str = "Name:Test Blue Lesson\nManaCost:U\nTypes:Instant\nK:Lifelink\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SORCERY: &str = "Name:Test Red Lesson\nManaCost:R\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Shush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Instant | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[ROOM, OTHER, BAT, INSTANT, SORCERY, COUNTER, COPY, RETURN],
            &[],
        ),
        1576,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let room = sc.card(A, Battlefield, "Test Fire School");
    let other = sc.card(A, Battlefield, "Test Grove School");
    for _ in 0..5 {
        sc.card(A, Battlefield, "Test Fire Bat");
    }
    for name in [
        "Test Echo",
        "Test Break",
        "Test Fire Bat",
        "Test Blue Lesson",
        "Test Red Lesson",
        "Test Fire School",
    ] {
        sc.card(A, Hand, name);
    }
    sc.card(B, Hand, "Test Shush");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Blue Lesson"));
    s.activate("Test Fire School").pass_all();
    (s, room, other)
}
fn is_level(s: &Script, o: &OptionDesc, id: ObjectId) -> bool {
    matches!(o,OptionDesc::ActivateAbility{source,ability} if id==*source && matches!(s.st.catalog.ability(*ability),AbilityDef::Activated{only_if:Some(Condition::ClassLevel{..}),..}))
}
#[test]
fn restricted_mana_can_gain_another_class_level_but_not_pay_ordinary_activations() {
    let (mut s, room, other) = setup();
    let text = rules_text(s.st.card_def(room)).join(" ");
    assert!(
        text.contains("gain a Class level") && text.contains("it deals"),
        "{text}"
    );
    for pooled in [false, true] {
        if pooled {
            s.tap("Test Fire Bat", ManaType::Blue);
        }
        assert!(s.can_cast("Test Blue Lesson") && s.can_cast("Test Red Lesson"));
        assert!(!s.can_cast("Test Fire Bat") && !s.can_cast("Test Fire School"));
        assert!(s.has(|s, o| is_level(s, o, room)) && s.has(|s, o| is_level(s, o, other)));
        assert!(!s.has(
            |s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==room)
                && !is_level(s, o, room)
        ));
    }
    s.activate("Test Grove School").pay().pass_all();
    s.activate("Test Fire School");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay().pass_all();
        assert_eq!(
            player_view(&g.st, B)
                .battlefield
                .iter()
                .find(|p| p.id == room)
                .unwrap()
                .class_level,
            Some(3)
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_spell_deals_the_damage_even_after_a_counter() {
    for countered in [false, true] {
        let (mut s, _, _) = setup();
        s.tap("Test Fire Bat", ManaType::Red)
            .cast("Test Red Lesson")
            .pay()
            .pass_all();
        s.tap("Test Fire Bat", ManaType::Red)
            .activate("Test Fire School")
            .pay()
            .pass_all();
        s.cast("Test Blue Lesson").pay();
        assert_eq!(s.st.stack.len(), 2);
        let spell = s.st.stack[0].id;
        if countered {
            s.pass().cast("Test Shush").target_object(spell).pass_all();
            assert_eq!(s.st.stack.len(), 1);
        }
        s.pass_all();
        assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,amount:2,combat:false,..} if *source==spell)),1);
        assert_eq!(s.st.player(B).life, 18);
        assert_eq!(s.st.player(A).life, 22);
    }
}
#[test]
fn the_count_is_recomputed_as_each_trigger_resolves() {
    let (mut s, _, _) = setup();
    s.tap("Test Fire Bat", ManaType::Red)
        .activate("Test Fire School")
        .pay()
        .pass_all();
    s.tap("Test Fire Bat", ManaType::Red)
        .cast("Test Red Lesson")
        .pay()
        .cast("Test Blue Lesson")
        .pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn losing_the_class_ends_the_grant_but_leaves_the_pool_restricted() {
    let (mut s, room, other) = setup();
    s.tap("Test Fire Bat", ManaType::Blue)
        .cast("Test Break")
        .target_object(room)
        .pass_all();
    assert!(!s.can_cast("Test Fire Bat") && !s.can_cast("Test Red Lesson"));
    assert!(s.can_cast("Test Blue Lesson") && s.has(|s, o| is_level(s, o, other)));
    s.activate("Test Grove School").pay().pass_all();
    assert!(!s.can_cast("Test Blue Lesson"));
}
#[test]
fn copying_a_spell_does_not_add_another_trigger_or_increment_the_count() {
    let (mut s, _, _) = setup();
    s.tap("Test Fire Bat", ManaType::Red)
        .activate("Test Fire School")
        .pay()
        .pass_all();
    s.cast("Test Blue Lesson").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Echo")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn other_sources_and_spending_filters_stay_blocked() {
    for bad in [
        ROOM.replace("Activated.ClassLevelUp", "Activated.ClassLevelUp+Creature"),
        ROOM.replace("Activated.ClassLevelUp", "Spell.ClassLevelUp"),
        ROOM.replace(
            "DamageSource$ TriggeredCard",
            "DamageSource$ TriggeredSource",
        ),
        ROOM.replace("ValidPlayers$ Player.Opponent", "ValidPlayers$ Player"),
        ROOM.replace(
            "Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You",
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
