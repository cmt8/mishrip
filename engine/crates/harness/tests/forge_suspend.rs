//! D-210. Invented Forge scripts. See docs/rules-notes/d210-suspend.md.

use card_model::{ContinuousEffect, CounterKind, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::layers::{chars, controller_of};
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
const GIFT: &str = "Name:Test Seed Fund\nManaCost:no cost\nColors:green\nTypes:Sorcery\nK:Suspend:2:1 G\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const PUP: &str =
    "Name:Test Vigil Pup\nManaCost:3 G\nTypes:Creature Dog\nPT:2/2\nK:Suspend:1:0\nOracle:Text.";
const BLAST: &str = "Name:Test Long Shot\nManaCost:R\nTypes:Instant\nK:Suspend:1:0\n\
    A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Quiet Bell\nManaCost:1\nTypes:Artifact\n\
    R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Players skip their upkeep steps.\nOracle:Players skip their upkeep steps.";
const STOP: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
const FORK: &str = "Name:Test Echo Chamber\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";

fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, PUP, BLAST, SKIP, STOP, BAN, FORK], &[]),
        210,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}
fn advance(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..120 {
        if done(s) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached step");
}

fn to_step(s: &mut Script, player: PlayerId, step: Step) {
    advance(s, |g| {
        g.st.turn.active == player && g.st.turn.step == step && g.kind() == ChoiceKind::Priority
    });
}

fn can_suspend(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Suspend{card,..} if *card==id))
}
fn suspend(s: &mut Script, id: ObjectId) -> ObjectId {
    let name = s.name(id);
    s.pick(
        "suspend",
        |_, o| matches!(o,OptionDesc::Suspend{card,..} if *card==id),
    )
    .pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.who(), P0);
    assert!(s.st.stack.is_empty());
    s.find(P0, Zone::Exile, &name).unwrap()
}
fn choose(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![0]));
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id)
        .counters
        .get(&CounterKind::TIME)
        .copied()
        .unwrap_or_default()
}

#[test]
fn no_printed_cost_two_upkeeps_and_an_independent_cast_trigger() {
    let mut sc = scenario();
    let hand = sc.card(P0, Zone::Hand, "Test Seed Fund");
    let lands = sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(hand)).join(" ");
    assert!(words.contains("Suspend 2—{1}{G}"), "{words}");
    assert!(!s.can_cast("Test Seed Fund"));
    let id = suspend(&mut s, hand);
    assert!(lands.iter().all(|l| s.st.object(*l).tapped));
    assert_eq!(time(&s, id), 2);
    assert_eq!(
        player_view(&s.st, P1).exile[0].counters,
        [(CounterKind::TIME, 2)]
    );
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    for left in [2, 1] {
        to_step(&mut s, P1, Step::Upkeep);
        assert!(s.st.stack.is_empty());
        to_step(&mut s, P0, Step::Upkeep);
        assert_eq!(time(&s, id), left);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(time(&s, id), left - 1);
        assert_eq!(s.st.stack.len(), usize::from(left == 1));
    }
    let trigger = s.st.stack[0].id;
    s.pass_all();
    let mut round = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut round] {
        choose(g, id);
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Zone::Exile);
        assert_eq!(
            g.count(|e| matches!(e,Event::CastWhileResolving{by,free:true,..} if *by==trigger)),
            1
        );
        assert_eq!(g.st.player(P0).life, 40);
        g.pass_all();
        assert_eq!(g.st.player(P0).life, 43);
        assert!(g.find(P0, Zone::Graveyard, "Test Seed Fund").is_some());
    }
    assert_eq!(s.st.state_hash(), round.st.state_hash());
}

