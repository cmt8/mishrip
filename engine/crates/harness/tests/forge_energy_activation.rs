//! D-952. See docs/rules-notes/d952-energy-activation.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Relic Turtle";
const FREE: &str = "Test River Mite";
const TWO: &str = "Test Lake Crab";
const FIVE: &str = "Test River Shark";
const TURTLE: &str = "Name:Test Relic Turtle\nManaCost:3\nTypes:Creature Turtle\nPT:1/4\n\
 T:Mode$ ChangesZone | ValidCard$ Creature.Other+YouCtrl | Origin$ Battlefield | Destination$ Graveyard | Execute$ Learn | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Draw\n\
 A:AB$ ChangeZone | Cost$ PayEnergy<X> Sac<1/Creature> Return<1/CARDNAME> | ValidTgts$ Creature.YouCtrl+cmcEQX | Origin$ Graveyard | Destination$ Battlefield | SorcerySpeed$ True | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const MITE: &str = "Name:Test River Mite\nManaCost:0\nTypes:Creature Mite\nPT:1/1\nOracle:";
const CRAB: &str = "Name:Test Lake Crab\nManaCost:2\nTypes:Creature Crab\nPT:2/2\nOracle:";
const SHARK: &str = "Name:Test River Shark\nManaCost:5\nTypes:Creature Shark\nPT:4/4\nOracle:";
const WELL: &str = "Name:Test Copper Well\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T PayEnergy<1> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const BOOK: &str = "Name:Test Sky Book\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ U T PayEnergy<X> | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FIRE: &str = "Name:Test Snowball\nManaCost:1\nTypes:Artifact\nA:AB$ Destroy | Cost$ U T PayEnergy<X> Sac<1/CARDNAME> | ValidTgts$ Permanent.nonLand+cmcEQX | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const EXILE: &str = "Name:Test Pry\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";

const SHIELD: &str = "Name:Test Cold Curtain\nManaCost:4\nTypes:Enchantment\nS:Mode$ RaiseCost | ValidTarget$ Crab.YouCtrl+inZoneBattlefield | Activator$ Player.Opponent | Type$ Ability | Amount$ 1 | Description$ Text.\nOracle:Protect a target you control.";

