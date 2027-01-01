//! D-1635. See docs/rules-notes/d1635-equipment-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Spark Relay\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ ExcessDamage | ValidTarget$ Creature.OppCtrl,Planeswalker.OppCtrl | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ DealDamage | ValidTgts$ Creature.!TriggeredTarget,Player,Planeswalker.!TriggeredTarget,Battle.!TriggeredTarget | NumDmg$ X\n\
SVar:X:TriggerCount$DamageAmount\nOracle:Text.";
const GEAR: &str = "Name:Test Spark Flask\nManaCost:R\nTypes:Artifact Equipment\nK:Lifelink\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddAbility$ Toss | Description$ Text.\n\
SVar:Toss:AB$ DealDamage | Cost$ 1 R T Unattach<OriginalHost/Test Spark Flask> | NumDmg$ 4 | DamageSource$ OriginalHost | ValidTgts$ Any | SubAbility$ Catch | SpellDescription$ Text.\n\
SVar:Catch:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Defined$ OriginalHost\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Card.Legendary | AddPower$ 2 | Description$ Text.\nK:Equip:1 R\nOracle:Text.";
const STRIKE: &str = "Name:Test Spark Dart\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 7 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Spark Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Spark Wall\nManaCost:2\nTypes:Creature Wall\nPT:0/2\nK:Indestructible\nOracle:Indestructible";
const HOST: &str =
    "Name:Test Spark Scout\nManaCost:G\nTypes:Legendary Creature Scout\nPT:1/3\nOracle:";
