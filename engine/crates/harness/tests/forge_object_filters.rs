//! D-138. See docs/rules-notes/d138-filters.md.
use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const WALKER: &str = "Name:Test Traveler Sage\nManaCost:U\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
    A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ You gain 2 life.\n\
    Oracle:[+1]: You gain 2 life.";
const MONO: &str = "Name:Test Mere Guide\nManaCost:U\nTypes:Creature Fish\nPT:2/2\nOracle:";
const MULTI: &str = "Name:Test River Guide\nManaCost:U G\nTypes:Creature Elf\nPT:2/2\nOracle:";
const HYBRID: &str = "Name:Test Law Guide\nManaCost:WU\nTypes:Creature Bird\nPT:2/2\nOracle:";
const PLAIN: &str =
    "Name:Test Tin Guide\nManaCost:2\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        138,
    );
    for p in [P, Q, R] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.turn(P, Step::PrecombatMain);
    sc
}
fn ping(filter: &str) -> String {
    format!(
        "Name:Test Ripple\nManaCost:U\nTypes:Instant\n\
             A:SP$ DealDamage | ValidTgts$ {filter} | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text."
    )
}

fn targets(s: &Script) -> Vec<Target> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target { target } => Some(*target),
            _ => None,
        })
        .collect()
}

// CR 115.1-2, 120.3c. Only opponents can be chosen as players, but
// any legal planeswalker qualifies, regardless of controller.
#[test]
fn cr_115_1_opponent_or_planeswalker() {
    let spell = ping("Opponent,Planeswalker");
    let mut sc = scene(&[&spell, WALKER, MONO]);
    let a = sc.card(P, Zone::Battlefield, "Test Traveler Sage");
    let b = sc.card(Q, Zone::Battlefield, "Test Traveler Sage");
    sc.counters(a, CounterKind::LOYALTY, 3);
    sc.counters(b, CounterKind::LOYALTY, 3);
    sc.card(R, Zone::Battlefield, "Test Mere Guide");
    sc.cards(P, Zone::Hand, &["Test Ripple", "Test Ripple"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ripple");
    assert_eq!(
        targets(&s),
        [
            Target::Object(a),
            Target::Object(b),
            Target::Player(Q),
            Target::Player(R)
        ]
    );
    s.target_object(a).pay().pass_all();
    assert_eq!(s.st.object(a).counters_of(CounterKind::LOYALTY), 2);
    s.cast("Test Ripple").target_player(R).pay().pass_all();
    assert_eq!(s.st.player(R).life, 39);
}

// CR 105.2, 202.2. Hybrid symbols supply both colors, and colorless
// permanents are neither monocolored nor multicolored.
#[test]
fn cr_105_2_colors_of_one_object() {
    for (test, eligible) in [
        ("MultiColor", vec![1, 2]),
        ("MonoColor", vec![0]),
        ("nonColorless", vec![0, 1, 2]),
        ("Colorless", vec![3]),
        ("MultiColor+White", vec![2]),
    ] {
        let spell = ping(&format!("Creature.{test}"));
        let mut sc = scene(&[&spell, MONO, MULTI, HYBRID, PLAIN]);
        let ids = sc.cards(
            P,
            Zone::Battlefield,
            &[
                "Test Mere Guide",
                "Test River Guide",
                "Test Law Guide",
                "Test Tin Guide",
            ],
        );
        sc.card(P, Zone::Hand, "Test Ripple");
        let mut s = Script::new(sc.build());
        s.cast("Test Ripple");
        let expected: Vec<Target> = eligible
            .into_iter()
            .map(|i| Target::Object(ids[i]))
            .collect();
        assert_eq!(targets(&s), expected, "{test}");
    }
}

// CR 613.1e, 613.4c. A multicolored creature ceases to qualify when
// an earlier layer replaces its colors.
#[test]
fn cr_613_1e_current_colors() {
    let hymn = "Name:Test Gathered Voices\nManaCost:U\nTypes:Enchantment\n\
         S:Mode$ Continuous | Affected$ Creature.MultiColor+YouCtrl | AddPower$ 2 | Description$ Text.\nOracle:Text.";
    let tint = "Name:Test Blue Paint\nManaCost:U\nTypes:Enchantment\n\
         S:Mode$ Continuous | Affected$ Creature | SetColor$ Blue | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[hymn, tint, MULTI]);
    sc.card(P, Zone::Battlefield, "Test Gathered Voices");
    let a = sc.card(P, Zone::Battlefield, "Test River Guide");
    let b = sc.card(Q, Zone::Battlefield, "Test River Guide");
    sc.card(P, Zone::Hand, "Test Blue Paint");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, a).power, Some(4));
    assert_eq!(chars(&s.st, b).power, Some(2));
    s.cast("Test Blue Paint").pay().pass_all();
    assert_eq!(chars(&s.st, a).power, Some(2));
}

