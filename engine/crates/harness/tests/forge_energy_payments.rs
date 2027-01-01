//! D-1482. Separate the value announced while casting, actual
//! energy available on resolution and the chosen payment.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FISH: &str = "Test Kiln Fish";
const BELL: &str = "Test Copper Bell";
const NAME: &str = "Test Spare Current";
const BASE: &str = "Name:Test Spare Current\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 3 | SubAbility$ Ask\n\
SVar:Ask:DB$ ChooseNumber | Max$ Supply | ListTitle$ payment | SubAbility$ Spend\n\
SVar:Supply:Count$YourCountersEnergy\nSVar:N:Count$ChosenNumber\n";
const HIT: &str =
    "DealDamage | ValidTgts$ Creature,Planeswalker | NumDmg$ N | UnlessCost$ PayEnergy<N>";
const SWEEP: &str = "DestroyAll | ValidCards$ Artifact.cmcLEN,Creature.cmcLEN,Enchantment.cmcLEN | UnlessCost$ PayEnergy<N>";
const DRAIN: &str =
    "Pump | ValidTgts$ Creature | NumAtt$ -N | NumDef$ -N | UnlessCost$ PayEnergy<N>";
const BOOST: &str = "Name:Test Full Kiln\nManaCost:1\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Boost | Description$ Text.\nSVar:Boost:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const BAN: &str = "Name:Test Quiet Kiln\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Kiln Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\n\
T:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Grant | TriggerDescription$ Text.\n\
SVar:Grant:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ P | SubAbility$ Pick\n\
SVar:P:Count$CardPower\nSVar:Pick:DB$ ChooseNumber | Max$ Supply | SubAbility$ Spend\n\
SVar:Supply:Count$YourCountersEnergy\nSVar:N:Count$ChosenNumber\n\
SVar:Spend:DB$ PutCounter | Defined$ Self | UnlessCost$ PayEnergy<N> | UnlessPayer$ You | UnlessSwitched$ True | CounterType$ P1P1 | CounterNum$ N\nOracle:Text.";

fn spell(last: &str) -> String {
    format!("{BASE}SVar:Spend:DB$ {last} | UnlessPayer$ You | UnlessSwitched$ True\nOracle:Text.")
}

fn scene(effect: &str, initial: u32) -> Scenario {
    let cards = [
        effect,
        BOOST,
        BAN,
        "Name:Test Plain Kiln\nManaCost:1\nTypes:Enchantment\nOracle:",
        "Name:Test Kiln Fish\nManaCost:2\nTypes:Creature Fish\nPT:2/5\nOracle:",
        "Name:Test Copper Bell\nManaCost:0\nTypes:Artifact\nOracle:",
        "Name:Test Unbroken Bell\nManaCost:1\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible",
        "Name:Test Stone Sink\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
        "Name:Test Kiln Wanderer\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.",
    ];
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        1482,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Mountain", 10);
    }
    if initial > 0 {
        sc.st.players[A.index()].counters.insert(K::ENERGY, initial);
    }
    sc
}

fn choose(s: &mut Script, max: u32, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::SpendEnergy);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(max + 1)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.respond(Response::Number(n)).pay();
}

#[test]
fn choose_after_the_grant_and_pay_once_even_across_a_reload() {
    let mut sc = scene(&spell(HIT), 1);
    let id = sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Full Kiln");
    let target = sc.card(B, Battlefield, FISH);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("planeswalker")
            && text.contains("any amount of {E}")
            && text.contains("damage"),
        "{text}"
    );
    s.cast(NAME).target_object(target).pay();
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
    s.pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 7);
        choose(g, 7, 4);
        assert_eq!(g.st.player(A).counters_of(K::ENERGY), 3);
        assert_eq!(g.st.player(A).energy_removed_this_turn, 4);
        assert_eq!(g.st.object(target).damage_marked, 4);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn no_energy_grant_if_the_sole_target_leaves_in_response() {
    let mut sc = scene(&spell(&HIT.replace("Creature,Planeswalker", "Creature")), 1);
    sc.card(A, Hand, NAME);
    let target = sc.card(B, Battlefield, FISH);
    sc.card(B, Hand, "Test Stone Sink");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(target)
        .pay()
        .pass()
        .cast("Test Stone Sink")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
    assert!(s.st.stack.is_empty());
}

