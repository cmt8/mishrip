//! D-2264. Each attack trigger keeps its own grantor. Each
//! subsequent departure uses the controllers at the damage events.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::StackKind,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Basin Wurm";
const WURM:&str="Name:Test Basin Wurm
ManaCost:0
Types:Creature Wurm
PT:2/7
S:Mode$ Continuous | Affected$ Creature.Other | AddTrigger$ Challenge | AddSVar$ Marker | Description$ Text.
SVar:Challenge:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Duel | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Duel:DB$ Fight | Defined$ TriggeredAttackerLKICopy & OriginalHost
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Records | TriggerDescription$ Text.
SVar:Records:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Read
SVar:Read:DB$ Draw | Defined$ Remembered | NumCards$ Damage
SVar:Damage:TriggeredCard$TotalDamageThisTurn Card.RememberedPlayerCtrl
SVar:Marker:TRUE
Oracle:Text.";
const OX: &str = "Name:Test Basin Ox\nManaCost:1\nTypes:Creature Ox\nPT:3/5\nOracle:";
const BOLT: &str = "Name:Test Basin Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Basin Bell\nManaCost:2\nTypes:Artifact\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const THORN: &str = "Name:Test Basin Thorn\nManaCost:2\nTypes:Creature Plant\nPT:2/2\nK:Wither\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Wither";
const COPY: &str = "Name:Test Basin Copy\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/4\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Basin End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Basin Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Basin Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Basin Shield\nManaCost:2\nTypes:Enchantment\nR:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature | Prevent$ True | Description$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WURM, OX, BOLT, BELL, THORN, COPY, KILL, BOUNCE, TAKE, SHIELD,
            ],
            &[],
        ),
        2264,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Basin Bolt",
            "Test Basin End",
            "Test Basin End",
            "Test Basin Lift",
            "Test Basin Loan",
        ],
    );
    sc
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
fn fight_source(s: &Script, attacker: ObjectId) -> ObjectId {
    let trigger = s.st.stack.last().unwrap();
    assert_eq!(trigger.controller, A);
    let StackKind::Ability {
        source,
        ability,
        triggered: true,
        ..
    } = trigger.kind
    else {
        panic!("attack trigger")
    };
    assert_eq!(source, attacker);
    ObjectId(ability.gained_from.unwrap())
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect()
}
#[test]
fn cr_508_3a_the_attacker_chooses_whether_to_fight_and_keeps_attacking() {
    for accept in [true, false] {
        let mut sc = scene(Step::BeginningOfCombat);
        let grantor = sc.card(B, Battlefield, NAME);
        let ox = sc.card(A, Battlefield, "Test Basin Ox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(grantor)).join(" ");
        assert!(
            text.contains("fight")
                && text.contains("each player draws cards")
                && text.contains("sources they controlled"),
            "{text}"
        );
        attack(&mut s, ox);
        assert_eq!(fight_source(&s, ox), grantor);
        s.pass_all();
        assert_eq!(s.who(), A);
        s.pick("may fight", |_, o| {
            matches!(o, OptionDesc::Accept) == accept
        });
        assert_eq!(s.st.object(ox).damage_marked, if accept { 2 } else { 0 });
        assert_eq!(
            s.st.object(grantor).damage_marked,
            if accept { 3 } else { 0 }
        );
        assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].attacker, ox);
        s.cast("Test Basin Lift")
            .target_object(grantor)
            .pass_all()
            .pass_all();
        assert_eq!(draws(&s), vec![A; if accept { 3 } else { 0 }]);
    }
}
#[test]
fn cr_201_5a_two_identical_grantors_and_one_departure_keep_separate_fights() {
    let mut sc = scene(Step::BeginningOfCombat);
    let left = sc.card(B, Battlefield, NAME);
    let right = sc.card(C, Battlefield, NAME);
    let ox = sc.card(A, Battlefield, "Test Basin Ox");
    let mut s = Script::new(sc.build());
    attack(&mut s, ox);
    assert_eq!(s.st.stack.len(), 2);
    let first = fight_source(&s, ox);
    let other = if first == left { right } else { left };
    s.cast("Test Basin End").target_object(first).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(fight_source(s, ox), other);
        s.pass_all()
            .pick("fight", |_, o| matches!(o, OptionDesc::Accept));
        assert_eq!(s.st.object(other).damage_marked, 3);
        assert!(draws(s).is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_121_2c_count_spells_and_permanents_for_the_controller_at_each_hit() {
    let mut sc = scene(Step::PrecombatMain);
    let wurm = sc.card(C, Battlefield, NAME);
    let bell = sc.card(B, Battlefield, "Test Basin Bell");
    let mut s = Script::new(sc.build());
    s.pass()
        .activate("Test Basin Bell")
        .target_object(wurm)
        .pass_all();
    s.cast("Test Basin Loan").target_object(bell).pass_all();
    s.activate("Test Basin Bell").target_object(wurm).pass_all();
    s.cast("Test Basin Bolt").target_object(wurm).pass_all();
    assert_eq!(s.st.object(wurm).damage_marked, 4);
    s.cast("Test Basin End").target_object(wurm).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.pass_all();
        assert_eq!(draws(s), [A, A, A, B]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_120_4_prevented_damage_and_damage_without_marks() {
    for prevent in [true, false] {
        let mut sc = scene(Step::PrecombatMain);
        let wurm = sc.card(A, Battlefield, NAME);
        let thorn = sc.card(B, Battlefield, "Test Basin Thorn");
        if prevent {
            sc.card(C, Battlefield, "Test Basin Shield");
        }
        let mut s = Script::new(sc.build());
        s.pass()
            .activate("Test Basin Thorn")
            .target_object(wurm)
            .pass()
            .pass()
            .cast("Test Basin End")
            .target_object(thorn)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(wurm).damage_marked, 0);
        let n = if prevent { 0 } else { 2 };
        assert_eq!(s.st.object(wurm).counters_of(CounterKind::MinusOne), n);
        s.cast("Test Basin End")
            .target_object(wurm)
            .pass_all()
            .pass_all();
        assert_eq!(draws(&s), vec![B; n as usize]);
    }
}
#[test]
fn cr_608_2h_record_damage_before_a_copy_gains_the_departure_ability() {
    let mut sc = scene(Step::PrecombatMain);
    let copy = sc.card(A, Battlefield, "Test Basin Copy");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Basin Bolt").target_object(copy).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.cast(NAME).pass_all();
        let original = s.find(A, Battlefield, NAME).unwrap();
        s.activate("Test Basin Copy")
            .target_object(original)
            .pass_all();
        s.cast("Test Basin Lift")
            .target_object(copy)
            .pass_all()
            .pass_all();
        assert_eq!(draws(s), [A, A]);
        s.cast("Test Basin End")
            .target_object(original)
            .pass_all()
            .pass_all();
        assert_eq!(draws(s), [A, A]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_514_2_no_carryover_between_turns() {
    let mut sc = scene(Step::PostcombatMain);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Test Basin End");
    let mut s = Script::new(sc.build());
    s.cast("Test Basin Bolt").target_object(id).pass_all();
    for _ in 0..20 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.cast("Test Basin End")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(draws(&s).is_empty());
}
#[test]
fn reject_wrong_grantors_and_damage_scopes() {
    for bad in [
        WURM.replace("Creature.Other", "Creature"),
        WURM.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        WURM.replace(
            "TriggeredAttackerLKICopy & OriginalHost",
            "TriggeredAttackerLKICopy & Self",
        ),
        WURM.replace("Destination$ Any", "Destination$ Graveyard"),
        WURM.replace("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        WURM.replace("Defined$ Remembered", "Defined$ You"),
        WURM.replace("Card.RememberedPlayerCtrl", "Creature.RememberedPlayerCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
