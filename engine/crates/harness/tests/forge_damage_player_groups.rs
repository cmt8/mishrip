//! D-1086. Player damage groups and distinct recipients.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const WATCH: &str = "Name:Test Harbor Tally\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ DamageAll | ValidSource$ Pirate.YouCtrl+inZoneBattlefield | ValidTarget$ Opponent | TriggerZones$ Battlefield | Execute$ Mint | TriggerDescription$ Text.\n\
SVar:Mint:DB$ Token | TokenAmount$ X | TokenScript$ test_harbor_gold | TokenOwner$ You\n\
SVar:X:TriggeredPlayersTargets$Amount\nOracle:Whenever one or more Pirates you control deal damage to your opponents, create a Gold token for each opponent dealt damage this way.";
const COIN: &str = "Name:Test Harbor Gold\nManaCost:no cost\nTypes:Artifact\nOracle:";
const DRAW: &str = "Name:Test Harbor Log\nManaCost:3\nTypes:Artifact\n\
T:Mode$ DamageAll | ValidSource$ Creature.Pirate+YouCtrl | ValidTarget$ Opponent | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Trade | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Trade:AB$ Discard | Cost$ Draw<X/You> | Defined$ You | Mode$ TgtChoose | NumCards$ X\n\
SVar:X:TriggeredPlayersTargets$Amount\nOracle:Whenever one or more Pirate creatures you control deal combat damage to one or more of your opponents, you may draw cards equal to the number of opponents dealt damage this way. If you do, discard that many cards.";
const DELAY: &str = "Name:Test Harbor Bid\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | Triggers$ Promise | SpellDescription$ Text.\n\
SVar:Promise:Mode$ DamageAll | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ BecomeMonarch\nOracle:Whenever one or more creatures you control deal combat damage to one or more players this turn, you become the monarch.";
const LOGBOOK: &str = "Name:Test Harbor Clerk\nManaCost:2\nTypes:Creature Wizard\nPT:1/1\n\
T:Mode$ DamageAll | ValidSource$ Creature.Pirate | ValidTarget$ Player.Opponent | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Write | TriggerDescription$ Text.\n\
SVar:Write:DB$ Draw | NumCards$ 1 | Defined$ You | SubAbility$ Pay\n\
SVar:Pay:DB$ LoseLife | LifeAmount$ 1 | Defined$ You\nOracle:Text.";
const RAIDER: &str = "Name:Test Harbor Raider\nManaCost:2\nTypes:Creature Pirate\nPT:3/2\n\
A:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidPlayers$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SAILOR: &str =
    "Name:Test Harbor Sailor\nManaCost:2\nTypes:Creature Wizard\nPT:1/1\nOracle:Text.";
