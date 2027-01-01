//! D-907. A hidden description can still grant an ability.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIP: &str = "Name:Test Sky Coach\nManaCost:3\nTypes:Legendary Artifact Spacecraft\nPT:3/5\nK:Station:4\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE4_CHARGE | AddType$ Creature | AddKeyword$ Flying | AddStaticAbility$ Gift | Description$ STATION 4+ Flying,,,Text.\n\
 SVar:Gift:Mode$ Continuous | Affected$ Creature.Legendary+YouCtrl+Other+tapped | AddKeyword$ Indestructible | Secondary$ True | Description$ Text.\nOracle:Station";
const PILOT: &str =
    "Name:Test Air Captain\nManaCost:3\nTypes:Legendary Creature Pilot\nPT:4/4\nOracle:";
const CREW: &str = "Name:Test Air Crew\nManaCost:3\nTypes:Creature Pilot\nPT:3/3\nOracle:";
const DRAIN: &str = "Name:Test Air Leak\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Air Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GUIDE: &str = "Name:Test Air Guide\nManaCost:4\nTypes:Legendary Creature Pilot\nPT:4/4\nK:Haste\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Draw | TriggerDescription$ Text.\n\
 SVar:Draw:DB$ Draw | NumCards$ X | SubAbility$ Gift\n\
 SVar:Gift:DB$ Token | ConditionDefined$ Self | ConditionPresent$ Creature.powerGE7 | TokenAmount$ 2 | TokenScript$ test_air_gear\n\
 SVar:X:Count$Valid Creature.attacking+equipped\n\
 S:Mode$ Continuous | Affected$ Creature.Other+YouCtrl+withoutDefender | AddSVar$ Favor | Secondary$ True\n\
 SVar:Favor:SVar:EquipMe:Once\nOracle:Haste";
const GEAR: &str = "Name:Test Air Gear\nManaCost:no cost\nTypes:Artifact\nOracle:";
const RIG: &str = "Name:Test Air Rig\nManaCost:3\nTypes:Artifact Equipment\nS:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 3 | Description$ Text.\nOracle:Text.";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SHIP, PILOT, CREW, DRAIN, CUT, GUIDE, RIG],
            &[("test_air_gear", GEAR)],
        ),
        907,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, step);
    sc
}
#[test]
fn a_station_symbol_gives_a_static_ability_while_charged() {
    let mut sc = setup(Step::PrecombatMain);
    let ship = sc.card(A, Battlefield, "Test Sky Coach");
    let pilot = sc.card(A, Battlefield, "Test Air Captain");
    let other = sc.card(B, Battlefield, "Test Air Captain");
    let crew = sc.card(A, Battlefield, "Test Air Crew");
    let resting = sc.card(A, Battlefield, "Test Air Guide");
    for id in [ship, other, crew] {
        sc.tapped(id);
    }
    sc.cards(A, Hand, &["Test Air Leak", "Test Air Cut", "Test Air Cut"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(ship)).join(" ").to_lowercase();
    assert!(
        text.contains("station 4+") && text.contains("indestructible"),
        "{text}"
    );
    s.activate("Test Sky Coach")
        .pick("tap captain", |_, o| *o == OptionDesc::Card { card: pilot });
    assert!(!chars(&s.st, pilot).has(Keyword::Indestructible));
    s.pass_all();
    assert_eq!(s.st.object(ship).counters_of(CounterKind::CHARGE), 4);
    assert!(chars(&s.st, ship).is(CardType::Creature));
    assert!(chars(&s.st, pilot).has(Keyword::Indestructible));
    for id in [ship, crew, other, resting] {
        assert!(!chars(&s.st, id).has(Keyword::Indestructible));
    }
    s.cast("Test Air Cut").target_object(pilot).pass_all();
    assert_eq!(s.st.object(pilot).zone, Battlefield);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.cast("Test Air Leak").target_object(ship).pass_all();
        assert!(!chars(&g.st, pilot).has(Keyword::Indestructible));
        g.cast("Test Air Cut").target_object(pilot).pass_all();
        assert!(g.find(A, Graveyard, "Test Air Captain").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn the_hint_leaves_equipment_and_the_actual_attack_ability_unchanged() {
    for equipped in [true, false] {
        let mut sc = setup(Step::BeginningOfCombat);
        let guide = sc.card(A, Battlefield, "Test Air Guide");
        let crew = sc.card(A, Battlefield, "Test Air Crew");
        let resting = sc.card(A, Battlefield, "Test Air Captain");
        sc.tapped(resting);
        for id in [guide, crew, resting] {
            if id == guide && !equipped {
                continue;
            }
            let rig = sc.card(A, Battlefield, "Test Air Rig");
            sc.attach(rig, id);
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        for attacker in [guide, crew] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1 + u32::from(equipped));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.name(id) == "Test Air Gear")
                .count(),
            if equipped { 2 } else { 0 }
        );
    }
}
#[test]
fn other_hidden_lines_and_unknown_renamings_stay_blocked() {
    for bad in [
        SHIP.replace("Secondary$ True", "Secondary$ Something"),
        SHIP.replace("Secondary$ True", "Secondary$ True | Extra$ True"),
        GUIDE.replace("EquipMe:Once", "Other:Once"),
        GUIDE.replace("Secondary$ True", "Secondary$ True | AddPower$ 2"),
        GUIDE.replace("Secondary$ True", "Secondary$ Something"),
        GUIDE.replace("SVar:Favor:SVar:EquipMe:Once\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
