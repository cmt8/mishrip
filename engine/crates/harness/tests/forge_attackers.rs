//! D-128. Declarations, attack history, and qualifications of an attack.
//! Invented cards in Forge's format. See docs/rules-notes/d128-attackers.md.

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const SCOUT: &str = "Name:Test Trail Scout\nManaCost:G\nTypes:Creature Warrior\nPT:2/2\nOracle:";
const BRUTE: &str = "Name:Test Trail Brute\nManaCost:G\nTypes:Creature Ogre\nPT:4/5\nOracle:";
const RAIDER: &str = "Name:Test Raider Sage\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | CheckSVar$ RaidTest | Execute$ TrigGain | TriggerDescription$ Text.\n\
    SVar:TrigGain:DB$ GainLife | LifeAmount$ 3\nSVar:RaidTest:Count$AttackersDeclared\nOracle:Text.";
const COUNT: &str = "Name:Test Attack Map\nManaCost:U\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$AttackersDeclared\nOracle:Text.";
const WATCHER: &str = "Name:Test Trail Walker\nManaCost:2 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
    A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scenario(players: u8, extra: &[&str]) -> Scenario {
    let mut cards = vec![SCOUT, BRUTE, RAIDER, COUNT];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&cards, &[]),
        128,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(P0, Step::BeginningOfCombat);
    sc
}

fn attack(s: &mut Script, defender: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick(
        "attack",
        |_, o| matches!(o, OptionDesc::Attack { defender: d, .. } if *d == defender),
    );
}

fn attack_walker(s: &mut Script, walker: ObjectId) {
    s.pick("attack a planeswalker", |_, o| matches!(o, OptionDesc::AttackPlaneswalker { planeswalker, .. } if *planeswalker == walker));
}

fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected question: {kind:?}"),
        };
    }
    panic!("never got to {step:?}");
}

fn text(s: &Script, name: &str) -> String {
    let cat = &s.st.catalog;
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" ")
}

// CR 508.1k–m, 608.2i (2026-11-06). The creature was declared, then died.
// An entering permanent sees its controller's attack. The opponent didn't
// attack. The record survives save/load and starts afresh on the next turn.
#[test]
fn raid_counts_an_attacker_that_left() {
    let mut sc = scenario(2, &[]);
    let scout = sc.card(P0, Zone::Battlefield, "Test Trail Scout");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Forest"]);
    sc.card(P1, Zone::Battlefield, "Island");
    sc.cards(P0, Zone::Hand, &["Test Doom", "Test Raider Sage"]);
    sc.card(P1, Zone::Hand, "Test Attack Map");
    let mut s = Script::new(sc.build());
    assert!(text(&s, "Test Raider Sage").contains("if you attacked this turn"));
    s.pass_all();
    attack(&mut s, P1);
    s.cast("Test Doom").target_object(scout).pay().pass_all();
    assert!(!s.st.objects.contains_key(&scout));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass().cast("Test Attack Map").pay().pass_all();
        assert_eq!(g.st.player(P1).life, 40);
        until(g, P0, Step::PostcombatMain);
        g.cast("Test Raider Sage").pay().pass_all().pass_all();
        assert_eq!(g.st.player(P0).life, 43);
        assert_eq!(
            player_view(&g.st, P1).players[0].attackers_declared_this_turn,
            1
        );
        until(g, P1, Step::Upkeep);
        assert_eq!(
            player_view(&g.st, P1).players[0].attackers_declared_this_turn,
            0
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 508.1, 608.2i. No attackers declared means no raid trigger.
#[test]
fn raid_is_off_without_an_attack() {
    let mut sc = scenario(2, &[]);
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Raider Sage");
    let mut s = Script::new(sc.build());
    until(&mut s, P0, Step::PostcombatMain);
    s.cast("Test Raider Sage").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(P0).life, 40);
}

fn trail(mode: &str) -> String {
    format!(
        "Name:Test Trail Leader\nManaCost:R\nTypes:Creature Warrior\nPT:2/4\n\
        T:Mode$ Attacks | ValidCard$ Card.Self | {mode} | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 2\nOracle:Text."
    )
}
const WITH_TWO: &str =
    "IsPresent$ Creature.attacking+Other | NoResolvingCheck$ True | PresentCompare$ GE2";
const WITH_POWER: &str = "CheckSVar$ X | SVarCompare$ GE6 | NoResolvingCheck$ True";

// CR 508.3a, 603.4, 608.2i. Qualifying fellow attackers, total power and
// “while” are checked on declaration. An intervening “if” checks again.
#[test]
fn removing_an_attacker_after_declaration() {
    for (condition, expected) in [
        (WITH_TWO.to_string(), 42),
        (
            "IsPresent$ Warrior.attacking+Other | NoResolvingCheck$ True".into(),
            42,
        ),
        (
            "IsPresent$ Creature.YouCtrl+powerGE4 | NoResolvingCheck$ True".into(),
            42,
        ),
        ("IsPresent$ Creature.YouCtrl+powerGE4".into(), 40),
        (WITH_POWER.to_string(), 42),
    ] {
        let mut leader = trail(&condition);
        if condition == WITH_POWER {
            leader.push_str("\nSVar:X:Count$Valid Creature.attacking$CardPower");
        }
        let mut sc = scenario(2, &[&leader]);
        sc.card(P0, Zone::Battlefield, "Test Trail Leader");
        let brute = sc.card(P0, Zone::Battlefield, "Test Trail Brute");
        let scout = sc.card(P0, Zone::Battlefield, "Test Trail Scout");
        sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
        sc.card(P0, Zone::Hand, "Test Doom");
        let mut s = Script::new(sc.build());
        s.pass_all();
        for _ in 0..3 {
            attack(&mut s, P1);
        }
        assert_eq!(s.st.stack.len(), 1, "{condition}");
        let remove = if condition.contains("Warrior") {
            scout
        } else {
            brute
        };
        s.cast("Test Doom")
            .target_object(remove)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(P0).life, expected, "{condition}");
    }
}

