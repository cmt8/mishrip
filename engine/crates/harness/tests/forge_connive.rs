//! D-162. Invented scripts and games. See docs/rules-notes/d162-connive.md.

use card_model::{CounterKind, describe::rules_text};
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, seat_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SPY: &str = "Name:Test Sneak\nManaCost:0\nTypes:Creature Human Rogue\nPT:2/2\nOracle:Text.";
const REMOVE: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Hideout\nManaCost:1\nTypes:Enchantment\n\
    T:Mode$ Connives | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
    SVar:Mark:DB$ PutCounter | CounterType$ P1P1\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:2\nTypes:Artifact Equipment\n\
    T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | Execute$ Mark | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Mark:DB$ Connive | Defined$ TriggeredSourceLKICopy | ConniveNum$ X\n\
    SVar:X:TriggerCount$DamageAmount\nOracle:The attacker connives for its damage to that player.";

fn spell(body: &str) -> String {
    format!(
        "Name:Test Ruse\nManaCost:0\nTypes:Sorcery\nA:SP$ Connive {body} | SpellDescription$ Text.\nOracle:Text."
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut cards = cards.to_vec();
    cards.extend([SPY, REMOVE, WATCH]);
    Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&cards, &[]),
        162,
    )
}

fn plus(s: &Script, object: ObjectId) -> u32 {
    s.st.object(object).counters_of(CounterKind::PlusOne)
}

fn actions(s: &Script) -> Vec<(PlayerId, ObjectId, u32)> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Connived {
                player,
                object,
                count,
            } => Some((*player, *object, *count)),
            _ => None,
        })
        .collect()
}

// CR 701.50d. N draws and one private choice from the entire hand,
// then one counter placement. Only the creature's controller acts.
#[test]
fn connive_three_is_one_action_and_one_counter_placement() {
    let double = "Name:Test Echo\nManaCost:1\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\n\
        SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let mut sc = scenario(&[double, &spell("| ConniveNum$ 3 | ValidTgts$ Creature")]);
    let spy = sc.card(P1, Zone::Battlefield, "Test Sneak");
    let hideout = sc.card(P1, Zone::Battlefield, "Test Hideout");
    sc.card(P0, Zone::Battlefield, "Test Hideout");
    sc.card(P1, Zone::Battlefield, "Test Echo");
    sc.card(P1, Zone::Hand, "Test Sneak");
    sc.cards(P1, Zone::Library, &["Test Vanish", "Forest", "Forest"]);
    let spell_id = sc.card(P0, Zone::Hand, "Test Ruse");
    let start = sc.build();
    assert!(
        rules_text(start.card_def(spell_id))
            .join(" ")
            .contains("Target creature connives 3")
    );
    let mut s = Script::new(start.clone());
    s.cast("Test Ruse").target_object(spy).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.who(), P1);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    assert_eq!(s.options().len(), 4);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: P1, .. })), 3);
    assert!(actions(&s).is_empty());
    assert_eq!(plus(&s, spy), 0);
    for seat in [Seat::Player(P0), Seat::Spectator] {
        let shown = seat_view(&s.st, seat);
        assert!(shown.decision.is_none());
        assert_eq!(shown.waiting, Some((P1, ChoiceKind::Discard)));
        let told = EventView::new(&start, seat).redact(&s.events);
        assert!(!told.iter().any(|e| matches!(e, Event::Identified{object,..} if s.st.zones.hands[P1.index()].contains(object))));
    }
    let view = player_view(&s.st, P1);
    let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let mut random = ai::RandomAgent::new(1);
    for result in [
        agent.decide(&view, s.decision()),
        random.decide(&view, s.decision()),
    ] {
        s.decision().validate(&result).unwrap();
    }
    let before = s.st.state_hash();
    for invalid in [vec![0, 1], vec![0, 0, 1], vec![0, 1, 4], vec![0, 1, 2, 3]] {
        assert!(step(&mut s.st, Response::Pick(invalid)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let response = Response::Pick(vec![0, 1, 3]);
    let next = step(&mut loaded, response.clone()).unwrap();
    s.respond(response);
    assert_eq!(next.next, s.next);
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    assert_eq!(s.who(), P1);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
    let order = Response::Order(vec![2, 0, 1]);
    let next = step(&mut loaded, order.clone()).unwrap();
    s.respond(order);
    assert_eq!(s.next, next.next);
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    assert!(s.find(P1, Zone::Hand, "Forest").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player: P1, .. })),
        3
    );
    assert_eq!(plus(&s, spy), 4);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 1);
    assert_eq!(actions(&s), vec![(P1, spy, 3)]);
    let last_discard = s
        .events
        .iter()
        .rposition(|e| matches!(e, Event::Discarded { .. }))
        .unwrap();
    let placement = s
        .events
        .iter()
        .position(|e| matches!(e, Event::CountersPut { .. }))
        .unwrap();
    let completed = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Connived { .. }))
        .unwrap();
    let triggered = s
        .events
        .iter()
        .position(|e| matches!(e,Event::Triggered{source,..} if *source==hideout))
        .unwrap();
    assert!(last_discard < placement && placement < completed && completed < triggered);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(plus(&s, hideout), 1);
}

