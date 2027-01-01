//! Paying mana and removing counters must be possible together to cast the card from the
//! graveyard.

use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, decision::PriceRoute,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Spring Boar";
const BOAR:&str="Name:Test Spring Boar
ManaCost:1
Types:Creature Boar
PT:1/4
T:Mode$ DamageDealtOnce | CombatDamage$ True | PlayerTurn$ True | TriggerZones$ Battlefield | ValidSource$ Creature.YouCtrl | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ TriggeredSourceLKICopy | CounterType$ P1P1 | CounterNum$ N
SVar:N:TriggerCount$DamageAmount
S:Mode$ Continuous | Affected$ Card.Self | MayPlay$ True | AffectedZone$ Graveyard | EffectZone$ Graveyard | RaiseCost$ RemoveAnyCounter<3/Any/Creature> | Description$ Text.
Oracle:Text.";
const CAT: &str = "Name:Test Spring Cat\nManaCost:0\nTypes:Creature Cat\nPT:4/4\nOracle:";
const CUB: &str = "Name:Test Spring Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/5\nOracle:";
const GATE: &str = "Name:Test Spring Gate\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Spring Fog\nManaCost:1\nTypes:Enchantment\nR:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Spring Sale\nManaCost:3\nTypes:Enchantment\nS:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+cmcLEX | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.\nSVar:X:Count$CardCounters.TIME\nOracle:Text.";
const ALTAR: &str = "Name:Test Spring Altar\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOAR, CAT, CUB, GATE, STOP, FREE, ALTAR], &[]),
        1026,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn own(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastRemovingCounters{card,..} if *card==id))
}
fn grant(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::GraveyardPlay{card,..} if *card==id))
}
#[test]
fn one_graveyard_permission_never_consumes_the_other() {
    for own_cost in [true, false] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Test Spring Gate", "Forest"]);
        let first = sc.card(A, Graveyard, NAME);
        let other = sc.card(A, Graveyard, "Test Spring Cub");
        let cat = sc.card(A, Battlefield, "Test Spring Cat");
        let cub = sc.card(A, Battlefield, "Test Spring Cub");
        sc.counters(cat, C::PlusOne, 2);
        sc.counters(cub, C::STUN, 2);
        let mut s = Script::new(sc.build());
        assert!(own(&s, first) && grant(&s, first));
        let text = rules_text(s.st.card_def(first)).join(" ");
        assert!(
            text.contains("by removing three counters from among creatures you control"),
            "{text}"
        );
        if own_cost {
            s.pick(
                "counter permission",
                |_, o| matches!(o,OptionDesc::CastRemovingCounters{card,..} if *card==first),
            )
            .pay();
            assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.respond(Response::Allocate(vec![1, 2]));
        } else {
            s.pick(
                "ordinary allowance",
                |_, o| matches!(o,OptionDesc::GraveyardPlay{card,..} if *card==first),
            )
            .pay();
        }
        s.pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
        assert_eq!(
            s.st.object(cat).counters_of(C::PlusOne),
            if own_cost { 1 } else { 2 }
        );
        assert_eq!(
            s.st.object(cub).counters_of(C::STUN),
            if own_cost { 0 } else { 2 }
        );
        assert_eq!(grant(&s, other), own_cost);
    }
}
#[test]
fn mana_and_removable_counters_need_a_joint_payment() {
    for extra in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, NAME);
        let cat = sc.card(A, Battlefield, "Test Spring Cat");
        sc.counters(cat, C::CHARGE, 3);
        sc.card(A, Battlefield, "Test Spring Altar");
        if extra {
            sc.card(A, Battlefield, "Test Spring Cub");
        }
        let s = Script::new(sc.build());
        assert_eq!(own(&s, id), extra);
    }
}
#[test]
fn other_players_counters_and_counters_prohibited_from_removal_do_not_count() {
    let mut sc = scene();
    let id = sc.card(A, Graveyard, NAME);
    let cat = sc.card(A, Battlefield, "Test Spring Cat");
    let cub = sc.card(B, Battlefield, "Test Spring Cub");
    sc.counters(cat, C::STUN, 3);
    sc.counters(cub, C::CHARGE, 3);
    sc.card(B, Battlefield, "Test Spring Fog");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(!own(&s, id));
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn a_free_price_still_requires_counters_and_normal_timing() {
    for (step, n, available) in [
        (Step::PrecombatMain, 3, true),
        (Step::Upkeep, 3, false),
        (Step::PrecombatMain, 2, false),
    ] {
        let mut sc = scene();
        sc.turn(A, step);
        let id = sc.card(A, Graveyard, NAME);
        let cat = sc.card(A, Battlefield, "Test Spring Cat");
        sc.counters(cat, C::PlusOne, n);
        let shop = sc.card(A, Battlefield, "Test Spring Sale");
        sc.counters(shop, C::TIME, 2);
        let mut s = Script::new(sc.build());
        assert!(!own(&s, id));
        let free = |o: &OptionDesc| matches!(o,OptionDesc::LimitedCast{card,route:PriceRoute::RemoveCounters{..},..} if *card==id);
        assert_eq!(s.has(|_, o| free(o)), available);
        if available {
            s.pick("zero mana and three counters", |_, o| free(o))
                .pass_all();
            assert_eq!(s.st.object(cat).counters_of(C::PlusOne), 0);
            assert!(s.find(A, Battlefield, NAME).is_some());
        }
    }
}
#[test]
fn the_single_dealer_gets_the_total_across_one_or_many_blockers() {
    for (n, lethal) in [(1, false), (2, false), (1, true)] {
        let mut sc = scene();
        sc.turn(A, Step::BeginningOfCombat);
        let cat = sc.card(A, Battlefield, "Test Spring Cat");
        sc.card(A, Battlefield, NAME);
        let blockers: Vec<_> = (0..n)
            .map(|_| {
                sc.card(
                    B,
                    Battlefield,
                    if lethal {
                        "Test Spring Cat"
                    } else {
                        "Test Spring Cub"
                    },
                )
            })
            .collect();
        let mut s = Script::new(sc.build());
        s.pass_all().pick(
            "cat attacks",
            |_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==cat),
        );
        for _ in 0..50 {
            if !s.st.stack.is_empty() {
                break;
            }
            match s.kind() {
                ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
                ChoiceKind::DeclareBlockers => {
                    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
                }
                ChoiceKind::AssignCombatDamage => s.respond(Response::Allocate(vec![2, 2])),
                ChoiceKind::Priority => s.pass(),
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        if lethal {
            let corpse = s
                .find(A, Graveyard, "Test Spring Cat")
                .expect("combat death");
            assert!(s.st.object(corpse).counters.is_empty());
            assert!(
                s.st.object(s.find(A, Battlefield, NAME).unwrap())
                    .counters
                    .is_empty()
            );
            continue;
        }
        assert_eq!(s.st.object(cat).counters_of(C::PlusOne), 4);
        assert!(
            blockers
                .iter()
                .all(|&id| s.st.object(id).counters.is_empty())
        );
    }
}
#[test]
fn reject_ambiguous_dealers_sources_and_competing_zone_permissions() {
    for bad in [
        BOAR.replace("DamageDealtOnce", "DamageDoneOnce"),
        BOAR.replace("TriggeredSourceLKICopy", "TriggeredTarget"),
        BOAR.replace("3/Any/Creature", "3/Any/CARDNAME"),
        BOAR.replace("3/Any/Creature", "0/Any/Creature"),
        BOAR.replace("EffectZone$ Graveyard", "EffectZone$ Battlefield"),
        BOAR.replace("Graveyard", "Exile"),
        BOAR.replace(
            "RaiseCost$ RemoveAnyCounter",
            "RaiseCost$ 1 RemoveAnyCounter",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
