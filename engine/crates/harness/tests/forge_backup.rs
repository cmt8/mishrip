//! D-1361. CR 702.165. The printed list, not abilities acquired later.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Guide";
const GUIDE: &str = "Name:Test River Guide\nManaCost:0\nTypes:Creature Scout\nPT:2/3\n\
K:Haste\nK:Backup:2:Share\nSVar:Share:DB$ Animate | Keywords$ Flying | Triggers$ Drink\n\
SVar:Drink:Mode$ Taps | ValidCard$ Card.Self | Execute$ Water | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Water:DB$ GainLife | LifeAmount$ 1 | Defined$ You\nK:Flying\n\
T:Mode$ Taps | ValidCard$ Card.Self | Execute$ Water | TriggerZones$ Battlefield | TriggerDescription$ Text.\nOracle:Text.";
const GULL: &str = "Name:Test Storm Gull\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
K:Backup:1:Train\nSVar:Train:DB$ Pump | KW$ Flying & Vigilance\nK:Flying\nK:Vigilance\nOracle:Text.";
const FADE: &str = "Name:Test River Fog\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";
const BEACON: &str = "Name:Test River Beacon\nManaCost:2\nTypes:Artifact\nOracle:";
const BOAT: &str = "Name:Test River Boat\nManaCost:3\nTypes:Artifact\nOracle:";
const LEARNER: &str = "Name:Test River Pup\nManaCost:1\nTypes:Creature Dog\nPT:1/4\nOracle:";
const GIVE: &str = "Name:Test Last Lesson\nManaCost:0\nTypes:Creature Cleric\nPT:1/1\n\
K:Backup:1:Loan\nSVar:Loan:DB$ Animate | Abilities$ Draw\n\
SVar:Draw:AB$ Draw | Cost$ Sac<1/CARDNAME> | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ Sac<1/CARDNAME> | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dam Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Ripple\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Water Double\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Still Beach\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";

