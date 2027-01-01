//! D-308. See docs/rules-notes/d308-attack-declaration-checks.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const MIST: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Patrol Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const OLD: &str = "Name:Test Worn Fox\nManaCost:0\nTypes:Creature Fox\nPT:-1/2\nOracle:";
const PW: &str = "Name:Test Patrol Keeper\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Rout\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Fading\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Conversion\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RUSH: &str = "Name:Test Reinforce\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_3_3_patrol | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "w_3_3_patrol",
    "Name:Test Patrol Token\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:3/3\nOracle:",
);

const LIVE: &str = "Name:Test Patrol Watch\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ Player.Opponent | CheckSVar$ Ns | SVarCompare$ GE2 | Execute$ Loss | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Loss:DB$ LoseLife | LifeAmount$ 1 | Defined$ TriggeredAttackingPlayer | SubAbility$ Gain\nSVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 2\n\
 SVar:Ns:Count$ValidAll Creature.attackingYouOrYourPWLKI\nOracle:Text.";
const PAST: &str = "Name:Test Patrol Watch\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ Player.Other | ValidAttackers$ Creature | ValidAttackersAmount$ GE2 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | Defined$ TriggeredAttackingPlayer | LifeAmount$ 3 | ConditionPresent$ Creature.attackingYou | ConditionCompare$ EQ0\n\
 Oracle:If none of those creatures attacked you, that player gains 3 life.";
const FIRST: &str = "Name:Test Patrol Watch\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | FirstCombat$ True | Execute$ Ready | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Ready:DB$ UntapAll | ValidCards$ Creature.attacking | SubAbility$ Again\nSVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\nOracle:Text.";
const POWER: &str = "Name:Test Patrol Watch\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | ValidAttackers$ Creature.YouCtrl | CheckSVar$ Total | SVarCompare$ GE6 | NoResolvingCheck$ True | Execute$ Gain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Total:Count$Valid Creature.attacking$CardPower\nSVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever you attack with creatures with total power 6 or greater, you gain 3 life.";

