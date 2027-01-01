//! D-1780. CR 118.12, 608.2b–d, 608.2h. One cost, one branch.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BODY: &str = "Name:Test Rill Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/3\nOracle:";
const GUIDE: &str = "Name:Test Canal Scout
ManaCost:0
Types:Creature Scout
PT:1/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Pick | TriggerDescription$ Text.
SVar:Pick:DB$ Charm | Choices$ Heal,Offer
SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
SVar:Offer:DB$ Scry | ScryNum$ 2 | UnlessPayer$ You | UnlessCost$ Sac<1/Creature.Other> | UnlessSwitched$ True | UnlessResolveSubs$ WhenPaid | SubAbility$ Take | SpellDescription$ Text.
SVar:Take:DB$ Draw
Oracle:Text.";
const TOLL: &str = "Name:Test Canal Toll
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ 1 | UnlessResolveSubs$ WhenPaid | SubAbility$ Study | SpellDescription$ Text.
SVar:Study:DB$ Surveil | Amount$ 1
Oracle:Counter target spell unless its controller pays {1}.";
const FLARE: &str = "Name:Test Ground Flare
ManaCost:0
Types:Creature Elemental
PT:1/1
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:DB$ Sacrifice | UnlessPayer$ You | UnlessCost$ SubCounter<1/P1P1> | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Burn
SVar:Burn:DB$ DamageAll | ValidCards$ Creature.withoutFlying | ValidPlayers$ Player | NumDmg$ X
SVar:X:Count$CardCounters.P1P1
Oracle:Text.";
const GATE:&str = "Name:Test Rill Gate
ManaCost:0
Types:Enchantment
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:DB$ Draw | UnlessPayer$ You | UnlessCost$ tapXType<2/Creature> | UnlessSwitched$ True | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Burn
SVar:Burn:DB$ Sacrifice | SacValid$ Self
Oracle:Text.";
fn start(card: &str, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BODY], &[]),
        1780,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Island", 6);
        sc.card(p, Library, "Forest");
    }
    sc
}
fn decide(g: &mut Script, yes: bool) {
    assert_eq!(g.kind(), ChoiceKind::PayUnlessCost);
    g.pick("payment", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn a_modal_payment_scries_before_drawing_and_survives_reload() {
    for pay in [false, true] {
        let mut sc = start(GUIDE, Step::PrecombatMain);
        let own = sc.card(A, Battlefield, "Test Rill Cat");
        sc.card(B, Battlefield, "Test Rill Cat");
        let guide = sc.card(A, Hand, "Test Canal Scout");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("another creature")
                && text.contains("scry 2")
                && text.contains("draw a card"),
            "{text}"
        );
        s.cast("Test Canal Scout")
            .pass_all()
            .pick("offer", |_, o| *o == OptionDesc::Mode { index: 1 })
            .pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            decide(g, pay);
            if pay {
                assert_eq!(g.options(), &[OptionDesc::Card { card: own }]);
                g.respond(Response::Pick(vec![0]));
                assert_eq!(g.kind(), ChoiceKind::ScryBottom);
                assert!(g.find(A, Hand, "Forest").is_none());
                g.pick(
                    "bottom forest",
                    |g, o| matches!(o,OptionDesc::Card {card} if g.name(*card)=="Forest"),
                );
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.find(A, Hand, "Island").is_some(), pay);
            assert_eq!(g.find(A, Graveyard, "Test Rill Cat").is_some(), pay);
            assert!(g.find(A, Battlefield, "Test Canal Scout").is_some());
            assert!(g.find(B, Battlefield, "Test Rill Cat").is_some());
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn an_impossible_payment_skips_the_entire_reward() {
    let mut sc = start(GUIDE, Step::PrecombatMain);
    sc.card(A, Hand, "Test Canal Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Canal Scout")
        .pass_all()
        .pick("offer", |_, o| *o == OptionDesc::Mode { index: 1 })
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_none());
}
#[test]
fn when_paid_is_independent_of_unless_switched_and_the_payer() {
    for pay in [false, true] {
        for gate in [true, false] {
            let card = if gate {
                TOLL.to_string()
            } else {
                TOLL.replace(" | UnlessResolveSubs$ WhenPaid", "")
            };
            let mut sc = start(&card, Step::PrecombatMain);
            sc.card(A, Battlefield, "Island");
            sc.card(A, Hand, "Test Rill Cat");
            sc.card(B, Hand, "Test Canal Toll");
            let mut s = Script::new(sc.build());
            s.cast("Test Rill Cat")
                .pass()
                .cast("Test Canal Toll")
                .target("Test Rill Cat")
                .pass_all();
            assert_eq!(s.who(), A);
            decide(&mut s, pay);
            s.pay();
            if pay || !gate {
                assert_eq!((s.kind(), s.who()), (ChoiceKind::SurveilGraveyard, B));
                s.respond(Response::Pick(vec![0]));
            }
            assert_eq!(s.find(B, Graveyard, "Forest").is_some(), pay || !gate);
            if pay {
                s.pass_all();
            }
            assert!(
                s.find(
                    A,
                    if pay { Battlefield } else { Graveyard },
                    "Test Rill Cat"
                )
                .is_some()
            );
        }
    }
}
#[test]
fn failure_sacrifices_first_and_uses_last_known_counters_for_damage() {
    for pay in [false, true] {
        let mut sc = start(FLARE, Step::End);
        let source = sc.card(B, Battlefield, "Test Ground Flare");
        sc.counters(source, CounterKind::PlusOne, 2);
        let cat = sc.card(A, Battlefield, "Test Rill Cat");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        decide(&mut s, pay);
        s.pay();
        if pay {
            assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 1);
        } else {
            assert!(s.find(B, Graveyard, "Test Ground Flare").is_some());
        }
        for p in [A, B] {
            assert_eq!(s.st.player(p).life, if pay { 40 } else { 38 });
        }
        assert_eq!(s.st.object(cat).damage_marked, if pay { 0 } else { 2 });
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn a_switched_link_can_have_an_opposite_unpaid_instruction() {
    for pay in [false, true] {
        let mut sc = start(GATE, Step::End);
        sc.card(B, Battlefield, "Test Rill Gate");
        let first = sc.card(B, Battlefield, "Test Rill Cat");
        let second = sc.card(B, Battlefield, "Test Rill Cat");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        decide(&mut s, pay);
        if pay {
            s.respond(Response::Pick(vec![0, 1]));
        }
        assert_eq!(s.st.object(first).tapped, pay);
        assert_eq!(s.st.object(second).tapped, pay);
        assert_eq!(s.find(B, Battlefield, "Test Rill Gate").is_some(), pay);
        assert_eq!(s.find(B, Hand, "Forest").is_some(), pay);
    }
}
#[test]
fn malformed_polarities_and_unhandled_continuations_remain_blocked() {
    for bad in [
        TOLL.replace("WhenPaid", "WhenDeclined"),
        TOLL.replace(" | UnlessCost$ 1", ""),
        TOLL.replace(" | SubAbility$ Study", ""),
        TOLL.replace("Amount$ 1", "Amount$ 1 | SubAbility$ Study"),
        TOLL.replace("Amount$ 1", "Amount$ 1 | UnlessCost$ 1 | UnlessPayer$ You"),
        TOLL.replace("Surveil | Amount$ 1", "Draw | ValidTgts$ Player"),
        GUIDE.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn income_precedes_the_cost_and_one_payment_buys_both_untap_and_combat() {
    const CARD:&str = "Name:Test Racing Eel
ManaCost:2
Types:Creature Fish
PT:1/2
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Charge | TriggerDescription$ Text.
SVar:Charge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 1 | SubAbility$ Ready
SVar:Ready:DB$ UntapAll | ValidCards$ Creature.YouCtrl | UnlessCost$ PayEnergy<1> | UnlessPayer$ You | UnlessSwitched$ True | UnlessResolveSubs$ WhenPaid | SubAbility$ Again
SVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat
Oracle:Text.";
    for pay in [false, true] {
        let mut sc = start(CARD, Step::BeginningOfCombat);
        let runner = sc.card(A, Battlefield, "Test Racing Eel");
        let other = sc.card(A, Battlefield, "Test Rill Cat");
        sc.tapped(other);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: runner,
                defender: B,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 1);
        decide(&mut s, pay);
        s.pay();
        assert_eq!(
            s.st.player(A).counters_of(CounterKind::ENERGY),
            u32::from(!pay)
        );
        for obj in [runner, other] {
            assert_eq!(s.st.object(obj).tapped, !pay);
        }
        for _ in 0..16 {
            if matches!(
                s.st.turn.step,
                Step::BeginningOfCombat | Step::PostcombatMain
            ) {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(
            s.st.turn.step,
            if pay {
                Step::BeginningOfCombat
            } else {
                Step::PostcombatMain
            }
        );
    }
}

#[test]
fn an_unpaid_x_cost_reuses_the_amount_after_the_preceding_counter() {
    const CARD:&str="Name:Test Rill Slug
ManaCost:0
Types:Creature Slug
PT:1/1
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Sleep
SVar:Sleep:DB$ Tap | Defined$ Self | UnlessPayer$ You | UnlessCost$ X | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Burn
SVar:Burn:DB$ DealDamage | NumDmg$ X | Defined$ You
SVar:X:Count$CardCounters.P1P1
Oracle:Text.";
    for pay in [false, true] {
        let mut sc = start(CARD, Step::End);
        let slug = sc.card(B, Battlefield, "Test Rill Slug");
        sc.counters(slug, CounterKind::PlusOne, 1);
        let lands = [
            sc.card(B, Battlefield, "Forest"),
            sc.card(B, Battlefield, "Forest"),
        ];
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        assert_eq!(s.st.object(slug).counters_of(CounterKind::PlusOne), 2);
        s.respond(Response::Pick(vec![usize::from(!pay)])).pay();
        assert_eq!(s.st.object(slug).tapped, !pay);
        assert_eq!(s.st.player(B).life, if pay { 40 } else { 38 });
        for land in lands {
            assert_eq!(s.st.object(land).tapped, pay);
        }
    }
}