fn setup(energy: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[TURTLE, MITE, CRAB, SHARK, WELL, BOOK, FIRE, EXILE, SHIELD],
            &[],
        ),
        952,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    if energy > 0 {
        sc.st.players[A.index()].counters.insert(C::ENERGY, energy);
    }
    sc.st.players[B.index()].counters.insert(C::ENERGY, 10);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn has(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn order(s: &mut Script, first: bool) {
    assert_eq!(s.kind(), ChoiceKind::ReturnSourceFirst);
    s.pick("order", |_, o| {
        *o == if first {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn cr_601_2b_c_h_a_graveyard_target_and_distinct_sacrifice_must_exist_in_advance() {
    for (energy, bodies, grave, legal) in [
        (2, 0, Some(TWO), false),
        (2, 1, None, false),
        (1, 1, Some(TWO), false),
        (2, 1, Some(TWO), true),
        (0, 1, Some(FREE), true),
    ] {
        let mut sc = setup(energy);
        let source = sc.card(A, Battlefield, NAME);
        for _ in 0..bodies {
            sc.card(A, Battlefield, TWO);
        }
        sc.card(B, Graveyard, FREE);
        if let Some(body) = grave {
            sc.card(A, Graveyard, body);
        }
        let s = Script::new(sc.build());
        assert_eq!(has(&s, source), legal, "{energy} {bodies} {grave:?}");
    }
}

#[test]
fn cr_601_2h_pay_the_return_and_sacrifice_in_either_order() {
    for first in [false, true] {
        let mut sc = setup(3);
        let source = sc.card(A, Battlefield, NAME);
        let victim = sc.card(A, Battlefield, FREE);
        sc.card(A, Graveyard, FREE);
        let wanted = sc.card(A, Graveyard, TWO);
        sc.card(A, Graveyard, FIVE);
        sc.card(B, Graveyard, TWO);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Pay X {E}")
                && text.contains("mana value X")
                && text.contains("only as a sorcery"),
            "{text}"
        );
        s.activate(NAME);
        assert_eq!(
            s.options(),
            &[
                OptionDesc::AnnounceX { value: 0 },
                OptionDesc::AnnounceX { value: 2 }
            ]
        );
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
        assert_eq!(hash, s.st.state_hash());
        s.x(2);
        assert_eq!(s.options().len(), 1);
        s.target_object(wanted);
        assert_eq!(s.options(), &[OptionDesc::Card { card: victim }]);
        s.respond(Response::Pick(vec![0]));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            order(g, first);
            assert!(g.find(A, Hand, NAME).is_some());
            assert!(!g.st.still_there(victim));
            assert!(g.find(A, Graveyard, FREE).is_some());
            assert_eq!(g.st.player(A).counters_of(C::ENERGY), 1);
            assert_eq!(g.st.player(B).counters_of(C::ENERGY), 10);
            // The source sees the other creature die only if sacrificed first.
            assert_eq!(g.st.stack.len(), if first { 1 } else { 2 });
            if !first {
                g.pass_all();
            }
            g.pass_all();
            assert!(g.find(A, Battlefield, TWO).is_some());
            assert!(g.find(B, Graveyard, TWO).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_608_2b_losing_the_only_target_does_not_refund_costs() {
    let mut sc = setup(2);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, FREE);
    let wanted = sc.card(A, Graveyard, TWO);
    sc.card(A, Hand, "Test Pry");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .x(2)
        .target_object(wanted)
        .respond(Response::Pick(vec![0]));
    order(&mut s, true);
    s.cast("Test Pry")
        .target_object(wanted)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    assert!(s.find(A, Exile, TWO).is_some());
    assert!(s.find(A, Graveyard, FREE).is_some());
    assert_eq!(s.st.player(A).counters_of(C::ENERGY), 0);
}

#[test]
fn cr_107_14_energy_spent_producing_mana_cannot_fund_the_activation() {
    for n in [0, 1, 3, u32::MAX] {
        let mut sc = setup(n);
        sc.card(A, Battlefield, "Test Copper Well");
        let id = sc.card(A, Battlefield, "Test Sky Book");
        let mut s = Script::new(sc.build());
        assert_eq!(has(&s, id), n > 0);
        if n > 0 {
            s.activate("Test Sky Book");
            assert_eq!(
                s.decision().prim,
                Primitive::PickNumber { min: 0, max: n - 1 }
            );
            s.x((n - 1).min(2)).pay().pass_all();
            assert_eq!(
                s.st.player(A).counters_of(C::ENERGY),
                n - 1 - (n - 1).min(2)
            );
            assert_eq!(s.st.zones.hands[A.index()].len(), (n - 1).min(2) as usize);
        }
    }
}
#[test]
fn cr_602_2b_energy_and_mana_must_cover_the_cheapest_legal_target() {
    for energy in [0, 1, 2, 3, 5, 6] {
        let mut sc = setup(energy);
        sc.card(A, Battlefield, "Test Copper Well");
        let id = sc.card(A, Battlefield, "Test Snowball");
        sc.card(B, Battlefield, TWO);
        let shark = sc.card(B, Battlefield, FIVE);
        let mut s = Script::new(sc.build());
        assert_eq!(has(&s, id), energy >= 2);
        if energy >= 2 {
            s.activate("Test Snowball");
            let values: Vec<_> = [1, 2, 5]
                .into_iter()
                .filter(|&x| x < energy)
                .map(|value| OptionDesc::AnnounceX { value })
                .collect();
            assert_eq!(s.options(), values);
            if energy == 6 {
                s.x(5).target_object(shark).pay().pass_all();
                assert!(s.find(B, Graveyard, FIVE).is_some());
                assert!(s.find(A, Graveyard, "Test Snowball").is_some());
                assert_eq!(s.st.player(A).counters_of(C::ENERGY), 0);
            }
        }
    }
}

#[test]
fn cr_601_2f_exact_target_prices_can_exclude_an_intermediate_value() {
    let mut sc = setup(7);
    sc.card(A, Battlefield, "Test Copper Well");
    sc.card(A, Battlefield, "Test Snowball");
    sc.card(B, Battlefield, "Test Cold Curtain");
    sc.card(B, Battlefield, TWO);
    sc.card(B, Battlefield, FIVE);
    let mut s = Script::new(sc.build());
    s.activate("Test Snowball");
    let values = [1, 4, 5].map(|value| OptionDesc::AnnounceX { value });
    assert_eq!(s.options(), &values);
}

#[test]
fn cr_400_3_a_borrowed_source_returns_to_its_owner_even_at_x_zero() {
    let mut sc = setup(0);
    let source = sc.card(B, Battlefield, NAME);
    sc.st.objects.get_mut(&source).unwrap().controller = A;
    sc.card(A, Battlefield, TWO);
    let target = sc.card(A, Graveyard, FREE);
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .x(0)
        .target_object(target)
        .respond(Response::Pick(vec![0]));
    order(&mut s, true);
    s.pass_all();
    assert!(s.find(B, Hand, NAME).is_some());
    assert!(s.find(A, Battlefield, FREE).is_some());
}

#[test]
fn unsupported_variable_amounts_and_overlapping_source_costs_stay_blocked() {
    for changed in [
        TURTLE.replace("Count$xPaid", "Count$Valid Creature"),
        TURTLE.replace("Sac<1/Creature>", "Sac<1/CARDNAME>"),
        TURTLE.replace("cmcEQX", "cmcLEX"),
        TURTLE.replace("cmcEQX", "cmcEQX | TargetMin$ 0"),
        TURTLE.replace("PayEnergy<X>", "PayEnergy<X> PayEnergy<1>"),
        TURTLE.replace("PayEnergy<X>", "PayEnergy<X> XMin1"),
        FIRE.replace("U T PayEnergy<X>", "X T PayEnergy<X>"),
        BOOK.replace("AB$ Draw", "AB$ Draw | ActivationZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}