#[test]
fn begin_to_cast_counts_timing_and_prohibitions_but_ignores_spell_cost_and_targets() {
    for prohibited in [false, true] {
        let mut sc = scenario();
        if prohibited {
            sc.card(P1, Zone::Battlefield, "Test Lock");
        }
        sc.turn(P0, Step::Upkeep);
        let [gift, blast, pup] = sc.cards(
            P0,
            Zone::Hand,
            &["Test Seed Fund", "Test Long Shot", "Test Vigil Pup"],
        )[..] else {
            unreachable!()
        };
        let mut s = Script::new(sc.build());
        assert!(!can_suspend(&s, gift));
        assert!(!can_suspend(&s, pup));
        assert_eq!(can_suspend(&s, blast), !prohibited);
        to_step(&mut s, P0, Step::PrecombatMain);
        assert!(!can_suspend(&s, gift)); // no mana
        assert!(can_suspend(&s, pup));
        assert!(!s.can_cast("Test Vigil Pup"));
        if !prohibited {
            let id = suspend(&mut s, blast);
            to_step(&mut s, P0, Step::Upkeep);
            s.pass_all().pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(time(&s, id), 0); // still no targets
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn skipped_upkeep_countering_either_trigger_and_declining() {
    for path in 0..4 {
        let mut sc = scenario();
        let id = sc.card(P0, Zone::Exile, "Test Vigil Pup");
        sc.counters(id, CounterKind::TIME, 1);
        sc.card(P0, Zone::Hand, "Test Hush");
        if path == 0 {
            sc.card(P1, Zone::Battlefield, "Test Quiet Bell");
        }
        let mut s = Script::new(sc.build());
        if path == 0 {
            to_step(&mut s, P0, Step::Draw);
            assert_eq!(time(&s, id), 1);
            continue;
        }
        to_step(&mut s, P0, Step::Upkeep);
        if path >= 2 {
            s.pass_all();
        }
        if path == 3 {
            s.pass_all().respond(Response::Pick(vec![]));
        } else {
            let trigger = s.st.stack[0].id;
            s.cast("Test Hush").target_object(trigger).pay().pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(time(&s, id), u32::from(path == 1));
        to_step(&mut s, P1, Step::Upkeep);
        to_step(&mut s, P0, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(path == 1));
    }
}

#[test]
fn cast_creature_gains_haste_until_control_changes_once() {
    let mut sc = scenario();
    let their = sc.card(P1, Zone::Battlefield, "Forest");
    let our = sc.card(P0, Zone::Battlefield, "Forest");
    let pup = sc.card(P0, Zone::Hand, "Test Vigil Pup");
    let mut s = Script::new(sc.build());
    let id = suspend(&mut s, pup);
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all().pass_all();
    choose(&mut s, id);
    let spell = s.st.stack[0].id;
    assert!(chars(&s.st, spell).has(Keyword::Haste));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let creature = g.find(P0, Zone::Battlefield, "Test Vigil Pup").unwrap();
        assert!(chars(&g.st, creature).has(Keyword::Haste));
        advance(g, |s| s.kind() == ChoiceKind::DeclareAttackers);
        assert!(g.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==creature)));
        g.respond(Response::Pick(vec![]));
        to_step(g, P1, Step::Upkeep);
        assert!(chars(&g.st, creature).has(Keyword::Haste));
        execute(
            &mut g.st,
            GameAction::PhaseOut {
                objects: vec![creature],
            },
        );
        execute(
            &mut g.st,
            GameAction::PhaseIn {
                objects: vec![creature],
            },
        );
        assert!(chars(&g.st, creature).has(Keyword::Haste));
        for source in [their, our] {
            let controller = controller_of(&g.st, source);
            let card = g.st.object(source).card;
            execute(
                &mut g.st,
                GameAction::AddContinuous {
                    source,
                    controller,
                    card,
                    affected: vec![creature],
                    effects: vec![ContinuousEffect::GainControl],
                    until_end_of_turn: false,
                },
            );
            g.pass();
            assert_eq!(controller_of(&g.st, creature), controller);
            assert!(!chars(&g.st, creature).has(Keyword::Haste));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn copied_last_counter_trigger_can_cast_the_same_card_only_once() {
    let mut sc = scenario();
    let id = sc.card(P0, Zone::Exile, "Test Vigil Pup");
    sc.counters(id, CounterKind::TIME, 1);
    sc.card(P0, Zone::Battlefield, "Test Echo Chamber");
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Echo Chamber")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, id);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    let creature = s.find(P0, Zone::Battlefield, "Test Vigil Pup").unwrap();
    assert!(chars(&s.st, creature).has(Keyword::Haste));
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
}

#[test]
fn unsupported_shapes_stay_blocked() {
    for k in [
        "Suspend",
        "Suspend:0:G",
        "Suspend:2:no cost",
        "Suspend:X:XMin1 X G",
        "Suspend:1:X",
        "Suspend:3:PayLife<2>",
        "Suspend:1:0\nK:Suspend:3:2",
    ] {
        let text = PUP.replace("Suspend:1:0", k);
        assert!(!forge_test_blockers(&text).is_empty(), "{k}");
    }
    let land = "Name:Test Watchtower\nManaCost:no cost\nTypes:Land\nK:Suspend:1:1\nOracle:Text.";
    assert!(!forge_test_blockers(land).is_empty());
}

#[test]
fn an_ordinary_cast_does_not_gain_haste() {
    let mut sc = scenario();
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    let id = sc.card(P0, Zone::Hand, "Test Vigil Pup");
    let mut s = Script::new(sc.build());
    assert!(can_suspend(&s, id) && s.can_cast("Test Vigil Pup"));
    assert!(player_view(&s.st, P1).decision.is_none());
    s.cast("Test Vigil Pup").pay();
    assert!(!chars(&s.st, s.st.stack[0].id).has(Keyword::Haste));
    s.pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Vigil Pup").unwrap();
    assert!(!chars(&s.st, id).has(Keyword::Haste));
}

#[test]
fn the_last_trigger_rechecks_only_exile_and_chooses_targets_on_cast() {
    let mut sc = scenario();
    let target = sc.card(P1, Zone::Battlefield, "Test Vigil Pup");
    let id = sc.card(P0, Zone::Exile, "Test Long Shot");
    sc.counters(id, CounterKind::TIME, 1);
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    assert_eq!(time(&s, id), 0);
    execute(
        &mut s.st,
        GameAction::PutCounters {
            object: id,
            kind: CounterKind::TIME,
            n: 1,
        },
    );
    s.pass_all();
    choose(&mut s, id);
    s.target_object(target).pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Vigil Pup").is_some());
}

#[test]
fn a_prohibition_also_stops_the_free_cast() {
    let mut sc = scenario();
    sc.card(P1, Zone::Battlefield, "Test Lock");
    let id = sc.card(P0, Zone::Exile, "Test Seed Fund");
    sc.counters(id, CounterKind::TIME, 1);
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(time(&s, id), 0);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

// CR 122.1, 702.62. A card can have counters while outside the
// battlefield. See docs/rules-notes/d277-layer-counters.md.
#[test]
fn time_counters_on_omitted_cards_agree_with_the_full_layer_walk() {
    let vault = "Name:Test Vault Diver\nManaCost:0\nTypes:Artifact\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ Graveyard | AddKeyword$ Unearth:G | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, PUP, vault], &[]),
        277,
    );
    for player in [P0, P1] {
        sc.library(player, "Forest", 8);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.card(P0, Zone::Battlefield, "Test Vault Diver");
    let reached = sc.card(P0, Zone::Graveyard, "Test Vigil Pup");
    let skipped = sc.card(P0, Zone::Exile, "Test Seed Fund");
    sc.counters(skipped, CounterKind::TIME, 2);
    let st = sc.build();
    let view = engine_core::layers::view(&st);
    assert!(view.contains_key(&reached));
    assert!(!view.contains_key(&skipped));
    assert_eq!(chars(&st, skipped).counters, [(CounterKind::TIME, 2)]);
    let restored = harness::load_json(&harness::save_json(&st)).unwrap();
    assert_eq!(chars(&st, skipped), chars(&restored, skipped));
}

const RESET: &str = "Name:Test Dusk Chorus\nManaCost:no cost\nColors:black\nTypes:Sorcery\nK:Suspend:1:B\n\
 A:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Fall | SpellDescription$ Text.\n\
 SVar:Fall:DB$ SacrificeAll | ValidCards$ Creature | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Battlefield | ChangeType$ Card.IsRemembered | SubAbility$ Cleanup\n\
 SVar:Cleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

#[test]
fn cr_400_7j_a_suspended_spell_returns_only_its_original_exile_group() {
    const RAVEN: &str =
        "Name:Test Chorus Raven\nManaCost:2 B\nTypes:Creature Bird\nPT:1/3\nOracle:";
    const BOX: &str = "Name:Test Chorus Box\nManaCost:1\nTypes:Artifact\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RESET, RAVEN, PUP, BOX], &[]),
        1505,
    );
    sc.turn(P0, Step::PrecombatMain);
    let hand = sc.card(P0, Zone::Hand, "Test Dusk Chorus");
    sc.card(P0, Zone::Battlefield, "Swamp");
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
        sc.card(p, Zone::Graveyard, "Test Chorus Raven");
        sc.card(p, Zone::Graveyard, "Test Chorus Box");
        sc.card(p, Zone::Battlefield, "Test Vigil Pup");
    }
    let unrelated = sc.card(P0, Zone::Exile, "Test Chorus Raven");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Dusk Chorus"));
    let saved = suspend(&mut s, hand);
    to_step(&mut s, P1, Step::Upkeep);
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all().pass_all();
    choose(&mut s, saved);
    let mut round = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut round] {
        game.pass_all();
        assert!(game.st.stack.is_empty());
        assert_eq!(game.st.zones.exile, vec![unrelated]);
        for p in [P0, P1] {
            let bird = game
                .find(p, Zone::Battlefield, "Test Chorus Raven")
                .unwrap();
            assert_eq!(game.st.object(bird).owner, p);
            assert!(game.find(p, Zone::Graveyard, "Test Chorus Box").is_some());
            assert!(game.find(p, Zone::Graveyard, "Test Vigil Pup").is_some());
        }
        assert!(game.find(P0, Zone::Graveyard, "Test Dusk Chorus").is_some());
    }
    assert_eq!(s.st.state_hash(), round.st.state_hash());
}

#[test]
fn the_group_return_needs_exactly_the_recorded_exiles() {
    for bad in [
        RESET.replace("RememberChanged$ True | ", ""),
        RESET.replace("ChangeType$ Card.IsRemembered", "ChangeType$ Card"),
        RESET.replace("Origin$ Graveyard", "Origin$ Hand"),
        RESET.replace("ValidCards$ Creature", "ValidCards$ Artifact"),
        RESET.replace("Card.IsRemembered", "Card.IsRemembered | GainControl$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