fn scene(guide: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                guide, GULL, LEARNER, GIVE, KILL, TAP, COPY, STOP, FADE, BEACON, BOAT,
            ],
            &[],
        ),
        1361,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let pup = sc.card(A, Battlefield, "Test River Pup");
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Storm Gull",
            "Test Dam Burst",
            "Test Ripple",
            "Test Water Double",
            "Test Last Lesson",
        ],
    );
    (sc, pup)
}
fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn a_departed_source_still_grants_the_later_abilities_to_an_opponents_creature() {
    let (mut sc, _) = scene(GUIDE);
    let other = sc.card(B, Battlefield, "Test River Pup");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Backup 2")
            && text.contains("another creature")
            && text.contains("until end of turn"),
        "{text}"
    );
    s.cast(NAME).pass_all().target_object(other);
    s.cast("Test Dam Burst").target(NAME).pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        assert_eq!(counters(game, other), 2);
        let c = chars(&game.st, other);
        assert!(c.has(Keyword::Flying));
        assert!(!c.has(Keyword::Haste));
        game.cast("Test Ripple")
            .target_object(other)
            .pass_all()
            .pass_all();
        assert_eq!(game.st.player(B).life, 21);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn self_gets_counters_without_a_second_instance_of_its_trigger() {
    let (sc, _) = scene(GUIDE);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target(NAME).pass_all();
    let teacher = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(counters(&s, teacher), 2);
    s.cast("Test Ripple").target_object(teacher).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 21);
}
#[test]
fn counter_prohibition_does_not_stop_a_grant_and_cleanup_ends_it() {
    let (mut sc, pup) = scene(GUIDE);
    sc.card(A, Battlefield, "Test Still Beach");
    let mut s = Script::new(sc.build());
    s.cast("Test Storm Gull")
        .pass_all()
        .target_object(pup)
        .pass_all();
    assert_eq!(counters(&s, pup), 0);
    assert!(chars(&s.st, pup).has(Keyword::Flying));
    assert!(chars(&s.st, pup).has(Keyword::Vigilance));
    for _ in 0..70 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, pup).has(Keyword::Flying));
}
#[test]
fn the_recipient_pays_its_own_sacrifice_cost() {
    let (sc, pup) = scene(GUIDE);
    let mut s = Script::new(sc.build());
    s.cast("Test Last Lesson")
        .pass_all()
        .target_object(pup)
        .pass_all();
    let cards = s.st.zones.hands[A.index()].len();
    s.activate("Test River Pup").pass_all();
    assert!(s.find(A, Graveyard, "Test River Pup").is_some());
    assert!(s.find(A, Battlefield, "Test Last Lesson").is_some());
    assert_eq!(s.st.zones.hands[A.index()].len(), cards + 1);
}
#[test]
fn a_copy_retains_print_order_and_each_backup_grants_a_separate_trigger() {
    let two = GUIDE.replace("K:Backup:2:Share", "K:Backup:1:Share\nK:Backup:2:Share");
    let (mut sc, pup) = scene(&two);
    let model = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Water Double").target_object(model).pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]))
        .target_object(pup)
        .target_object(pup)
        .pass_all()
        .pass_all();
    assert_eq!(counters(&s, pup), 3);
    assert!(!chars(&s.st, pup).has(Keyword::Haste));
    s.cast("Test Ripple").target_object(pup).pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn a_dead_target_does_not_grant_to_the_source_or_the_next_creature() {
    let (sc, pup) = scene(GUIDE);
    let mut s = Script::new(sc.build());
    s.cast("Test Storm Gull").pass_all().target_object(pup);
    s.cast("Test Dam Burst")
        .target_object(pup)
        .pass_all()
        .pass_all();
    let bird = s.find(A, Battlefield, "Test Storm Gull").unwrap();
    assert_eq!(counters(&s, bird), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn refuse_extra_or_missing_printed_abilities_and_changed_durations() {
    for bad in [
        GUIDE.replace("Keywords$ Flying", "Keywords$ Haste & Flying"),
        GUIDE.replace("K:Flying", "K:Vigilance"),
        GUIDE.replacen("Card.Self", "Creature", 1),
        GUIDE.replace("2:Share", "0:Share"),
        GULL.replace("KW$ Flying", "Duration$ Permanent | KW$ Flying"),
        GIVE.replace("K:Backup:1:Loan\n", "")
            .replace("\nOracle:", "\nK:Backup:1:Loan\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn attack(s: &mut Script, pup: ObjectId) {
    for _ in 0..75 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.pick("pup", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: pup,
                    defender: B,
                }
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority if s.st.player(B).life < 20 => return,
            ChoiceKind::Priority => s.pass(),
            _ => return,
        };
    }
    panic!("no combat damage");
}

#[test]
fn a_granted_combat_damage_trigger_uses_its_new_source_and_controller() {
    let hit=GUIDE.replace("Mode$ Taps | ValidCard$ Card.Self","Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player,Battle | CombatDamage$ True")
   .replace("DB$ GainLife | LifeAmount$ 1 | Defined$ You", "DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield")
   .replace("K:Haste", "K:Reach");
    let (mut sc, pup) = scene(&hit);
    let dead = sc.card(A, Graveyard, "Test Last Lesson");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(pup).pass_all();
    attack(&mut s, pup);
    s.target_object(dead).pass_all();
    assert!(s.find(A, Battlefield, "Test Last Lesson").is_some());
    assert_eq!(s.st.player(B).life, 17);
}

#[test]
fn a_granted_static_rule_uses_the_recipient_toughness() {
    let guide = "Name:Test River Guide\nManaCost:0\nTypes:Creature Scout\nPT:3/6\n\
K:Backup:1:Train\nSVar:Train:DB$ Animate | staticAbilities$ Assign\n\
SVar:Assign:Mode$ CombatDamageToughness | ValidCard$ Card.Self | Description$ Text.\n\
S:Mode$ CombatDamageToughness | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
    let (sc, pup) = scene(guide);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(pup).pass_all();
    attack(&mut s, pup);
    assert_eq!(s.st.player(B).life, 15);
}

// D-1362. A granted attack trigger compares against its own source.
const RETURN: &str = "Name:Test River Guide\nManaCost:0\nTypes:Creature Scout\nPT:5/5\n\
K:Backup:1:Show\nSVar:Show:DB$ Animate | Keywords$ Vigilance | Triggers$ Back | sVars$ Hint\n\
SVar:Back:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Raise | TriggerDescription$ Text.\n\
SVar:Raise:DB$ ChangeZone | ValidTgts$ Permanent.nonLand+cmcLEX+YouOwn | Origin$ Graveyard | Destination$ Battlefield\n\
SVar:X:TriggeredAttacker$CardPower\nSVar:Hint:SVar:HasAttackEffect:TRUE\nK:Vigilance\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Raise | TriggerDescription$ Text.\nOracle:Text.";

#[test]
fn backup_limits_the_graveyard_target_by_the_actual_attackers_power() {
    for shrink in [false, true] {
        for kill in [false, true] {
            let (mut sc, pup) = scene(RETURN);
            let beacon = sc.card(A, Graveyard, "Test River Beacon");
            sc.cards(
                A,
                Graveyard,
                &["Forest", "Test Dam Burst", "Test River Boat"],
            );
            sc.card(B, Graveyard, "Test River Beacon");
            sc.card(A, Hand, "Test River Fog");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
            assert!(
                text.contains("nonland permanent card") && text.contains("power"),
                "{text}"
            );
            s.cast(NAME).pass_all().target_object(pup).pass_all();
            attack(&mut s, pup);
            assert_eq!(
                s.options(),
                &[OptionDesc::Target {
                    target: engine_core::stack::Target::Object(beacon)
                }]
            );
            s.target_object(beacon);
            if shrink {
                s.cast("Test River Fog").target_object(pup).pass_all();
            }
            if kill {
                s.cast("Test Dam Burst").target_object(pup).pass_all();
            }
            s.pass_all();
            assert_eq!(
                s.find(A, Battlefield, "Test River Beacon").is_some(),
                !shrink
            );
        }
    }
}

#[test]
fn another_attacker_cannot_supply_the_graveyard_bound() {
    for bad in [
        RETURN.replace("Card.Self", "Creature.Other+YouCtrl"),
        RETURN.replace(
            "TriggeredAttacker$CardPower",
            "TriggeredAttacker$CardToughness",
        ),
        RETURN.replace("nonLand+cmcLEX+YouOwn", "nonLand+cmcLEX+OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