const LAMP: &str = "Name:Test Spark Lamp\nManaCost:1\nTypes:Enchantment\nA:AB$ Mana | Cost$ Sac<1/Artifact> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Spark Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nK:Protection from red\nOracle:Protection from red";
fn setup() -> Scenario {
    let bird = FOX.replace("Fox", "Bird").replace("red", "green");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, GEAR, STRIKE, BREAK, WALL, HOST, FOX, &bird, LAMP],
            &[],
        ),
        1635,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Spark Mist", "Test Spark Dart"]);
    sc
}
fn has_target(s: &Script, id: ObjectId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(id),
    })
}
#[test]
fn exclude_only_this_recipient_and_trigger_again_on_new_excess() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Spark Relay");
    let wall = sc.card(B, Battlefield, "Test Spark Wall");
    let wolf = sc.card(B, Battlefield, "Test Spark Scout");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("any target other than that permanent"),
        "{words}"
    );
    s.cast("Test Spark Dart").target_object(wall).pass_all();
    assert!(!has_target(&s, wall));
    assert!(has_target(&s, wolf));
    s.target_object(wolf).pass_all();
    assert!(has_target(&s, wall));
    assert!(!s.st.still_there(wolf));
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source:id,..} if *id==source)),
        2
    );
    assert!(s.st.stack.is_empty());
}
fn equip(sc: &mut Scenario) -> (ObjectId, ObjectId) {
    let host = sc.card(A, Battlefield, "Test Spark Scout");
    let flask = sc.card(A, Battlefield, "Test Spark Flask");
    sc.attach(flask, host);
    sc.cards(A, Battlefield, &["Mountain"; 2]);
    (host, flask)
}
#[test]
fn tap_the_host_and_detach_only_the_equipment_that_granted_the_chosen_ability() {
    let mut sc = setup();
    let (host, first) = equip(&mut sc);
    let second = sc.card(A, Battlefield, "Test Spark Flask");
    sc.attach(second, host);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(first)).join(" ");
    assert!(
        words.contains("Unattach this Equipment")
            && words.contains("Equipment deals 4 damage to any target"),
        "{words}"
    );
    let v = player_view(&s.st, A);
    assert_eq!(
        v.battlefield.iter().find(|o| o.id == host).unwrap().power,
        Some(5)
    );
    let labels = s
        .options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==host))
        .map(|o| option_line(&v, o))
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0], labels[1]);
    s.pick("detach second",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==host && ability.gained_from==Some(second.0))).target_player(B);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pay();
        assert!(g.st.object(host).tapped);
        assert_eq!(g.st.object(first).attached_to, Some(host));
        assert_eq!(g.st.object(second).attached_to, None);
        assert_eq!(
            player_view(&g.st, A)
                .battlefield
                .iter()
                .find(|o| o.id == host)
                .unwrap()
                .power,
            Some(3)
        );
        assert_eq!(g.st.stack[0].subject, Some(second));
        g.pass_all();
        assert_eq!(g.st.player(B).life, 36);
        assert_eq!(g.st.player(A).life, 44);
        assert!(g.st.still_there(first));
        assert!(g.find(A, Hand, "Test Spark Flask").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==second)),
            1
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[mark..], replay.events);
}
#[test]
fn only_the_creature_controller_activates_but_the_owner_recovers_the_equipment() {
    let mut sc = setup();
    let host = sc.card(A, Battlefield, "Test Spark Wall");
    let gear = sc.card(B, Battlefield, "Test Spark Flask");
    sc.attach(gear, host);
    sc.cards(A, Battlefield, &["Mountain"; 2]);
    let mut s = Script::new(sc.build());
    assert_eq!(
        player_view(&s.st, A)
            .battlefield
            .iter()
            .find(|o| o.id == host)
            .unwrap()
            .power,
        Some(0)
    );
    s.activate("Test Spark Wall")
        .target_player(B)
        .pay()
        .pass_all();
    assert!(s.find(B, Hand, "Test Spark Flask").is_some());
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn protection_checks_creature_for_targeting_and_equipment_for_damage() {
    let mut sc = setup();
    equip(&mut sc);
    let fox = sc.card(B, Battlefield, "Test Spark Fox");
    let bird = sc.card(B, Battlefield, "Test Spark Bird");
    let mut s = Script::new(sc.build());
    s.activate("Test Spark Scout");
    assert!(!has_target(&s, bird));
    assert!(has_target(&s, fox));
    s.target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(fox).damage_marked, 0);
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.find(A, Hand, "Test Spark Flask").is_some());
}
#[test]
fn a_destroyed_equipment_still_deals_damage_but_an_illegal_target_prevents_the_return() {
    for remove_target in [false, true] {
        let mut sc = setup();
        let (_, gear) = equip(&mut sc);
        let victim = sc.card(B, Battlefield, "Test Spark Scout");
        let mut s = Script::new(sc.build());
        s.activate("Test Spark Scout").target_object(victim).pay();
        s.cast("Test Spark Mist")
            .target_object(if remove_target { victim } else { gear })
            .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.find(A, Hand, "Test Spark Flask").is_none());
            assert_eq!(g.st.player(A).life, if remove_target { 40 } else { 44 });
            assert_eq!(g.st.still_there(gear), remove_target);
            assert!(!g.st.still_there(victim));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn mana_abilities_must_preserve_the_donor() {
    for spare in [false, true] {
        let mut sc = setup();
        let host = sc.card(A, Battlefield, "Test Spark Scout");
        let gear = sc.card(A, Battlefield, "Test Spark Flask");
        sc.attach(gear, host);
        sc.cards(A, Battlefield, &["Forest", "Test Spark Lamp"]);
        let fuel = spare.then(|| sc.card(A, Battlefield, "Test Spark Flask"));
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==host)),
            spare
        );
        if let Some(fuel) = fuel {
            s.activate("Test Spark Scout").target_player(B).pay();
            assert_eq!(s.options(), [OptionDesc::Card { card: fuel }]);
            s.pick("fuel", |_, o| *o == OptionDesc::Card { card: fuel })
                .pay();
            assert_eq!(s.st.object(gear).attached_to, None);
        }
    }
}
#[test]
fn require_one_exact_grant_and_the_permanent_exclusion_for_each_kind() {
    for bad in [
        WATCH.replace("Battle.!TriggeredTarget", "Battle"),
        WATCH
            .replace("ExcessDamage", "ExcessDamageAll")
            .replace(",Planeswalker.OppCtrl", "")
            .replace("NumDmg$ X", "NumDmg$ 1"),
        GEAR.replace("AffectedDefined$ Equipped", "AffectedDefined$ Self"),
        GEAR.replace("DamageSource$ OriginalHost", "DamageSource$ Self"),
        GEAR.replace("Defined$ OriginalHost", "Defined$ Self"),
        GEAR.replace("Unattach<OriginalHost/", "Unattach<CARDNAME/"),
        GEAR.replace(" T Unattach", " Unattach"),
        GEAR.replace(" T Unattach", " T T Unattach"),
        GEAR.replace("1 R T", "X R T"),
        GEAR.replace("Destination$ Hand", "Destination$ Library"),
        GEAR.replace("NumDmg$ 4", "NumDmg$ 4 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2361. See docs/rules-notes/d2361-granting-equipment-cost.md.
const PEBBLE: &str = "Name:Test Spark Pebble\nManaCost:1\nTypes:Artifact Equipment\n\
S:Mode$ Continuous | Affected$ Creature.EquippedBy | AddAbility$ Throw | Description$ Text.\n\
SVar:Throw:AB$ DealDamage | Cost$ 1 T Sac<1/OriginalHost/Pebble> | CostDesc$ Text. | ValidTgts$ Any | NumDmg$ 2\nK:Equip:1\nOracle:Text.";
const MAKER: &str = "Name:Test Spark Maker\nManaCost:3\nTypes:Creature Artificer\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_gravel | TokenOwner$ You\nOracle:Text.";
const TAKE: &str = "Name:Test Spark Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn pebbles() -> Scenario {
    let token = PEBBLE
        .replace("Pebble", "Gravel")
        .replace("ManaCost:1", "ManaCost:no cost");
    let host = HOST.replace("Oracle:", "K:Haste\nK:Lifelink\nOracle:Haste, lifelink");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&host, MAKER, PEBBLE, LAMP, BREAK, TAKE],
            &[("test_gravel", &token)],
        ),
        2361,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn can_throw(s: &Script, host: ObjectId, gear: ObjectId) -> bool {
    s.has(|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==host && ability.gained_from==Some(gear.0)))
}
#[test]
fn the_chosen_grant_is_sacrificed_and_the_host_deals_damage_even_after_leaving() {
    let mut sc = pebbles();
    let host = sc.card(A, Battlefield, "Test Spark Scout");
    let first = sc.card(A, Battlefield, "Test Spark Pebble");
    let second = sc.card(A, Battlefield, "Test Spark Pebble");
    sc.attach(first, host);
    sc.attach(second, host);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Spark Mist");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(first)).join(" ");
    assert!(words.contains("Sacrifice this Equipment"), "{words}");
    assert!(can_throw(&s, host, first) && can_throw(&s, host, second));
    s.pick("throw second",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==host && ability.gained_from==Some(second.0))).target_player(B);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert!(g.st.object(host).tapped);
        assert!(!g.st.still_there(second));
        assert_eq!(g.st.object(first).attached_to, Some(host));
        assert!(g.find(A, Graveyard, "Test Spark Pebble").is_some());
        g.cast("Test Spark Mist")
            .target_object(host)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert_eq!(g.st.player(B).life, 38);
        assert_eq!(
            g.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==host)),
            1
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn stealing_the_creature_does_not_allow_sacrificing_the_equipment_until_stolen_too() {
    let mut sc = pebbles();
    let host = sc.card(B, Battlefield, "Test Spark Scout");
    let gear = sc.card(B, Battlefield, "Test Spark Pebble");
    sc.attach(gear, host);
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Spark Capture"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Spark Capture").target_object(host).pass_all();
    assert_eq!(s.st.object(gear).attached_to, Some(host));
    assert!(!can_throw(&s, host, gear));
    s.cast("Test Spark Capture").target_object(gear).pass_all();
    assert!(can_throw(&s, host, gear));
    s.activate("Test Spark Scout")
        .target_player(B)
        .pay()
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Spark Pebble").is_some());
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn landfall_equipment_token_grants_the_throw_and_can_be_sacrificed() {
    let mut sc = pebbles();
    let host = sc.card(A, Battlefield, "Test Spark Maker");
    let land = sc.card(A, Hand, "Forest");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.pick(
        "land",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
    )
    .pass_all();
    let gear = s.find(A, Battlefield, "Test Spark Gravel").unwrap();
    s.activate("Test Spark Gravel")
        .target_object(host)
        .pay()
        .pass_all();
    assert!(can_throw(&s, host, gear));
    s.activate("Test Spark Maker")
        .target_player(B)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(gear));
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn reserve_the_equipment_for_sacrifice_and_check_the_creatures_tap() {
    for (spare, sick) in [(false, false), (true, false), (true, true)] {
        let mut sc = pebbles();
        let host = sc.card(A, Battlefield, "Test Spark Maker");
        if sick {
            sc.sick(host);
        }
        let gear = sc.card(A, Battlefield, "Test Spark Pebble");
        sc.attach(gear, host);
        sc.card(A, Battlefield, "Test Spark Lamp");
        if spare {
            sc.card(A, Battlefield, "Test Spark Pebble");
        }
        let s = Script::new(sc.build());
        assert_eq!(can_throw(&s, host, gear), spare && !sick);
    }
}
#[test]
fn reject_variants_that_change_the_grant_cost_or_damage_source() {
    for bad in [
        PEBBLE.replace(" T Sac", " Sac"),
        PEBBLE.replace("1 T Sac", "X T Sac"),
        PEBBLE.replace("Sac<1/", "Sac<2/"),
        PEBBLE.replace("NumDmg$ 2", "NumDmg$ 2 | DamageSource$ OriginalHost"),
        PEBBLE.replace("NumDmg$ 2", "NumDmg$ 2 | Optional$ True"),
        PEBBLE.replace("Creature.EquippedBy", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn ordinary_costs_keep_the_previous_fields_and_hash_markers() {
    use card_model::Cost;
    use engine_core::hash::stable_hash;
    // Pre-extension encoding. The stable hash also observes the
    // skip_field calls that are invisible in the JSON.
    let json = r#"{"mana":null,"tap":false,"sacrifice_self":false,"sacrifice":null,"discard":null,"life":0,"discard_self":false,"exile_self":false}"#;
    let old: Cost = serde_json::from_str(json).unwrap();
    assert_eq!(old, Cost::default());
    assert_eq!(serde_json::to_string(&old).unwrap(), json);
    assert_eq!(stable_hash(&old), 16_400_813_793_432_491_814);
    let with_gear = Cost {
        sacrifice_grantor: true,
        ..old.clone()
    };
    assert_ne!(stable_hash(&with_gear), stable_hash(&old));
    assert_eq!(
        serde_json::from_str::<Cost>(&serde_json::to_string(&with_gear).unwrap()).unwrap(),
        with_gear
    );
}