fn setup(watch: &str, owner: PlayerId, n: usize) -> (Scenario, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[watch, MIST, FOX, OLD, PW, KILL, SWEEP, TAKE, PHASE, RUSH],
            &[TOKEN],
        ),
        308,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(owner, Battlefield, "Test Patrol Watch");
    sc.cards(
        A,
        Hand,
        &[
            "Test Retreat",
            "Test Retreat",
            "Test Fading",
            "Test Rout",
            "Test Reinforce",
        ],
    );
    sc.card(C, Hand, "Test Conversion");
    let ids = (0..n)
        .map(|_| sc.card(A, Battlefield, "Test Patrol Fox"))
        .collect();
    (sc, ids)
}
fn walker(sc: &mut Scenario) -> ObjectId {
    let pw = sc.card(B, Battlefield, "Test Patrol Keeper");
    sc.counters(pw, card_model::CounterKind::LOYALTY, 4);
    pw
}
fn attack(s: &mut Script, p: PlayerId) {
    s.pick(
        "attack player",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==p),
    );
}
fn at_walker(s: &mut Script, id: ObjectId) {
    s.pick(
        "attack walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==id),
    );
}
fn resolve_after_reload(s: &mut Script) {
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(restored.st.state_hash(), s.st.state_hash());
    let i = s.events.len();
    s.pass_all();
    restored.pass_all();
    assert_eq!(s.events[i..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

// CR 508.1m, 603.4, 608.2h. A departure preserves the last attack.
// Remaining on the battlefield but leaving combat invalidates it.
#[test]
fn combined_attacks_recheck_both_destinations_and_use_departure_information() {
    for (effect, pass) in [
        ("none", true),
        ("kill", true),
        ("take", false),
        ("phase", false),
        ("walker", false),
        ("all", true),
        ("walker first", false),
    ] {
        let (mut sc, ids) = setup(LIVE, B, 2);
        let pw = walker(&mut sc);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        at_walker(&mut s, pw);
        assert_eq!(s.st.stack.len(), 1);
        match effect {
            "kill" => {
                s.cast("Test Retreat").target_object(ids[1]).pass_all();
            }
            "take" => {
                s.pass()
                    .pass()
                    .cast("Test Conversion")
                    .target_object(ids[0])
                    .pass_all();
            }
            "phase" => {
                s.cast("Test Fading").target_object(ids[0]).pass_all();
            }
            "walker" | "walker first" => {
                s.cast("Test Retreat").target_object(pw).pass_all();
                if effect == "walker first" {
                    s.cast("Test Retreat").target_object(ids[1]).pass_all();
                }
            }
            "all" => {
                s.cast("Test Rout").pass_all().keep_graveyard_order();
            }
            _ => {}
        }
        let view = player_view(&s.st, C);
        let declared = &view.combat.as_ref().unwrap().declared;
        assert_eq!(declared.len(), 2);
        assert_eq!(declared[1].planeswalker, Some(pw));
        assert_eq!(declared[0].left_attacking, effect == "all");
        assert_eq!(declared[1].left_attacking, matches!(effect, "kill" | "all"));
        resolve_after_reload(&mut s);
        assert_eq!(s.st.player(B).life, if pass { 42 } else { 40 }, "{effect}");
        assert_eq!(s.st.player(A).life, if pass { 39 } else { 40 }, "{effect}");
    }
}

// CR 508.3, 508.4. An earlier attacking token and another player's
// attackers cannot supply the threshold. A larger count triggers once.
#[test]
fn the_declaration_excludes_tokens_put_into_combat() {
    for defenders in [[B, C, C], [B, B, B]] {
        let (sc, _) = setup(LIVE, B, 3);
        let mut s = Script::new(sc.build());
        s.cast("Test Reinforce").pass_all();
        s.pick("join", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
        s.pass_all();
        for p in defenders {
            attack(&mut s, p);
        }
        let combat = s.st.combat.as_ref().unwrap();
        assert_eq!(combat.declared.len(), 3);
        assert_eq!(combat.attackers.len(), 4);
        assert_eq!(s.st.stack.len(), usize::from(defenders[1] == B));
    }
}

// CR 608.2i. A direct attack still happened after its creature left,
// but attacking the player's planeswalker never attacked that player.
#[test]
fn a_later_instruction_uses_the_original_declaration() {
    for direct in [false, true] {
        let (mut sc, ids) = setup(PAST, B, 2);
        let pw = walker(&mut sc);
        let mut s = Script::new(sc.build());
        s.pass_all();
        if direct {
            attack(&mut s, B)
        } else {
            at_walker(&mut s, pw)
        }
        attack(&mut s, C);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Retreat").target_object(ids[0]).pass_all();
        resolve_after_reload(&mut s);
        assert_eq!(s.st.player(A).life, if direct { 40 } else { 43 });
    }
}

// CR 500.8, 508.1. One extra combat per first declaration.
#[test]
fn the_second_combat_is_not_the_first() {
    let (sc, _) = setup(FIRST, A, 2);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for expected in [1, 0] {
        attack(&mut s, B);
        attack(&mut s, C);
        assert_eq!(s.st.stack.len(), expected);
        if expected == 0 {
            break;
        }
        resolve_after_reload(&mut s);
        for _ in 0..80 {
            match s.kind() {
                ChoiceKind::DeclareAttackers => break,
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::Priority => s.pass(),
                k => panic!("unexpected {k:?}"),
            };
        }
    }
}

// CR 107.1b, 508.1m. Check signed total power once.
#[test]
fn combined_power_is_measured_at_declaration() {
    for negative in [false, true] {
        let (mut sc, ids) = setup(POWER, A, 2);
        if negative {
            sc.card(A, Battlefield, "Test Worn Fox");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        attack(&mut s, C);
        if negative {
            attack(&mut s, B);
        }
        assert_eq!(s.st.stack.len(), usize::from(!negative));
        if !negative {
            s.cast("Test Retreat")
                .target_object(ids[0])
                .pass_all()
                .pass_all();
            assert_eq!(s.st.player(A).life, 43);
        }
    }
}
// CR 603.5, 608.2d. The choice occurs when resolving the trigger.
#[test]
fn an_explicitly_optional_turn_up_can_be_declined() {
    let phrase = "you may turn a face-down creature you control face up.";
    let watcher = POWER.replace("you gain 3 life.", phrase)
        .replace("TriggerDescription$ Text.", &format!("TriggerDescription$ Whenever you attack with creatures with total power 6 or greater, {phrase}"))
        .replace("DB$ GainLife | LifeAmount$ 3","DB$ SetState | Mode$ TurnFaceUp | Choices$ Creature.faceDown+YouCtrl");
    for turn_up in [false, true] {
        let (mut sc, _) = setup(&watcher, A, 2);
        sc.card(A, Hand, "Test Mist");
        let mut s = Script::new(sc.build());
        s.cast("Test Mist").pay().pass_all().pass_all();
        attack(&mut s, B);
        attack(&mut s, C);
        resolve_after_reload(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        let [OptionDesc::Card { card }] = s.options()[..] else {
            panic!("a single face-down creature")
        };
        s.respond(Response::Pick(if turn_up { vec![0] } else { vec![] }));
        assert_eq!(s.st.object(card).face_down.is_none(), turn_up);
    }
    assert!(!forge_test_blockers(&watcher.replacen("you may turn", "turn", 1)).is_empty());
}

#[test]
fn reject_different_or_incomplete_declaration_conditions() {
    for bad in [
        LIVE.replace("Player.Opponent", "You"),
        LIVE.replace("GE2", "LE2"),
        LIVE.replace("GE2", "GE0"),
        LIVE.replace(
            "Player.Opponent",
            "Player.Opponent | ValidAttackers$ Creature.Flying",
        ),
        PAST.replace("If none", "If any"),
        PAST.replace("EQ0", "GE1"),
        POWER.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        FIRST.replace("FirstCombat$ True", "FirstCombat$ False"),
        FIRST.replace(
            "FirstCombat$ True",
            "FirstCombat$ True | ValidAttackersAmount$ GE2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1683. A declaration requiring this source and another
// legendary creature is checked once for the whole declaration.
const CAPTAIN: &str = "Name:Test Patrol Watch
ManaCost:2 W
Types:Legendary Creature Cat
PT:2/4
T:Mode$ AttackersDeclared | ValidAttackers$ Card.Self | IsPresent$ Creature.attacking+Other+YouCtrl+Legendary | NoResolvingCheck$ True | Execute$ Aid | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Aid:DB$ GainLife | LifeAmount$ 4
Oracle:Text.";

fn allies() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                CAPTAIN,
                SWEEP,
                FOX,
                "Name:Test Captain Moss\nManaCost:2\nTypes:Legendary Creature Fox\nPT:2/3\nOracle:",
                "Name:Test Captain Sky\nManaCost:3\nTypes:Legendary Creature Bird\nPT:3/3\nOracle:",
            ],
            &[],
        ),
        1683,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Hand, "Test Rout");
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Patrol Watch",
            "Test Captain Moss",
            "Test Captain Sky",
            "Test Patrol Fox",
        ],
    );
    sc
}

#[test]
fn one_attack_with_two_legendary_allies_triggers_once_without_recheck() {
    let mut s = Script::new(allies().build());
    let words = card_model::describe::rules_text(
        s.st.card_def(s.find(A, Battlefield, "Test Patrol Watch").unwrap()),
    )
    .join(" ");
    assert!(
        words.contains(
            "Whenever you attack with this creature and at least one other legendary creature"
        ),
        "{words}"
    );
    s.pass_all();
    attack(&mut s, B);
    attack(&mut s, C);
    attack(&mut s, C);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Rout").pass_all().keep_graveyard_order();
    assert!(s.st.zones.battlefield.is_empty());
    resolve_after_reload(&mut s);
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn source_required_and_cannot_count_itself() {
    for declaration in [
        [false, true, true, true],
        [true, false, false, true],
        [true, false, false, false],
    ] {
        let mut s = Script::new(allies().build());
        s.pass_all();
        for send in declaration {
            if send {
                attack(&mut s, B);
            } else {
                s.respond(Response::Pick(vec![]));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty(), "{declaration:?}");
    }
}

#[test]
fn companion_check_cannot_be_a_live_condition_or_bind_a_defender() {
    for bad in [
        CAPTAIN.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        CAPTAIN.replace("attacking+Other+", "attacking+"),
        CAPTAIN.replace("Other+YouCtrl", "Other+OppCtrl"),
        CAPTAIN.replace(
            "LifeAmount$ 4",
            "LifeAmount$ 4 | Defined$ TriggeredDefendingPlayer",
        ),
        CAPTAIN.replace("Card.Self", "Card.Self | ValidAttackersAmount$ GE2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