// CR 105.2, 202.2. Only the permanent with every color qualifies.
#[test]
fn cr_105_2_all_colors() {
    let spell = ping("Creature.AllColors");
    let guide = MULTI.replace("U G", "W U B R G");
    let mut sc = scene(&[&spell, &guide, HYBRID]);
    let a = sc.card(P, Zone::Battlefield, "Test River Guide");
    sc.card(P, Zone::Battlefield, "Test Law Guide");
    sc.card(P, Zone::Hand, "Test Ripple");
    let mut s = Script::new(sc.build());
    s.cast("Test Ripple");
    assert_eq!(targets(&s), [Target::Object(a)]);
}

// CR 105.2, 202.2, 701.6. The hybrid spell on the stack still has
// both colors, even though the player paid with only blue mana.
#[test]
fn cr_202_2_colored_spells() {
    let counter = "Name:Test Warden's Reply\nManaCost:U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.MultiColor | SpellDescription$ Text.\nOracle:Text.";
    for (name, allowed) in [("Test Mere Guide", false), ("Test Law Guide", true)] {
        let mut sc = scene(&[counter, MONO, HYBRID]);
        sc.cards(P, Zone::Hand, &[name, "Test Warden's Reply"]);
        let mut s = Script::new(sc.build());
        s.cast(name).pay();
        assert_eq!(s.can_cast("Test Warden's Reply"), allowed);
        if allowed {
            let id = s.st.stack.last().unwrap().id;
            s.cast("Test Warden's Reply")
                .target_object(id)
                .pay()
                .pass_all();
            assert!(s.find(P, Zone::Graveyard, name).is_some());
        }
    }
}

// D-2567. A comma list can merge multiple kinds of damageable
// permanent without widening the player or creature choices.
#[test]
fn opponent_or_planeswalker_or_battle() {
    let siege = "Name:Test West Gate\nManaCost:2\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test West Wall\nManaCost:no cost\nColors:red\nTypes:Creature Wall\nPT:0/3\nOracle:Text.";
    let spell = ping("Opponent,Planeswalker,Battle");
    let mut sc = scene(&[&spell, WALKER, siege, MONO]);
    let walker = sc.card(Q, Zone::Battlefield, "Test Traveler Sage");
    let battle = sc.card(P, Zone::Battlefield, "Test West Gate");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    sc.counters(battle, CounterKind::DEFENSE, 4);
    sc.card(R, Zone::Battlefield, "Test Mere Guide");
    sc.card(P, Zone::Hand, "Test Ripple");
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: R });
    s.cast("Test Ripple");
    assert_eq!(
        targets(&s),
        [
            Target::Object(walker),
            Target::Object(battle),
            Target::Player(Q),
            Target::Player(R)
        ]
    );
    s.target_object(battle).pay().pass_all();
    assert_eq!(s.st.object(battle).counters_of(CounterKind::DEFENSE), 3);
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 3);
}

#[test]
fn refuse_unrepresentable_filters() {
    for filter in [
        "Opponent,Player,Planeswalker",
        "Opponent,Card.Self",
        "Opponent,Land.Unknown",
        "Opponent,Land",
        "Opponent,Planeswalker,Battle,Artifact",
        "Creature.MultiColor+MonoColor",
        "Creature.MultiColor+Colorless",
        "Creature.MultiColor+Unknown",
    ] {
        assert!(!forge_test_blockers(&ping(filter)).is_empty(), "{filter}");
    }
}

// CR 611.3a. Each copy has a separate state, and the controller
// benefits only from the untapped one. It stops working as soon as
// its activation cost is paid.
#[test]
fn cr_611_3a_current_source() {
    let banner = "Name:Test Wake Banner\nManaCost:U\nTypes:Artifact\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | IsPresent$ Card.Self+untapped | AddPower$ 1 | Description$ Text.\n\
        A:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[banner, MONO]);
    let a = sc.card(P, Zone::Battlefield, "Test Mere Guide");
    sc.card(P, Zone::Battlefield, "Test Wake Banner");
    let b = sc.card(P, Zone::Battlefield, "Test Wake Banner");
    sc.tapped(b);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, a).power, Some(3));
    s.activate("Test Wake Banner").pay();
    assert_eq!(chars(&s.st, a).power, Some(2));
}

// CR 602.5, 122.1. Another object with the same name and the
// right counters does not enable this copy's activation.
#[test]
fn cr_602_5_counters_on_this() {
    let orb = "Name:Test Charged Orb\nManaCost:U\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T | IsPresent$ Card.Self+counters_GE2_CHARGE | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[orb]);
    let a = sc.card(P, Zone::Battlefield, "Test Charged Orb");
    let b = sc.card(P, Zone::Battlefield, "Test Charged Orb");
    let kind = CounterKind::Named(card_model::CounterName::new("charge").unwrap());
    sc.counters(a, kind, 2);
    sc.counters(b, kind, 1);
    let s = Script::new(sc.build());
    assert!(s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==a)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==b)));
}