// CR 107.1b, 508.1m. Total power includes a creature with negative power.
#[test]
fn negative_power_reduces_the_total() {
    let negative = "Name:Test Weak Link\nManaCost:B\nTypes:Creature Elf\nPT:-1/3\nOracle:";
    for filter in ["Creature.attacking", "Creature.YouCtrl"] {
        let leader = format!(
            "{}\nSVar:X:Count$Valid {filter}$CardPower",
            trail(WITH_POWER)
        );
        let mut sc = scenario(2, &[&leader, negative]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Trail Leader", "Test Trail Brute", "Test Weak Link"],
        );
        let mut s = Script::new(sc.build());
        s.pass_all();
        for _ in 0..3 {
            attack(&mut s, P1);
        }
        assert!(s.st.stack.is_empty(), "{filter}");
    }
}

fn watch(filter: &str) -> String {
    format!(
        "Name:Test Trail Watch\nManaCost:W\nTypes:Enchantment\n\
        T:Mode$ {filter} | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 3\nOracle:Text."
    )
}

// CR 508.1b, 508.3a–e. One attack is at a player, one at their planeswalker,
// one at a different player. Per-creature and once-per-declaration triggers.
#[test]
fn attacking_a_player_a_planeswalker_or_either() {
    for (filter, expected) in [
        ("Attacks | ValidCard$ Creature | Attacked$ You", 1),
        (
            "Attacks | ValidCard$ Creature | Attacked$ You,Planeswalker.YouCtrl",
            2,
        ),
        (
            "Attacks | ValidCard$ Creature | Attacked$ Player.Opponent",
            1,
        ),
        (
            "Attacks | ValidCard$ Creature | Attacked$ Player.Opponent,Planeswalker.OppCtrl",
            1,
        ),
        (
            "AttackersDeclared | AttackingPlayer$ Opponent | AttackedTarget$ You,Planeswalker.YouCtrl",
            1,
        ),
        ("AttackersDeclared | AttackedTarget$ You", 1),
    ] {
        let mut sc = scenario(3, &[WATCHER, &watch(filter)]);
        sc.card(P1, Zone::Battlefield, "Test Trail Watch");
        let pw = sc.card(P1, Zone::Battlefield, "Test Trail Walker");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 3);
        sc.cards(P0, Zone::Battlefield, &["Test Trail Scout"; 3]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, P1);
        attack_walker(&mut s, pw);
        attack(&mut s, P2);
        assert_eq!(
            s.count(|e| matches!(e, Event::Triggered { .. })),
            expected,
            "{filter}"
        );
        assert_eq!(
            player_view(&s.st, P1).players[0].attackers_declared_this_turn,
            3
        );
    }
}