const TWICE: &str = "Name:Test Harbor Twin\nManaCost:2\nTypes:Creature Pirate\nPT:2/2\nK:Double Strike\nOracle:Double strike";
const STRIKE: &str = "Name:Test Harbor Strike\nManaCost:0\nTypes:Kindred Instant Pirate\nA:SP$ DamageAll | ValidPlayers$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Harbor Shield\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ANY: &str = "Name:Test Harbor Beacon\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ DamageAll | ValidTarget$ Opponent | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever one or more of your opponents are dealt noncombat damage, you gain 1 life.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WATCH, DRAW, DELAY, RAIDER, SAILOR, TWICE, STRIKE, SHIELD, ANY, LOGBOOK,
            ],
            &[("test_harbor_gold", COIN)],
        ),
        1086,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B, C] {
        sc.library(player, "Forest", 12);
    }
    sc
}
fn through_damage(s: &mut Script, attacks: &[(ObjectId, PlayerId)]) {
    for _ in 0..26 {
        match s.kind() {
            ChoiceKind::Priority
                if !s.st.stack.is_empty() || s.st.turn.step == Step::PostcombatMain =>
            {
                return;
            }
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => {
                let choices = attacks
                    .iter()
                    .filter_map(|&(attacker, defender)| {
                        s.options()
                            .iter()
                            .position(|o| *o == OptionDesc::Attack { attacker, defender })
                    })
                    .collect();
                s.respond(Response::Pick(choices))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("no combat");
}
fn group(s: &Script, players: &[PlayerId]) {
    assert_eq!(s.st.stack.len(), 1);
    let t = &s.st.stack[0];
    assert_eq!(t.subject, None);
    assert_eq!(t.facts.amount, players.len() as u32);
    assert_eq!(t.facts.player, None);
    for p in [A, B, C] {
        assert_eq!(t.facts.was_dealt_damage(p), players.contains(&p));
    }
}
// D-1863. A subtype restricts sources independently of who controls them.
#[test]
fn cr_603_2c_an_opponents_creatures_hitting_another_opponent_also_qualify() {
    for watcher in [A, B, C] {
        let mut sc = board();
        let book = sc.card(watcher, Battlefield, "Test Harbor Clerk");
        let r = sc.cards(
            A,
            Battlefield,
            &[
                "Test Harbor Raider",
                "Test Harbor Raider",
                "Test Harbor Raider",
            ],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(book)).join(" ");
        assert!(
            text.contains("Pirate creatures deal combat damage") && !text.contains("you control"),
            "{text}"
        );
        through_damage(&mut s, &[(r[0], B), (r[1], B), (r[2], C)]);
        let expected: Vec<_> = [B, C].into_iter().filter(|&p| p != watcher).collect();
        group(&s, &expected);
        let before = s.st.player(watcher).life;
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert_eq!(g.st.player(watcher).life, before - 1);
            assert!(g.find(watcher, Hand, "Forest").is_some());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn neither_noncombat_damage_nor_damage_to_the_controller_nor_other_subtypes_trigger() {
    let mut sc = board();
    sc.card(B, Battlefield, "Test Harbor Clerk");
    sc.card(A, Battlefield, "Test Harbor Raider");
    let r = sc.card(A, Battlefield, "Test Harbor Raider");
    let x = sc.card(A, Battlefield, "Test Harbor Sailor");
    let mut s = Script::new(sc.build());
    s.pick(
        "sacrifice a Pirate",
        |_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source!=r),
    )
    .pass_all();
    assert!(s.st.stack.is_empty());
    through_damage(&mut s, &[(r, B), (x, C)]);
    assert!(s.st.stack.is_empty());
    assert!(s.find(B, Hand, "Forest").is_none());
    for bad in ["Creature.NotAType", "Creature.Pirate+Wizard"] {
        assert!(!forge_test_blockers(&LOGBOOK.replace("Creature.Pirate", bad)).is_empty());
    }
}

#[test]
fn count_players_once_per_batch_not_per_source_or_point() {
    for (third, expected) in [
        ("Test Harbor Raider", vec![B, C]),
        ("Test Harbor Sailor", vec![B]),
    ] {
        let mut sc = board();
        let watch = sc.card(A, Battlefield, "Test Harbor Tally");
        let r = sc.cards(
            A,
            Battlefield,
            &["Test Harbor Raider", "Test Harbor Raider", third],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(watch)).join(" ");
        assert!(
            text.contains("Pirates you control")
                && text.contains("number of opponents dealt damage this way"),
            "{text}"
        );
        through_damage(&mut s, &[(r[0], B), (r[1], B), (r[2], C)]);
        group(&s, &expected);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        group(&restored, &expected);
        let offset = s.events.len();
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(
                g.count(|e| matches!(e, Event::TokenCreated { .. })),
                expected.len()
            );
        }
        assert_eq!(&s.events[offset..], &restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn last_known_pirate_counts_but_a_kindred_spell_self_damage_and_prevention_do_not() {
    let mut sc = board();
    sc.cards(
        A,
        Battlefield,
        &["Test Harbor Tally", "Test Harbor Raider", "Test Harbor Log"],
    );
    sc.cards(A, Hand, &["Test Harbor Shield", "Test Harbor Strike"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Strike").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Harbor Shield").target_player(B).pass_all();
    s.activate("Test Harbor Raider").pass_all();
    group(&s, &[C]);
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
}
#[test]
fn first_strike_and_regular_damage_are_separate_for_the_delayed_ability() {
    let mut sc = board();
    let id = sc.card(A, Battlefield, "Test Harbor Twin");
    sc.card(A, Hand, "Test Harbor Bid");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Bid").pass_all();
    for _ in 0..2 {
        through_damage(&mut s, &[(id, B)]);
        group(&s, &[B]);
        s.pass_all();
        assert_eq!(s.st.monarch, Some(A));
    }
    assert_eq!(s.st.player(B).life, 36);
}
#[test]
fn combat_only_trade_draws_and_discards_the_same_distinct_count() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test Harbor Log");
    let r = sc.cards(
        A,
        Battlefield,
        &[
            "Test Harbor Raider",
            "Test Harbor Raider",
            "Test Harbor Raider",
        ],
    );
    sc.card(A, Hand, "Mountain");
    let mut s = Script::new(sc.build());
    through_damage(&mut s, &[(r[0], B), (r[1], B), (r[2], C)]);
    group(&s, &[B, C]);
    s.pass_all().pick("draw", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 2);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert!(s.st.stack.is_empty());
}
#[test]
fn unrestricted_noncombat_damage_is_one_event_and_does_not_include_combat() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test Harbor Beacon");
    sc.card(A, Hand, "Test Harbor Strike");
    let id = sc.card(A, Battlefield, "Test Harbor Raider");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Strike").pass_all();
    group(&s, &[B, C]);
    s.pass_all();
    through_damage(&mut s, &[(id, B)]);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 39);
}
#[test]
fn unsupported_sources_singular_bindings_and_targets_remain_blocked() {
    for card in [
        WATCH.replace("YouCtrl+inZoneBattlefield", "YouCtrl+inZoneGraveyard"),
        WATCH.replace("Opponent |", "Creature |"),
        WATCH.replace(
            "TriggeredPlayersTargets$Amount",
            "TriggerCount$DamageAmount",
        ),
        WATCH.replace("TokenOwner$ You", "TokenOwner$ TriggeredTarget"),
        WATCH.replace("Opponent |", "Opponent | CombatDamage$ Maybe |"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
