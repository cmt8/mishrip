//! D-182. Invented Station cards. See docs/rules-notes/d182-station.md.

use ai::HeuristicAgent;
use card_model::{CardType, CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHARGE: CounterKind = CounterKind::CHARGE;
const SHIP: &str = "Name:Test Starglider\nManaCost:0\nTypes:Artifact Spacecraft\nPT:4/5\nK:Station:5\n\
    S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE2_CHARGE | AddAbility$ Gift | Description$ STATION 2+ Text.\n\
    SVar:Gift:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\n\
    S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE5_CHARGE | AddType$ Creature | AddKeyword$ Flying | Description$ STATION 5+ Flying\n\
    Oracle:Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery.)";
const PILOT: &str = "Name:Test Trainee\nManaCost:0\nTypes:Creature Pilot\nPT:2/3\nOracle:";
const CAPTAIN: &str = "Name:Test Navigator\nManaCost:0\nTypes:Creature Pilot\nPT:3/4\nOracle:";
const STRONGER: &str = "Name:Test Training\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | NumAtt$ 3 | NumDef$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Takeoff\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut list = vec![SHIP, PILOT, CAPTAIN, STRONGER, LIFT];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&list, &[]),
        182,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn station(s: &Script, id: ObjectId, option: &OptionDesc) -> bool {
    matches!(option, OptionDesc::ActivateAbility {source,ability} if *source == id && s.st.catalog.ability(*ability).station_threshold().is_some())
}

fn can_station(s: &Script, id: ObjectId) -> bool {
    s.has(|s, o| station(s, id, o))
}

fn activate(s: &mut Script, id: ObjectId, payer: ObjectId) {
    s.pick("station", |s, o| station(s, id, o));
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick("pay", |_, o| *o == OptionDesc::Card { card: payer });
}

#[test]
fn station_cost_is_another_untapped_creature_and_not_a_tap_symbol() {
    let mut sc = scenario(&[]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    sc.counters(ship, CHARGE, 5);
    let tapped = sc.card(A, Zone::Battlefield, "Test Navigator");
    sc.tapped(tapped);
    sc.card(B, Zone::Battlefield, "Test Trainee");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, ship).is(CardType::Creature));
    assert!(!can_station(&s, ship));
    s.pass();
    assert!(!can_station(&s, ship));

    let mut sc = scenario(&[]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    sc.tapped(ship);
    sc.counters(ship, CHARGE, 5);
    sc.sick(ship);
    let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
    sc.sick(pilot);
    let mut s = Script::new(sc.build());
    activate(&mut s, ship, pilot);
    assert!(s.st.object(pilot).tapped);
    assert!(s.st.stack[0].all_targets().next().is_none());
    assert_eq!(player_view(&s.st, B).stack[0].about, Some(pilot));
    s.pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 7);
}

#[test]
fn station_is_sorcery_speed() {
    for step in [Step::PrecombatMain, Step::Upkeep] {
        let mut sc = scenario(&[]);
        sc.turn(A, step);
        let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
        sc.card(A, Zone::Battlefield, "Test Trainee");
        sc.card(A, Zone::Hand, "Test Training");
        let mut s = Script::new(sc.build());
        assert_eq!(can_station(&s, ship), step == Step::PrecombatMain);
        s.cast("Test Training").target("Test Trainee");
        assert!(!can_station(&s, ship));
    }
}