#[test]
fn unfamiliar_attack_parameters_are_blocked() {
    for input in [
        trail("IsPresent$ Creature.attacking+Other | NoResolvingCheck$ False"),
        trail("NoResolvingCheck$ True"),
        trail("IsPresent$ Creature.YouCtrl | NoResolvingCheck$ True").replace(
            "Oracle:Text.",
            "Oracle:Whenever this creature attacks, if you control a creature, you gain 2 life.",
        ),
        watch("Attacks | ValidCard$ Creature | Attacked$ Battle"),
        watch("Attacks | ValidCard$ Creature | Attacked$ Player.Opponent,Planeswalker.YouCtrl"),
        watch("AttackersDeclared | ValidAttackers$ Creature | AttackedTarget$ You"),
        watch("AttackersDeclared | AttackedTarget$ EnchantedPlayer"),
    ] {
        assert!(!forge_test_blockers(&input).is_empty(), "{input}");
    }
}

// CR 508.4 (2026-11-06). A token enters attacking before the declaration.
// Counting all current attackers would turn both checks on incorrectly.
#[test]
fn attacking_without_having_attacked() {
    let rush = "Name:Test Trail Rush\nManaCost:R\nTypes:Instant\n\
        A:SP$ Token | TokenScript$ w_4_4_trail_ogre | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
    let token = "Name:Test Trail Ogre Token\nManaCost:no cost\nColors:white\nTypes:Creature Ogre\nPT:4/4\nOracle:Text.";
    for leader in [
        trail(WITH_TWO),
        format!(
            "{}\nSVar:X:Count$Valid Creature.attacking$CardPower",
            trail(WITH_POWER)
        ),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&leader, rush, SCOUT], &[("w_4_4_trail_ogre", token)]),
            128,
        );
        sc.turn(P0, Step::BeginningOfCombat);
        for p in [P0, P1] {
            sc.library(p, "Forest", 10);
        }
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Mountain", "Test Trail Leader", "Test Trail Scout"],
        );
        sc.card(P0, Zone::Hand, "Test Trail Rush");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail Rush").pay().pass_all();
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
        s.pass_all();
        attack(&mut s, P1);
        attack(&mut s, P1);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 3);
        assert_eq!(
            player_view(&s.st, P0).players[0].attackers_declared_this_turn,
            2
        );
        assert!(s.st.stack.is_empty());
    }
}

// CR 508.1h–m. Attacking is incomplete while the player is still paying a
// cost to attack. History and attack triggers become visible together.
#[test]
fn a_suspended_attack_payment_has_no_declaration_yet() {
    let toll = "Name:Test Trail Toll\nManaCost:W\nTypes:Enchantment\n\
        S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(
        2,
        &[
            toll,
            &watch("Attacks | ValidCard$ Creature | Attacked$ You"),
        ],
    );
    sc.cards(
        P1,
        Zone::Battlefield,
        &["Test Trail Toll", "Test Trail Watch"],
    );
    sc.cards(P0, Zone::Battlefield, &["Test Trail Scout", "Forest"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, P1);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(
        player_view(&s.st, P0).players[0].attackers_declared_this_turn,
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(
            player_view(&g.st, P0).players[0].attackers_declared_this_turn,
            1
        );
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(P1).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 608.2i. The count is usable by the cast-cost calculation and by
// activation restrictions, after combat has ended.
#[test]
fn a_two_creature_threshold_and_cost_reduction() {
    let book = "Name:Test Trail Book\nManaCost:2\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T | LifeAmount$ 2 | CheckSVar$ N | SVarCompare$ GE2 | SpellDescription$ Text.\n\
        SVar:N:Count$AttackersDeclared\nOracle:Text.";
    let reward = "Name:Test Trail Reward\nManaCost:2 G\nTypes:Creature Elf\nPT:3/3\n\
        S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
        SVar:X:Count$AttackersDeclared\nOracle:Text.";
    let mut sc = scenario(2, &[book, reward]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Forest",
            "Test Trail Book",
            "Test Trail Scout",
            "Test Trail Brute",
        ],
    );
    sc.card(P0, Zone::Hand, "Test Trail Reward");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(
        text(&s, "Test Trail Book")
            .contains("if you attacked with two or more creatures this turn")
    );
    assert!(!s.options().iter().any(
        |o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Trail Book")
    ));
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::CastSpell { .. }))
    );
    until(&mut s, P0, Step::BeginningOfCombat);
    s.pass_all();
    attack(&mut s, P1);
    attack(&mut s, P1);
    until(&mut s, P0, Step::PostcombatMain);
    s.activate("Test Trail Book").pass_all();
    s.cast("Test Trail Reward").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Trail Reward").is_some());
    assert_eq!(s.st.player(P0).life, 42);
}