// CR 608.2c, 608.2h. Apply the condition after the preceding link.
#[test]
fn cr_608_2c_self_condition_after_addition() {
    let dial = "Name:Test Dial\nManaCost:U\nTypes:Artifact\n\
        A:AB$ PutCounter | Cost$ U | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Glow | SpellDescription$ Text.\n\
        SVar:Glow:DB$ GainLife | ConditionPresent$ Card.Self+counters_GE2_CHARGE | LifeAmount$ 4\nOracle:Text.";
    let mut sc = scene(&[dial]);
    sc.card(P, Zone::Battlefield, "Test Dial");
    let mut s = Script::new(sc.build());
    s.activate("Test Dial").pay().pass_all();
    assert_eq!(s.st.player(P).life, 40);
    s.activate("Test Dial").pay().pass_all();
    assert_eq!(s.st.player(P).life, 44);
}

// CR 602.5. Either this land just entered or its controller must
// have a basic land. An opponent's basic land supplies neither.
#[test]
fn cr_602_5_entry_or_another_permanent() {
    let gate = "Name:Test River Gate\nManaCost:no cost\nTypes:Land\n\
        A:AB$ GainLife | Cost$ T | IsPresent$ Card.Self+ThisTurnEntered,Land.Basic+YouCtrl | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[gate], &[]),
        138,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P, Step::PrecombatMain);
    let old = sc.card(P, Zone::Battlefield, "Test River Gate");
    sc.card(Q, Zone::Battlefield, "Forest");
    sc.card(P, Zone::Hand, "Test River Gate");
    let mut s = Script::new(sc.build());
    let active = |s: &Script, id| {
        s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==id))
    };
    assert!(!active(&s, old));
    s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    let fresh = *s.st.zones.battlefield.last().unwrap();
    assert!(active(&s, fresh) && !active(&s, old));
    let mut sc = scene(&[gate]);
    let old = sc.card(P, Zone::Battlefield, "Test River Gate");
    let s = Script::new(sc.build());
    assert!(active(&s, old));
}

// CR 603.10a. A counter is on the creature when it dies, even though
// the card in the graveyard has none.
#[test]
fn cr_603_10a_condition_on_what_died() {
    let source = "Name:Test Old Signal\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+counters_GE1_P1P1 | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let sweep = "Name:Test Surge\nManaCost:U\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[source, sweep]);
    let marked = sc.card(P, Zone::Battlefield, "Test Old Signal");
    sc.card(P, Zone::Battlefield, "Test Old Signal");
    sc.counters(marked, CounterKind::PlusOne, 1);
    sc.card(P, Zone::Hand, "Test Surge");
    let mut s = Script::new(sc.build());
    s.cast("Test Surge").pay().pass_all().keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
}

// CR 603.4, 608.2h. Check power again at resolution. A source that
// left uses its last power, and a live source uses its current power.
#[test]
fn cr_603_4_check_source_at_resolution() {
    let source = "Name:Test Harbor Signal\nManaCost:U\nTypes:Creature Fish\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | IsPresent$ Card.Self+powerGE2 | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let shrink = "Name:Test Narrow Channel\nManaCost:U\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";
    let pull = "Name:Test Swift Retreat\nManaCost:U\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for (weaken, leave) in [(false, true), (true, false), (true, true)] {
        let mut sc = scene(&[source, shrink, pull]);
        sc.cards(
            P,
            Zone::Hand,
            &[
                "Test Harbor Signal",
                "Test Narrow Channel",
                "Test Swift Retreat",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Harbor Signal").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let id = s.find(P, Zone::Battlefield, "Test Harbor Signal").unwrap();
        if weaken {
            s.cast("Test Narrow Channel")
                .target_object(id)
                .pay()
                .pass_all();
        }
        if leave {
            s.cast("Test Swift Retreat")
                .target_object(id)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(P).life, if weaken { 40 } else { 43 });
    }
}

#[test]
fn refusal_when_a_source_property_is_unavailable() {
    // CR 608.2h. This permanent may have left by the resolution check.
    // Source LKI preserves power but does not include tap status.
    let entered = "Name:Test Bell Gauge\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | IsPresent$ Card.Self+tapped | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let static_pt = "Name:Test Turning Guide\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | IsPresent$ Card.Self+powerGE2 | AddPower$ 1 | Description$ Text.\nOracle:Text.";
    for script in [entered, static_pt] {
        assert!(!forge_test_blockers(script).is_empty());
    }
}

#[test]
fn a_death_trigger_can_copy_its_source_but_not_an_unspecified_object() {
    // CR 111.12. D-229 keeps the source's former copiable values.
    let copy = "Name:Test Twin Signal\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+!token | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
        SVar:Echo:DB$ CopyPermanent | Defined$ Self\nOracle:Text.";
    assert!(forge_test_blockers(copy).is_empty());
    let unknown = copy.replace("Defined$ Self", "Defined$ TriggeredUnknownLKICopy");
    assert!(!forge_test_blockers(&unknown).is_empty());
}