#[test]
fn thresholds_grant_abilities_and_only_the_last_one_sets_base_stats() {
    let mut sc = scenario(&[]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
    let captain = sc.card(A, Zone::Battlefield, "Test Navigator");
    sc.counters(ship, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let gift = |s: &Script, o: &OptionDesc| matches!(o,OptionDesc::ActivateAbility {source,ability} if *source == ship && s.st.catalog.ability(*ability).station_threshold().is_none());
    assert!(!s.has(gift));
    activate(&mut s, ship, pilot);
    s.pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 2);
    let c = chars(&s.st, ship);
    assert!(!c.has(Keyword::Flying));
    assert!(!c.is(CardType::Creature));
    assert!(s.has(gift));
    activate(&mut s, ship, captain);
    s.pass_all();
    let c = chars(&s.st, ship);
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert_eq!((c.power, c.toughness), (Some(5), Some(6)));
    assert!(c.has(Keyword::Flying));
    assert!(!can_station(&s, ship), "it cannot tap itself");
    s.pick("granted ability", gift).pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn station_checks_power_on_resolution_and_uses_last_known_power_if_gone() {
    for leave in [false, true] {
        let mut sc = scenario(&[]);
        let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
        let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
        sc.cards(A, Zone::Hand, &["Test Training", "Test Takeoff"]);
        let mut s = Script::new(sc.build());
        activate(&mut s, ship, pilot);
        s.cast("Test Training").target_object(pilot).pass_all();
        assert_eq!(chars(&s.st, pilot).power, Some(5));
        if leave {
            s.cast("Test Takeoff").target_object(pilot).pass_all();
            assert!(!s.st.objects.contains_key(&pilot));
        }
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.object(ship).counters_of(CHARGE), 5);
            assert!(chars(&g.st, ship).is(CardType::Creature));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn zero_and_negative_power_are_legal_and_do_not_remove_charge() {
    for p in [0, -2] {
        let weaker = STRONGER
            .replace("NumAtt$ 3", &format!("NumAtt$ {}", p - 2))
            .replace("Test Training", "Test Daze");
        let mut sc = scenario(&[&weaker]);
        let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
        let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
        sc.counters(ship, CHARGE, 3);
        sc.card(A, Zone::Hand, "Test Daze");
        let mut s = Script::new(sc.build());
        activate(&mut s, ship, pilot);
        s.cast("Test Daze").target_object(pilot).pass_all();
        assert_eq!(chars(&s.st, pilot).power, Some(p));
        s.pass_all();
        assert_eq!(s.st.object(ship).counters_of(CHARGE), 3);
        assert_eq!(
            s.count(|e| matches!(e, Event::CountersPut { .. } | Event::CountersRemoved { .. })),
            0
        );
        let pilot = PILOT
            .replace("2/3", &format!("{p}/3"))
            .replace("Test Trainee", "Test Weakling");
        let mut sc = scenario(&[&pilot]);
        let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
        let weak = sc.card(A, Zone::Battlefield, "Test Weakling");
        let mut s = Script::new(sc.build());
        activate(&mut s, ship, weak);
        s.pass_all();
        assert_eq!(s.st.object(ship).counters_of(CHARGE), 0);
    }
}

#[test]
fn copying_station_keeps_the_creature_and_checks_its_power_again() {
    let echo = "Name:Test Second Shift\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
    let mut sc = scenario(&[echo]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
    sc.cards(A, Zone::Hand, &["Test Second Shift", "Test Training"]);
    let mut s = Script::new(sc.build());
    activate(&mut s, ship, pilot);
    let ability = s.st.stack[0].id;
    s.cast("Test Second Shift")
        .target_object(ability)
        .pass_all();
    assert_eq!(s.st.stack[1].subject, Some(pilot));
    s.pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 2);
    s.cast("Test Training")
        .target_object(pilot)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 7);
}

#[test]
fn counter_replacement_and_removal_update_the_station_symbols() {
    let season = "Name:Test Charged Air\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
        SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let drain = "Name:Test Ground\nManaCost:0\nTypes:Instant\n\
        A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[season, drain]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    let pilot = sc.card(A, Zone::Battlefield, "Test Navigator");
    sc.card(A, Zone::Battlefield, "Test Charged Air");
    sc.card(A, Zone::Hand, "Test Ground");
    let mut s = Script::new(sc.build());
    activate(&mut s, ship, pilot);
    s.pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 6);
    assert!(chars(&s.st, ship).is(CardType::Creature));
    s.cast("Test Ground").target_object(ship).pass_all();
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 4);
    let c = chars(&s.st, ship);
    assert!(!c.is(CardType::Creature));
    assert!(!c.has(Keyword::Flying));
    assert_eq!((c.power, c.toughness), (None, None));
}