// CR 400.7 / 608.2i. At the declaration action boundary, simulate a later
// combat this turn. Count a distinct creature, not a second attack with it.
#[test]
fn declarations_count_distinct_objects_across_combats() {
    use engine_core::actions::{GameAction, execute, move_object};
    use engine_core::state::AttackInfo;
    use engine_core::zones::LibraryPosition;
    let mut sc = scenario(2, &[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Trail Scout");
    let mut st = sc.build();
    let declare = |attacker| GameAction::DeclareAttackers {
        player: P0,
        attacks: vec![AttackInfo {
            battle: None,
            destination_left: false,
            attacker,
            defender: P1,
            planeswalker: None,
            blocked: false,
            blockers: vec![],
        }],
    };
    execute(&mut st, declare(id));
    execute(&mut st, GameAction::RemoveFromCombat { object: id });
    execute(&mut st, declare(id));
    assert_eq!(
        player_view(&st, P0).players[0].attackers_declared_this_turn,
        1
    );
    let out = move_object(&mut st, id, Zone::Exile, LibraryPosition::Top, None);
    let back = move_object(&mut st, out, Zone::Battlefield, LibraryPosition::Top, None);
    execute(&mut st, declare(back));
    assert_eq!(
        player_view(&st, P0).players[0].attackers_declared_this_turn,
        2
    );
}

// CR 508.3a/b, 508.5. A planeswalker was the only defender.
#[test]
fn an_attack_on_your_planeswalker_does_not_attack_you() {
    for (fired, filter) in [
        (false, "Attacks | ValidCard$ Creature | Attacked$ You"),
        (false, "AttackersDeclared | AttackedTarget$ You"),
        (
            true,
            "Attacks | ValidCard$ Creature | Attacked$ Planeswalker.YouCtrl",
        ),
        (
            true,
            "AttackersDeclared | AttackedTarget$ You,Planeswalker.YouCtrl",
        ),
        (false, "Attacks | ValidCard$ Creature | Attacked$ Player"),
        (
            true,
            "Attacks | ValidCard$ Creature | Attacked$ Planeswalker",
        ),
        (
            true,
            "Attacks | ValidCard$ Creature | Attacked$ Player,Planeswalker",
        ),
    ] {
        let mut sc = scenario(2, &[WATCHER, &watch(filter)]);
        sc.card(P1, Zone::Battlefield, "Test Trail Watch");
        let pw = sc.card(P1, Zone::Battlefield, "Test Trail Walker");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 3);
        sc.card(P0, Zone::Battlefield, "Test Trail Scout");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack_walker(&mut s, pw);
        assert_eq!(!s.st.stack.is_empty(), fired, "{filter}");
    }
}

// CR 508.3d / 603.4. Once, even for two attackers at different defenders.
// The required power can come from a creature that stays home.
#[test]
fn whenever_you_attack_while_you_control_enough_power() {
    let watcher = format!(
        "{}\nSVar:X:Count$Valid Creature.YouCtrl$CardPower",
        watch(
            "AttackersDeclared | AttackingPlayer$ You | NoResolvingCheck$ True | CheckSVar$ X | SVarCompare$ GE8"
        )
    );
    let mut sc = scenario(3, &[&watcher]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Trail Watch", "Test Trail Scout", "Test Trail Scout"],
    );
    let brute = sc.card(P0, Zone::Battlefield, "Test Trail Brute");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Doom");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, P1);
    attack(&mut s, P2);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Doom")
        .target_object(brute)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

// CR 608.2i. An instant cast by the defender can count all players' attackers.
#[test]
fn an_opponent_counts_the_players_attackers() {
    let all = COUNT.replace("Test Attack Map", "Test Global Map").replace(
        "Count$AttackersDeclared",
        "PlayerCountPlayers$AttackersDeclared",
    );
    let mut sc = scenario(2, &[&all]);
    sc.cards(P0, Zone::Battlefield, &["Test Trail Scout"; 2]);
    sc.card(P1, Zone::Battlefield, "Island");
    sc.card(P1, Zone::Hand, "Test Global Map");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, P1);
    attack(&mut s, P1);
    s.pass().cast("Test Global Map").pay().pass_all();
    assert_eq!(s.st.player(P1).life, 42);
}

// CR 113.6m / 400.7. This ability works from the graveyard and needs an
// attack, but doesn't target. Return the same card only once.
#[test]
fn an_untargeted_graveyard_return_after_attacking() {
    let raider = "Name:Test Trail Revenant\nManaCost:B\nTypes:Creature Skeleton\nPT:2/1\n\
        A:AB$ ChangeZone | Cost$ B | Origin$ Graveyard | Destination$ Battlefield | ActivationZone$ Graveyard | CheckSVar$ Raid | SpellDescription$ Text.\n\
        SVar:Raid:Count$AttackersDeclared\nOracle:Text.";
    let mut sc = scenario(2, &[raider]);
    let in_yard = sc.card(P0, Zone::Graveyard, "Test Trail Revenant");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Trail Scout", "Swamp", "Swamp"],
    );
    let mut s = Script::new(sc.build());
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==in_yard))
    );
    s.pass_all();
    attack(&mut s, P1);
    s.activate("Test Trail Revenant")
        .pay()
        .activate("Test Trail Revenant")
        .pay();
    s.pass_all().pass_all();
    assert!(
        s.find(P0, Zone::Battlefield, "Test Trail Revenant")
            .is_some()
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::ZoneChange {old,..} if *old == in_yard)),
        1
    );
}

