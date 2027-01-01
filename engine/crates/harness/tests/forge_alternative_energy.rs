//! D-2416. CR 107.14, 602.2b, 608.2c, 611.2d, 702.151.
use card_model::{
    AbilityDef, AbilityId, Body, CounterKind as K, Effect, Mode, describe::rules_text,
};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Test Spark Hare";
const CUB: &str = "Test Spark Cub";
const WATCH: &str = "Name:Test Spark Hare\nManaCost:2\nTypes:Artifact Creature Equipment Rabbit\nPT:1/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self,Creature.EquippedBy | Execute$ Charge | TriggerDescription$ Text.\n\
 SVar:Charge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 1 | SubAbility$ Boost\n\
 SVar:Boost:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +N | NumDef$ +N\n\
 K:Reconfigure:2:PayEnergy<3>\nSVar:N:Count$YourCountersEnergy\nOracle:Reconfigure — Pay {2} or {E}{E}{E}.";
const BEAR: &str = "Name:Test Spark Cub\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const DROP: &str = "Name:Test Spark Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(energy: u32, mana: usize, attached: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, BEAR, DROP], &[]),
        2416,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let gear = sc.card(A, Battlefield, GEAR);
    let cub = sc.card(A, Battlefield, CUB);
    sc.cards(A, Battlefield, &vec!["Forest"; mana]);
    if energy > 0 {
        sc.st.players[A.index()].counters.insert(K::ENERGY, energy);
    }
    sc.st.players[B.index()].counters.insert(K::ENERGY, 12);
    sc.card(B, Hand, "Test Spark Fall");
    if attached {
        execute(
            &mut sc.st,
            GameAction::Attach {
                aura: gear,
                to: cub,
            },
        );
    }
    (Script::new(sc.build()), gear, cub)
}

fn route(s: &Script, o: &OptionDesc, energy: bool, attach: bool) -> Option<AbilityId> {
    let a = match o {
        OptionDesc::ActivateAbility { ability, .. } if !energy => *ability,
        OptionDesc::EnergyAlternative { ability, .. } if energy => *ability,
        _ => return None,
    };
    matches!(s.st.catalog.ability(a),AbilityDef::Activated{body:Body::Effect(Mode{effect:Effect::Reconfigure{target},..}),..}if target.is_some()==attach).then_some(a)
}
fn energy(s: &Script) -> u32 {
    s.st.player(A).counters_of(K::ENERGY)
}

#[test]
fn each_route_needs_its_own_resources_and_the_same_legal_action() {
    for attached in [false, true] {
        for n in [2, 3] {
            for m in [1, 2] {
                let (s, _, _) = scene(n, m, attached);
                for attach in [true, false] {
                    let regular = s.options().iter().find_map(|o| route(&s, o, false, attach));
                    let other = s.options().iter().find_map(|o| route(&s, o, true, attach));
                    assert_eq!(regular.is_some(), m >= 2 && (attached || attach));
                    assert_eq!(other.is_some(), n >= 3 && (attached || attach));
                    if regular.is_some() && other.is_some() {
                        assert_eq!(regular, other);
                    }
                }
            }
        }
    }
}

#[test]
fn both_payments_survive_the_target_choice_and_only_the_selected_price_is_paid() {
    for alternate in [false, true] {
        let (mut s, gear, cub) = scene(3, 2, false);
        let words = rules_text(s.st.card_def(gear)).join(" ");
        assert_eq!(words.matches("{2} or pay {E}{E}{E}").count(), 2, "{words}");
        s.pick("attach", |s, o| route(s, o, alternate, true).is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.target_object(cub).pay();
        assert_eq!(energy(&s), if alternate { 0 } else { 3 });
        s.pass_all();
        assert_eq!(s.st.object(gear).attached_to, Some(cub));
        s.pick("unattach", |s, o| route(s, o, !alternate, false).is_some())
            .pay()
            .pass_all();
        assert_eq!(s.st.object(gear).attached_to, None);
        assert_eq!(energy(&s), 0);
        assert_eq!(s.st.player(B).counters_of(K::ENERGY), 12);
    }
}

#[test]
fn a_removed_target_never_refunds_energy() {
    let (mut s, gear, cub) = scene(3, 0, false);
    s.pick("attach", |s, o| route(s, o, true, true).is_some())
        .target_object(cub);
    assert_eq!(energy(&s), 0);
    s.pass()
        .cast("Test Spark Fall")
        .target_object(cub)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(gear).attached_to, None);
    assert_eq!(energy(&s), 0);
}

#[test]
fn the_attacker_counts_new_energy_and_later_spending_does_not_resize_the_bonus() {
    let (mut s, gear, cub) = scene(2, 0, true);
    s.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: cub,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(energy(&s), 3);
    assert_eq!(chars(&s.st, cub).power, Some(5));
    for _ in 0..25 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
            k => panic!("unexpected {k:?}"),
        };
    }
    s.pick("unattach", |s, o| route(s, o, true, false).is_some())
        .pass_all();
    assert_eq!(s.st.object(gear).attached_to, None);
    assert_eq!(energy(&s), 0);
    assert_eq!(chars(&s.st, cub).power, Some(5));
}

#[test]
fn prices_must_match_both_printed_choices() {
    for bad in [
        WATCH.replace("PayEnergy<3>", "PayEnergy<4>"),
        WATCH.replace("{2} or", "{1} or"),
        WATCH.replace("PayEnergy<3>", "PayEnergy<X>"),
        WATCH.replace("Reconfigure:2", "Reconfigure:X"),
        WATCH.replace(" or ", " and "),
        WATCH.replace("PayEnergy<3>", "PayEnergy<3>:PayLife<1>"),
        WATCH.replace("PayEnergy<3>", "PayEnergy<4294967295>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