// CR 701.9c, 614. The discard still happened when a replacement
// redirected it. A secret shuffle gives no nonland information.
#[test]
fn only_known_nonlands_count_after_discard_replacements() {
    for (destination, zone, n) in [
        ("Exile", Zone::Exile, 1),
        ("Library | Shuffle$ True", Zone::Library, 0),
        ("Library | Shuffle$ True | Reveal$ True", Zone::Library, 1),
    ] {
        let oracle = if destination.contains("Reveal") {
            "Reveal this card before shuffling it."
        } else {
            "Text."
        };
        let card = format!(
            "Name:Test Return\nManaCost:1\nTypes:Artifact\n\
            R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\n\
            SVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ {destination}\nOracle:{oracle}"
        );
        let mut sc = scenario(&[&card, &spell("| ValidTgts$ Creature")]);
        let spy = sc.card(P0, Zone::Battlefield, "Test Sneak");
        sc.card(P0, Zone::Hand, "Test Ruse");
        sc.card(P0, Zone::Library, "Test Return");
        let mut s = Script::new(sc.build());
        s.cast("Test Ruse").target_object(spy).pass_all();
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
        assert!(s.find(P0, zone, "Test Return").is_some());
        assert_eq!(plus(&s, spy), n, "{destination}");
        assert_eq!(actions(&s), vec![(P0, spy, 1)]);
    }
}

#[test]
fn zero_skips_but_failed_draw_and_discard_still_complete() {
    for n in [0, 1] {
        let card = format!(
            "Name:Test Locksmith\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
            A:AB$ Connive | Cost$ T | ConniveNum$ {n} | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scenario(&[&card]);
        let spy = sc.card(P0, Zone::Battlefield, "Test Locksmith");
        sc.card(P0, Zone::Battlefield, "Test Hideout");
        let mut s = Script::new(sc.build());
        s.activate("Test Locksmith").pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. })),
            n
        );
        assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 0);
        assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), n);
        assert_eq!(actions(&s), vec![(P0, spy, 1); n]);
    }
}

// CR 701.50b. Trigger controlled by the first player. The creature
// changed hands, then left the battlefield before its trigger resolved.
#[test]
fn departed_source_uses_last_controller_and_still_triggers() {
    let take = "Name:Test Recruit\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let spy = "Name:Test Crossroads Agent\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ Connive\nOracle:Text.";
    let mut sc = scenario(&[spy, take]);
    let hideout = sc.card(P1, Zone::Battlefield, "Test Hideout");
    sc.cards(P0, Zone::Hand, &["Test Crossroads Agent", "Test Vanish"]);
    sc.card(P1, Zone::Hand, "Test Recruit");
    sc.card(P1, Zone::Library, "Test Sneak");
    let mut s = Script::new(sc.build());
    s.cast("Test Crossroads Agent").pass_all();
    let spy = s
        .find(P0, Zone::Battlefield, "Test Crossroads Agent")
        .unwrap();
    s.pass().cast("Test Recruit").target_object(spy).pass_all();
    s.cast("Test Vanish")
        .target_object(spy)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.who(), P1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(actions(&s), vec![(P1, spy, 1)]);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
    assert!(s.find(P1, Zone::Graveyard, "Test Sneak").is_some());
    s.pass_all();
    assert_eq!(plus(&s, hideout), 1);
}

#[test]
fn illegal_target_never_connives() {
    let mut sc = scenario(&[&spell("| ValidTgts$ Creature")]);
    let spy = sc.card(P1, Zone::Battlefield, "Test Sneak");
    sc.cards(P0, Zone::Hand, &["Test Ruse", "Test Vanish"]);
    let top = sc.card(P1, Zone::Library, "Test Sneak");
    let mut s = Script::new(sc.build());
    s.cast("Test Ruse")
        .target_object(spy)
        .cast("Test Vanish")
        .target_object(spy)
        .pass_all()
        .pass_all();
    assert!(actions(&s).is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.st.zones.list(Zone::Library, P1), &[top]);
}

