//! D-2263. One attacking creature per attacked player.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Valley Scout";
const WATCH:&str="Name:Test Valley Scout
ManaCost:1
Types:Creature Human Scout
PT:2/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Learn | TriggerDescription$ Text.
SVar:Learn:DB$ Draw
T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.YouCtrl | AttackedTarget$ Player | TriggerZones$ Battlefield | Execute$ Decide | ValidAttackersAmount$ EQ1 | TriggerDescription$ Text.
SVar:Decide:DB$ Charm | ConditionCheckSVar$ Rest | ConditionSVarCompare$ EQ0 | Choices$ Strike,Hide
SVar:Strike:DB$ Pump | Defined$ TriggeredAttackers | KW$ Double Strike | SpellDescription$ Text.
SVar:Hide:DB$ Effect | RememberObjects$ TriggeredAttackers | ExileOnMoved$ Battlefield | StaticAbilities$ Sneak | SpellDescription$ Text.
SVar:Rest:Count$Valid Creature.NotDefinedTriggeredAttackers+attacking TriggeredAttackedTarget
SVar:Sneak:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | Description$ Text.
Oracle:Text.";
const FRIEND: &str = "Name:Test Valley Companion\nManaCost:2\nTypes:Creature Fox\nPT:1/4\nOracle:";
const WALKER: &str = "Name:Test Valley Watch\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AID: &str = "Name:Test Valley Aid\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_valley_scout | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const SOLDIER: &str =
    "Name:Test Valley Guard\nManaCost:no cost\nTypes:Creature Soldier\nPT:1/1\nOracle:";
const CHANGE: &str = "Name:Test Valley Path\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Shift | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Shift:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";
const KILL: &str = "Name:Test Valley End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn attack(destinations: &[Option<PlayerId>], blocker: bool) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[WATCH, FRIEND, WALKER, AID, CHANGE, KILL],
            &[("test_valley_scout", SOLDIER)],
        ),
        2263,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    let mut attackers = vec![sc.card(A, Battlefield, NAME)];
    for _ in 1..destinations.len() {
        attackers.push(sc.card(A, Battlefield, "Test Valley Companion"));
    }
    let walker = sc.card(B, Battlefield, "Test Valley Watch");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    if blocker {
        sc.card(B, Battlefield, "Test Valley Companion");
    }
    sc.cards(
        A,
        Hand,
        &["Test Valley Aid", "Test Valley Path", "Test Valley End"],
    );
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (&attacker, defender) in attackers.iter().zip(destinations) {
        let choice = match *defender {
            Some(defender) => OptionDesc::Attack { attacker, defender },
            None => OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            },
        };
        s.pick("attack", |_, o| *o == choice);
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    (s, attackers)
}
fn double(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).has(Keyword::DoubleStrike)
}
fn reinforce(s: &mut Script, player: PlayerId) {
    s.cast("Test Valley Aid").pass_all().pick(
        "arrives attacking",
        |_, o| matches!(o,OptionDesc::Attack {defender,..} if *defender==player),
    );
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_508_3a_assess_each_player_separately_and_ignore_planeswalkers() {
    for (attacks, eligible) in [
        (vec![None], vec![]),
        (vec![Some(B), Some(B)], vec![]),
        (vec![Some(B), None], vec![0]),
        (vec![Some(B), Some(C)], vec![0, 1]),
        (vec![Some(B), Some(B), Some(C)], vec![2]),
    ] {
        let (mut s, ids) = attack(&attacks, false);
        let text = rules_text(s.st.card_def(ids[0])).join(" ");
        assert!(
            text.contains("attacks a player, if no other creatures are attacking that player")
                && text.contains("double strike")
                && text.contains("can't be blocked"),
            "{text}"
        );
        for _ in &eligible {
            assert_eq!(s.kind(), ChoiceKind::ChooseModes);
            assert_eq!(s.who(), A);
            assert!(player_view(&s.st, B).decision.is_none());
            s.mode(0);
        }
        assert_eq!(s.st.stack.len(), eligible.len());
        for _ in &eligible {
            s.pass_all();
        }
        for (index, &id) in ids.iter().enumerate() {
            assert_eq!(double(&s, id), eligible.contains(&index));
        }
    }
}
#[test]
fn cr_603_4_late_arrivals_recheck_the_original_player_even_after_reselection() {
    for redirect in [false, true] {
        for other in [B, C] {
            let (mut s, ids) = attack(&[Some(B)], false);
            s.mode(0);
            let attacker = ids[0];
            if redirect {
                s.cast("Test Valley Path")
                    .pass_all()
                    .target_object(attacker)
                    .pass_all()
                    .pick("redirect", |_, o| matches!(o, OptionDesc::Accept))
                    .pick("to C", |_, o| {
                        *o == OptionDesc::Attack {
                            attacker,
                            defender: C,
                        }
                    });
            }
            reinforce(&mut s, other);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for s in [&mut s, &mut replay] {
                s.pass_all();
                assert_eq!(double(s, attacker), other != B);
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
}
#[test]
fn cr_113_7a_death_of_the_observer_does_not_redirect_a_mode() {
    let (mut s, ids) = attack(&[None, Some(C)], false);
    s.mode(0)
        .cast("Test Valley End")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert!(!s.st.still_there(ids[0]));
    assert!(double(&s, ids[1]));
}
#[test]
fn cr_509_1b_the_other_mode_prevents_a_legal_block() {
    for mode in [0, 1] {
        let (mut s, ids) = attack(&[Some(B)], true);
        s.mode(mode).pass_all().pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareBlockers, mode == 0);
        assert_eq!(double(&s, ids[0]), mode == 0);
    }
}
#[test]
fn cr_702_4b_two_combat_damage_events_each_draw_then_double_strike_expires() {
    let (mut s, ids) = attack(&[Some(B)], false);
    s.mode(0).pass_all();
    for _ in 0..45 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.count(|ev| matches!(ev, Event::Drew { player: A, .. })), 2);
    assert!(!double(&s, ids[0]));
}
#[test]
fn reject_changed_group_player_and_modal_bindings() {
    for bad in [
        WATCH.replace("ValidAttackersAmount$ EQ1", "ValidAttackersAmount$ GE1"),
        WATCH.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        WATCH.replace("AttackedTarget$ Player", "AttackedTarget$ Opponent"),
        WATCH.replace("ConditionSVarCompare$ EQ0", "ConditionSVarCompare$ GE0"),
        WATCH.replace("attacking TriggeredAttackedTarget", "attacking"),
        WATCH.replace("Defined$ TriggeredAttackers", "Defined$ Self"),
        WATCH.replace("ExileOnMoved$ Battlefield", "ExileOnMoved$ Graveyard"),
        WATCH.replace(
            "ValidAttacker$ Card.IsRemembered",
            "ValidAttacker$ Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