// CR 608.2i. This is a resolution condition. Having attacked prevents the
// penalty without stopping the trigger itself.
#[test]
fn unless_you_attacked_this_turn() {
    let raid = "Name:Test Trail Debt\nManaCost:B\nTypes:Creature Orc\nPT:4/5\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigLose | TriggerDescription$ Text.\n\
        SVar:TrigLose:DB$ LoseLife | Defined$ You | LifeAmount$ 4 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ0\n\
        SVar:N:Count$AttackersDeclared\nOracle:When this creature enters, you lose 4 life unless you attacked this turn.";
    for attacked in [false, true] {
        let mut sc = scenario(2, &[raid]);
        sc.cards(P0, Zone::Battlefield, &["Test Trail Scout", "Swamp"]);
        sc.card(P0, Zone::Hand, "Test Trail Debt");
        let mut s = Script::new(sc.build());
        if attacked {
            s.pass_all();
            attack(&mut s, P1);
        }
        until(&mut s, P0, Step::PostcombatMain);
        s.cast("Test Trail Debt").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, if attacked { 40 } else { 36 });
    }
}

// CR 508.1m / 608.2i. Only the active player declares attackers. A positive
// count makes an additional player-turn restriction redundant. Layer effects
// see the completed declaration, and a check at end step sees it too.
#[test]
fn a_static_bonus_and_end_step_see_the_same_declaration() {
    let banner = "Name:Test Trail Banner\nManaCost:G\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | Condition$ PlayerTurn | CheckSVar$ N | AddPower$ 1 | Description$ Text.\n\
        T:Mode$ Phase | Phase$ End of Turn | CheckSVar$ N | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 2\nSVar:N:Count$AttackersDeclared\nOracle:Text.";
    let mut sc = scenario(2, &[banner]);
    let scout = sc.card(P0, Zone::Battlefield, "Test Trail Scout");
    sc.card(P0, Zone::Battlefield, "Test Trail Banner");
    let mut s = Script::new(sc.build());
    assert_eq!(engine_core::layers::chars(&s.st, scout).power, Some(2));
    s.pass_all();
    attack(&mut s, P1);
    assert_eq!(engine_core::layers::chars(&s.st, scout).power, Some(3));
    until(&mut s, P0, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
    until(&mut s, P1, Step::Upkeep);
    assert_eq!(engine_core::layers::chars(&s.st, scout).power, Some(2));
}