// CR 510. Which permanent and how much are fixed when damage is dealt.
// Here the Equipment belongs to the defending player.
#[test]
fn equipped_creature_connives_for_damage_to_a_player() {
    let mut sc = scenario(&[LENS]);
    let spy = sc.card(P0, Zone::Battlefield, "Test Sneak");
    let lens = sc.card(P1, Zone::Battlefield, "Test Lens");
    sc.attach(lens, spy);
    sc.cards(P0, Zone::Library, &["Test Sneak", "Forest"]);
    let mut s = Script::new(sc.build());
    for _ in 0..30 {
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![0]));
            }
            ChoiceKind::Discard => break,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.who(), P0);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(actions(&s), vec![(P0, spy, 2)]);
    assert_eq!(plus(&s, spy), 1);
    assert_eq!(plus(&s, lens), 0);
}

#[test]
fn second_spell_counted_separately_for_each_player() {
    let watcher = "Name:Test Auditor\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
        T:Mode$ SpellCast | ValidActivatingPlayer$ Player | ActivatorThisTurnCast$ EQ2 | Execute$ Mark | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ Connive\nOracle:Text.";
    let gain = "Name:Test Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[watcher, gain]);
    let spy = sc.card(P0, Zone::Battlefield, "Test Auditor");
    sc.cards(P0, Zone::Hand, &["Test Gift"; 3]);
    sc.cards(P1, Zone::Hand, &["Test Gift"; 3]);
    sc.library(P0, "Forest", 2);
    let mut s = Script::new(sc.build());
    for n in 1..=3 {
        for player in [P0, P1] {
            if player == P1 {
                s.pass();
            }
            s.cast("Test Gift").pass_all();
            if n == 2 {
                assert_eq!(s.kind(), ChoiceKind::Discard);
                assert_eq!(s.who(), P0);
                s.pick(
                    "land",
                    |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
                )
                .pass_all();
            }
            assert!(s.st.stack.is_empty());
        }
        assert_eq!(actions(&s), vec![(P0, spy, 1); if n >= 2 { 2 } else { 0 }]);
    }
    assert_eq!(plus(&s, spy), 0);
}

#[test]
fn spells_you_control_excludes_opposing_spells_and_your_abilities() {
    let watcher = "Name:Test Infiltrator\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
        T:Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ Spell.YouCtrl | Execute$ Mark | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ Connive\nOracle:If a spell you control targets this, it connives.";
    let tap = "Name:Test Bind\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let untap = "Name:Test Free\nManaCost:1\nTypes:Artifact\nA:AB$ Untap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[watcher, tap, untap]);
    let spy = sc.card(P0, Zone::Battlefield, "Test Infiltrator");
    sc.card(P0, Zone::Battlefield, "Test Free");
    sc.card(P0, Zone::Hand, "Test Bind");
    sc.card(P1, Zone::Hand, "Test Bind");
    sc.library(P0, "Test Sneak", 1);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Bind").target_object(spy).pass_all();
    assert!(s.st.object(spy).tapped);
    s.activate("Test Free").target_object(spy).pass_all();
    assert!(!s.st.object(spy).tapped);
    assert!(actions(&s).is_empty());
    s.cast("Test Bind").target_object(spy).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(actions(&s), vec![(P0, spy, 1)]);
    assert_eq!(plus(&s, spy), 1);
    s.pass_all();
    assert!(s.st.object(spy).tapped);
}

#[test]
fn reflexive_trigger_waits_for_completion() {
    let spy = "Name:Test Crossroads Agent\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ Connive | SubAbility$ Ready\n\
        SVar:Ready:DB$ ImmediateTrigger | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    assert!(
        !forge_test_blockers(&spy.replace("DB$ Connive", "DB$ Connive | ConniveNum$ 0")).is_empty()
    );
    let mut sc = scenario(&[spy]);
    sc.card(P0, Zone::Hand, "Test Crossroads Agent");
    sc.library(P0, "Forest", 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Crossroads Agent").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(P0).life, 20);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 23);
}

#[test]
fn reject_ambiguous_sources_groups_and_nonstandard_parameters() {
    for body in [
        "",
        "| ValidTgts$ Player",
        "| ValidTgts$ Creature | TargetMax$ 2",
        "| ValidTgts$ Creature | Defined$ Self",
        "| Defined$ Convoked",
        "| Defined$ Valid Creature",
        "| Defined$ TriggeredSourceLKICopy",
        "| ValidTgts$ Creature | ConniveNum$ Unknown",
        "| ValidTgts$ Creature | RememberDiscarded$ True",
    ] {
        assert!(!forge_test_blockers(&spell(body)).is_empty(), "{body}");
    }
    for card in [
        LENS.replace("CombatDamage$ True", "CombatDamage$ False"),
        LENS.replace("DamageDone", "DamageDoneOnce"),
        WATCH.replace("Creature.YouCtrl", "Creature.Blue"),
        WATCH.replace("Creature.YouCtrl", "Creature.YouCtrl | ValidExplored$ Land"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