#[test]
fn the_box_does_not_grant_stats_off_the_battlefield_or_follow_a_new_object() {
    let mut sc = scenario(&[]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
    sc.counters(ship, CHARGE, 5);
    sc.card(A, Zone::Hand, "Test Takeoff");
    let mut s = Script::new(sc.build());
    activate(&mut s, ship, pilot);
    s.cast("Test Takeoff").target_object(ship).pass_all();
    let card = s.find(A, Zone::Hand, "Test Starglider").unwrap();
    assert_eq!(
        (s.st.card_def(card).power, s.st.card_def(card).toughness),
        (None, None)
    );
    let c = chars(&s.st, card);
    assert_eq!((c.power, c.toughness), (None, None));
    s.pass_all();
    s.cast("Test Starglider").pass_all();
    let new = s.find(A, Zone::Battlefield, "Test Starglider").unwrap();
    assert_eq!(s.st.object(new).counters_of(CHARGE), 0);
    assert!(!chars(&s.st, new).is(CardType::Creature));
}

#[test]
fn a_planet_grants_an_ability_but_never_becomes_a_creature() {
    let planet = "Name:Test Horizon\nManaCost:no cost\nTypes:Land Planet\nK:Station:2\n\
        S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE2_CHARGE | AddAbility$ Bless | Description$ STATION 2+ Text.\n\
        SVar:Bless:AB$ GainLife | Cost$ T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Station";
    let mut sc = scenario(&[planet]);
    let land = sc.card(A, Zone::Battlefield, "Test Horizon");
    let pilot = sc.card(A, Zone::Battlefield, "Test Trainee");
    let mut s = Script::new(sc.build());
    activate(&mut s, land, pilot);
    s.pass_all();
    assert!(!chars(&s.st, land).is(CardType::Creature));
    s.activate("Test Horizon").pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn agent_chooses_the_best_pilot_and_stops_after_the_last_threshold() {
    let mut sc = scenario(&[]);
    let ship = sc.card(A, Zone::Battlefield, "Test Starglider");
    sc.tapped(ship);
    sc.counters(ship, CHARGE, 2);
    sc.card(A, Zone::Battlefield, "Test Trainee");
    let best = sc.card(A, Zone::Battlefield, "Test Navigator");
    let mut s = Script::new(sc.build());
    let mut bot = HeuristicAgent::new(5, s.st.catalog.clone());
    let r = bot.decide(&player_view(&s.st, A), s.decision());
    s.respond(r);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    let r = bot.decide(&player_view(&s.st, A), s.decision());
    s.respond(r).pass_all();
    assert!(s.st.object(best).tapped);
    assert_eq!(s.st.object(ship).counters_of(CHARGE), 5);
    assert!(can_station(&s, ship));
    let Response::Pick(pick) = bot.decide(&player_view(&s.st, A), s.decision()) else {
        panic!("priority")
    };
    assert_eq!(s.options()[pick[0]], OptionDesc::Pass);
}

#[test]
fn ambiguous_or_inconsistent_thresholds_stay_blocked() {
    for bad in [
        SHIP.replace("Station:5", "Station:0"),
        SHIP.replace("Station:5", "Station:X"),
        SHIP.replace("Station:5", "Station:5\nS:Mode$ TapPowerValue | ValidCard$ Creature.YouCtrl | ValidSA$ Activated.Station | Value$ Toughness | Description$ Text."),
        SHIP.replace("Station:5", "Station:5\nT:Mode$ Stationed | ValidCard$ Card.Self | ValidCrew$ Creature | Execute$ GiftUponStation | TriggerDescription$ Text.\nSVar:GiftUponStation:DB$ GainLife | LifeAmount$ 1"),
        SHIP.replace("Station:5", "Station:6"),
        SHIP.replace("Station:5", "Station:5\nK:Station:5"),
        SHIP.replace("GE5_CHARGE", "GE5_LORE"),
        SHIP.replace("GE5_CHARGE", "LE5_CHARGE"),
        SHIP.replace("GE5_CHARGE", "GE5_CHARGE+Tapped"),
        SHIP.replace("PT:4/5\n", ""),
        SHIP.replace("AddType$ Creature | ", ""),
        SHIP.replace("Artifact Spacecraft", "Artifact Creature Spacecraft"),
        SHIP.replace("AddAbility$ Gift", "AddType$ Creature | AddAbility$ Gift"),
        SHIP.replace(
            "AddType$ Creature",
            "AddType$ Creature | SetPower$ 3 | SetToughness$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_printed_symbols_include_their_granted_text_and_stats() {
    let ship = SHIP.replace(
        "Oracle:Station (",
        "Oracle:STATION 2+ {T}: You gain 1 life. Station (",
    );
    let cat = forge_test_catalog(&[&ship], &[]);
    let lines = card_model::describe::rules_text(cat.get(cat.find("Test Starglider").unwrap()));
    let lower = lines.iter().find(|s| s.contains("Station 2+")).unwrap();
    assert!(lower.contains("{T}") && !lower.contains('"'), "{lower}");
    let higher = lines.iter().find(|s| s.contains("Station 5+")).unwrap();
    assert!(
        higher.contains("4/5") && higher.to_lowercase().contains("flying"),
        "{higher}"
    );
    let bad = ship.replace("You gain 1 life.", "It deals 1 damage.");
    assert!(forge_test_blockers(&bad).contains(&"oracle:says damage".to_string()));
}