#[test]
fn zero_damage_makes_no_event_and_positive_payment_removes_loyalty() {
    for n in [0, 2] {
        let mut sc = scene(&spell(HIT), 0);
        sc.card(A, Hand, NAME);
        let pw = sc.card(B, Battlefield, "Test Kiln Wanderer");
        sc.counters(pw, K::LOYALTY, 5);
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(pw).pay().pass_all();
        choose(&mut s, 3, n);
        assert_eq!(s.st.object(pw).counters_of(K::LOYALTY), 5 - n);
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            usize::from(n > 0)
        );
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 3 - n);
    }
}

#[test]
fn sweep_uses_payment_including_zero_and_not_the_announced_x() {
    for (initial, x, n) in [(0, 0, 0), (0, 2, 0), (1, 1, 1), (2, 0, 2)] {
        let sweep = spell(SWEEP)
            .replace("ManaCost:0", "ManaCost:X U")
            .replace("CounterNum$ 3", "CounterNum$ X")
            .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
        let mut sc = scene(&sweep, initial);
        sc.cards(A, Battlefield, &["Island"; 3]);
        sc.card(A, Hand, NAME);
        sc.cards(
            B,
            Battlefield,
            &[BELL, FISH, "Test Unbroken Bell", "Test Plain Kiln"],
        );
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).pay().pass_all();
        if initial + x > 0 {
            choose(&mut s, initial + x, n);
        }
        assert!(s.find(B, Graveyard, BELL).is_some());
        assert_eq!(s.find(B, Graveyard, FISH).is_some(), n >= 2);
        assert_eq!(s.find(B, Graveyard, "Test Plain Kiln").is_some(), n >= 1);
        assert!(s.find(B, Battlefield, "Test Unbroken Bell").is_some());
        assert!(s.find(A, Battlefield, "Island").is_some());
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), initial + x - n);
    }
}

#[test]
fn prevented_grant_still_allows_existing_energy_for_a_temporary_reduction() {
    let mut sc = scene(&spell(DRAIN), 2);
    sc.card(A, Hand, NAME);
    sc.card(B, Battlefield, "Test Quiet Kiln");
    let fish = sc.card(B, Battlefield, FISH);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(fish).pay().pass_all();
    choose(&mut s, 2, 1);
    let c = chars(&s.st, fish);
    assert_eq!((c.power, c.toughness), (Some(1), Some(4)));
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
}

#[test]
fn caster_spends_energy_and_the_spells_controller_decides_on_mana() {
    let price=spell("Pump | UnlessCost$ Mandatory PayEnergy<N> | SubAbility$ Toll")
     .replace("Oracle:","SVar:Toll:DB$ Counter | TargetType$ Spell | TgtZone$ Stack | ValidTgts$ Card | UnlessCost$ N\nOracle:");
    for (n, pay) in [(1, true), (1, false), (0, true), (0, false)] {
        let mut sc = scene(&price, 0);
        sc.turn(B, Step::PrecombatMain);
        sc.card(B, Hand, BELL);
        sc.card(B, Battlefield, "Island");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(BELL).pay();
        let target = s.st.stack[0].id;
        s.pass().cast(NAME).target_object(target).pay().pass_all();
        assert_eq!(s.who(), A);
        choose(&mut s, 3, n);
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
        assert_eq!(s.st.player(A).counters_of(K::ENERGY), 3 - n);
        s.st = load_json(&save_json(&s.st)).unwrap();
        if pay {
            s.pick("accept", |_, o| *o == OptionDesc::Accept)
                .pay()
                .pass_all();
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(
            s.find(B, if pay { Battlefield } else { Graveyard }, BELL)
                .is_some()
        );
    }
}

#[test]
fn upkeep_can_pay_more_than_the_current_grant() {
    let mut sc = scene(GROW, 2);
    sc.turn(B, Step::End);
    let fox = sc.card(A, Battlefield, "Test Kiln Fox");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    choose(&mut s, 4, 3);
    assert_eq!(s.st.object(fox).counters_of(K::PlusOne), 3);
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 1);
}

#[test]
fn the_grant_amount_cap_and_payment_links_are_all_required() {
    for bad in [
        spell(HIT).replace("Max$ Supply", "Max$ N"),
        spell(HIT).replace("UnlessPayer$ You", "UnlessPayer$ Targeted"),
        spell(HIT).replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        spell(HIT).replace("NumDmg$ N", "NumDmg$ 3"),
        spell(SWEEP).replace("Artifact.cmcLEN,", ""),
        spell(DRAIN).replace("NumDef$ -N", "NumDef$ N"),
        GROW.replace("CounterNum$ N", "CounterNum$ P"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
