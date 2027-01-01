//! Delayed triggered abilities with a stated duration (D-106, part 2): what the first tests
//! (`forge_effect_triggers.rs`) left open — a doubler doesn't double them (CR 603.2d), they
//! outlive their source (603.7e, 113.7a), every detector sees them (becomes tapped, attacks,
//! life gained), they end with their controller (800.4a) and their duration (514.2), and
//! they survive save/load and cloning. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d106-reflexive-and-lasting-triggers.md.

use card_model::CounterKind;
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn scenario(players: u8, cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(cards, &[]),
        47,
    );
    for i in 0..players {
        sc.library(PlayerId(i), "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn text(cards: &[&str], name: &str) -> String {
    let cat = forge_test_catalog(cards, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ")
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

fn settle(s: &mut Script) {
    drive_until(s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
}

fn main_phase_of(s: &mut Script, p: PlayerId) {
    drive_until(s, |s| {
        s.st.turn.active == p
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
    });
}

fn bear() -> String {
    card("Test Lasting Bear", "G", "Creature Bear", "PT:2/2", "")
}

/// "{1}: Until end of turn, whenever a creature you control enters, you gain 1 life."
fn watcher() -> String {
    card(
        "Test Gate Watcher",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         A:AB$ Effect | Cost$ 1 | Triggers$ TrigEnter | SpellDescription$ Text.\n\
         SVar:TrigEnter:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "{1}: Until end of turn, whenever a creature you control enters, you gain 1 life.",
    )
}

// CR 603.2d (2026-11-06): "An effect that states a triggered ability of an object triggers
// additional times refers only to triggered abilities that object has, not to any delayed or
// reflexive triggered abilities (see rule 603.7 and rule 603.12) that may be created by
// abilities the object has." A doubler doubles the permanent's own ability, not the delayed
// one its activated ability made.
#[test]
fn cr_603_2d_a_doubler_doesnt_double_a_delayed_ability() {
    let chamber = card(
        "Test Echo Chamber",
        "4",
        "Artifact",
        "S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Artifact,Creature | Destination$ Battlefield | Description$ Text.",
        "Abilities of your permanents that trigger on an artifact or creature entering trigger twice.",
    );
    let herald = card(
        "Test Gate Herald",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 10",
        "Whenever another creature you control enters, you gain 10 life.",
    );
    assert_eq!(
        text(&[&watcher()], "Test Gate Watcher"),
        "{1}: Whenever a creature you control enters this turn, you gain 1 life."
    );
    let mut sc = scenario(2, &[&watcher(), &chamber, &herald, &bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Forest",
            "Forest",
            "Test Gate Watcher",
            "Test Echo Chamber",
            "Test Gate Herald",
        ],
    );
    sc.card(P0, Zone::Hand, "Test Lasting Bear");
    let mut s = Script::new(sc.build());
    s.activate("Test Gate Watcher").pay().pass_all();
    settle(&mut s);
    assert_eq!(player_view(&s.st, P0).delayed.len(), 1);
    s.cast("Test Lasting Bear").pay().pass_all();
    settle(&mut s);
    // The herald's own ability twice (2 × 10), the delayed ability once.
    assert_eq!(s.st.player(P0).life, 40 + 20 + 1);
}

// CR 603.7e: the source of a delayed triggered ability made by a triggered ability is that
// ability's source; CR 603.7 / 113.7a: the delayed ability is on no object and goes on
// working when its source is gone. "When this creature enters, until end of turn, whenever a
// creature you control dies, you gain 1 life" — and the creature itself dies with the others.
#[test]
fn cr_603_7e_it_outlives_its_source() {
    let thrinax = card(
        "Test Mourning Lizard",
        "3 B",
        "Creature Lizard",
        "PT:2/2\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigEffect | TriggerDescription$ Text.\n\
         SVar:TrigEffect:DB$ Effect | Triggers$ TrigDies\n\
         SVar:TrigDies:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "When this creature enters, until end of turn, whenever a creature you control dies, you gain 1 life.",
    );
    let wrath = card(
        "Test Lasting Wrath",
        "B",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
        "Destroy all creatures.",
    );
    let mut sc = scenario(2, &[&thrinax, &wrath, &bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Swamp",
            "Test Lasting Bear",
            "Test Lasting Bear",
        ],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Mourning Lizard", "Test Lasting Wrath"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mourning Lizard").pay().pass_all();
    settle(&mut s);
    let lizard = s
        .find(P0, Zone::Battlefield, "Test Mourning Lizard")
        .unwrap();
    let v = player_view(&s.st, P1);
    assert_eq!(v.delayed.len(), 1);
    assert_eq!(v.delayed[0].source, Some(lizard), "603.7e: the creature");
    s.cast("Test Lasting Wrath").pay().pass_all();
    settle(&mut s);
    assert_eq!(
        s.st.player(P0).life,
        43,
        "once for each of the three, the lizard included"
    );
    let v = player_view(&s.st, P1);
    assert_eq!(v.delayed.len(), 1, "still waiting");
    assert_eq!(v.delayed[0].source, None, "its source is gone");
}

/// "Whenever a creature you control becomes tapped this turn, you gain 1 life. Whenever a
/// creature you control attacks this turn, put a +1/+1 counter on it. Whenever you gain life
/// this turn, each opponent loses that much life."
fn rally() -> String {
    card(
        "Test Rally Cry",
        "W",
        "Sorcery",
        "A:SP$ Effect | Triggers$ TrigTap,TrigAttack,TrigLife | SpellDescription$ Text.\n\
         SVar:TrigTap:Mode$ Taps | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
         SVar:TrigAttack:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigCounter | TriggerDescription$ Text.\n\
         SVar:TrigCounter:DB$ PutCounter | Defined$ TriggeredAttackerLKICopy | CounterType$ P1P1 | CounterNum$ 1\n\
         SVar:TrigLife:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Command | Execute$ TrigDrain | TriggerDescription$ Text.\n\
         SVar:TrigDrain:DB$ LoseLife | Defined$ Player.Opponent | LifeAmount$ X\n\
         SVar:X:TriggerCount$LifeAmount",
        "Whenever a creature you control becomes tapped this turn, you gain 1 life. Whenever a creature you control attacks this turn, put a +1/+1 counter on it. Whenever you gain life this turn, each opponent loses that much life.",
    )
}

// CR 603.7b: "until end of turn" — every time its event happens. Every detector sees such an
// ability: becoming tapped (CR 603.2e, D-080: tapping is no replaceable event and is
// detected by the tap itself), attacking (508.1m), and gaining life (an event of a batch).
#[test]
fn cr_603_7b_tapped_attacks_and_life_gained() {
    let text = text(&[&rally()], "Test Rally Cry");
    assert!(
        text.contains("Whenever a creature you control becomes tapped this turn, you gain 1 life."),
        "{text}"
    );
    let mut sc = scenario(2, &[&rally(), &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Test Lasting Bear"]);
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let mut s = Script::new(sc.build());
    let bear = s.find(P0, Zone::Battlefield, "Test Lasting Bear").unwrap();
    s.cast("Test Rally Cry").pay().pass_all();
    settle(&mut s);
    assert_eq!(player_view(&s.st, P1).delayed.len(), 3);
    // Tapping the Plains for mana: a land, not a creature — nothing.
    assert_eq!(s.st.player(P0).life, 40);
    for _ in 0..50 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass();
    }
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let pick = if s
            .options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Attack { attacker: a, .. } if *a == bear))
        {
            vec![0]
        } else {
            vec![]
        };
        s.respond(Response::Pick(pick));
    }
    settle(&mut s);
    assert_eq!(s.st.player(P0).life, 41, "the attacker became tapped");
    assert_eq!(
        s.st.player(P1).life,
        39,
        "that much life, from the life gained"
    );
    assert_eq!(s.st.object(bear).counters_of(CounterKind::PlusOne), 1);
}

// CR 800.4a: when a player leaves the game, the objects they controlled on the stack not
// represented by cards cease to exist, and nothing of theirs triggers any more; a delayed
// triggered ability is controlled by that player (603.7d) and is gone with them.
#[test]
fn cr_800_4a_it_leaves_with_its_controller() {
    let pact = card(
        "Test Last Pact",
        "G",
        "Sorcery",
        "A:SP$ Effect | Duration$ Permanent | Triggers$ TrigEnter | SubAbility$ DBLose | SpellDescription$ Text.\n\
         SVar:TrigEnter:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
         SVar:DBLose:DB$ LoseLife | Defined$ You | LifeAmount$ 1",
        "For the rest of the game, whenever a creature enters, you gain 1 life. You lose 1 life.",
    );
    let mut sc = scenario(3, &[&pact, &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Forest"]);
    sc.card(P0, Zone::Hand, "Test Last Pact");
    sc.cards(P1, Zone::Battlefield, &["Forest"]);
    sc.card(P1, Zone::Hand, "Test Lasting Bear");
    sc.life(P0, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Last Pact").pay().pass_all();
    settle(&mut s);
    assert!(!s.st.in_game(P0), "P0 lost the game");
    let made = s
        .events
        .iter()
        .find_map(|e| match e {
            Event::DelayedCreated { id, controller, .. } if *controller == P0 => Some(*id),
            _ => None,
        })
        .expect("it was made before P0 left");
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::DelayedEnded { id } if *id == made)),
        "and ended as P0 left"
    );
    assert!(s.st.delayed.is_empty());
    for seat in [P1, P2] {
        assert!(player_view(&s.st, seat).delayed.is_empty(), "{seat:?}");
    }
    main_phase_of(&mut s, P1);
    s.cast("Test Lasting Bear").pay().pass_all();
    settle(&mut s);
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { controller, .. } if *controller == P0)),
        0,
        "nothing of the gone player's triggers"
    );
}

// CR 514.2: "this turn" effects end at cleanup; a client is told when a delayed ability
// ends (`Event::DelayedEnded`): one that triggers once as it triggers (603.7b), one with a
// stated duration as that ends.
#[test]
fn cr_514_2_a_client_is_told_when_it_ends() {
    let mut sc = scenario(2, &[&rally(), &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Rally Cry").pay().pass_all();
    settle(&mut s);
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    let made: Vec<u32> = seen
        .iter()
        .filter_map(|e| match e {
            Event::DelayedCreated {
                id,
                every_time: true,
                until_end_of_turn: true,
                from_next_turn: false,
                ..
            } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(made.len(), 3, "each told with its duration");
    main_phase_of(&mut s, P1);
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    let ended: Vec<u32> = seen
        .iter()
        .filter_map(|e| match e {
            Event::DelayedEnded { id } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(ended, made, "all three end at cleanup");
}

// Determinism: a game saved, or cloned, with such an ability waiting goes on identically.
#[test]
fn save_load_and_clone_with_one_waiting() {
    let mut sc = scenario(2, &[&rally(), &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Test Lasting Bear"]);
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let mut s = Script::new(sc.build());
    s.cast("Test Rally Cry").pay().pass_all();
    settle(&mut s);
    assert_eq!(s.st.delayed.len(), 3);
    let json = save_json(&s.st);
    let loaded = load_json(&json).expect("load");
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    let mut copies = [
        Script {
            st: loaded,
            events: Vec::new(),
            next: s.next.clone(),
            answered: Vec::new(),
        },
        Script {
            st: s.st.clone(),
            events: Vec::new(),
            next: s.next.clone(),
            answered: Vec::new(),
        },
    ];
    let mut original = Script {
        st: s.st,
        events: Vec::new(),
        next: s.next,
        answered: Vec::new(),
    };
    main_phase_of(&mut original, P1);
    for c in &mut copies {
        main_phase_of(c, P1);
        assert_eq!(c.events, original.events);
        assert_eq!(c.st.state_hash(), original.st.state_hash());
    }
}

// What an opponent sees of a delayed ability about cards in a hidden zone (D-090): the
// event names each such card `HIDDEN`, the view leaves it out (a direct test, beside the
// property test of `client_view.rs`).
#[test]
fn an_opponent_sees_no_hidden_card_of_it() {
    let mut sc = scenario(2, &[&rally(), &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let hidden = sc.card(P0, Zone::Hand, "Test Lasting Bear");
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Rally Cry").pay().pass_all();
    settle(&mut s);
    // Make one of them about the card in P0's hand, as if it remembered it.
    s.st.delayed[0].objects = vec![hidden];
    let d = &s.st.delayed[0];
    let made = Event::DelayedCreated {
        id: d.id,
        controller: d.controller,
        source: d.source,
        ability: d.ability,
        objects: d.objects.clone(),
        every_time: d.every_time,
        until_end_of_turn: true,
        from_next_turn: false,
        until_your_turn: false,
        through_next_turn_of: None,
        until_end_of_combat: false,
    };
    let theirs = EventView::new(&s.st, Seat::Player(P1)).redact(std::slice::from_ref(&made));
    assert!(
        matches!(&theirs[..], [Event::DelayedCreated { objects, .. }] if objects == &vec![HIDDEN]),
        "{theirs:?}"
    );
    let mine = EventView::new(&s.st, Seat::Player(P0)).redact(std::slice::from_ref(&made));
    assert!(
        matches!(&mine[..], [Event::DelayedCreated { objects, .. }] if objects == &vec![hidden])
    );
    assert!(player_view(&s.st, P1).delayed[0].objects.is_empty());
    assert!(
        player_view(&s.st, P0).delayed[0].objects.is_empty(),
        "public ones only"
    );
}

// Invariant 15: shapes left blocked by name.
#[test]
fn lasting_trigger_shapes_left_blocked() {
    // A delayed ability cannot rely on a permanent's chosen color.
    let tide = card(
        "Test Tide",
        "U",
        "Instant",
        "A:SP$ Effect | Triggers$ IslandTrigger | SpellDescription$ Text.\n\
         SVar:IslandTrigger:Mode$ TapsForMana | ValidCard$ Land | Execute$ TrigMana | Static$ True | TriggerDescription$ Text.\n\
         SVar:TrigMana:DB$ Mana | Produced$ Chosen | Amount$ 1 | Defined$ TriggeredActivator",
        "This turn, each land tapped for mana makes one more of the chosen color.",
    );
    let b = forge_test_blockers(&tide);
    assert!(
        b.iter()
            .any(|x| x.starts_with("Effect:Triggers a mana ability")),
        "{b:?}"
    );
    // "Self" inside an effect is the effect, not its source.
    let selfish = card(
        "Test Selfish Effect",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         A:AB$ Effect | Cost$ 1 | Triggers$ TrigDamage | SpellDescription$ Text.\n\
         SVar:TrigDamage:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "",
    );
    let b = forge_test_blockers(&selfish);
    assert!(b.iter().any(|x| x == "filter:Self in an effect"), "{b:?}");
    // About cards an effect remembered ("those cards"): not built for triggers.
    let noted = card(
        "Test Noted Watch",
        "U",
        "Sorcery",
        "A:SP$ Mill | NumCards$ 2 | Defined$ You | RememberMilled$ True | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | RememberObjects$ Remembered | Triggers$ TrigLeave | SubAbility$ DBCleanup\n\
         SVar:TrigLeave:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Card.IsRemembered | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "",
    );
    let b = forge_test_blockers(&noted);
    assert!(!b.is_empty(), "must not compile");
    assert!(
        b.iter().all(|x| !x.starts_with("invalid:")),
        "a named blocker, not a guard: {b:?}"
    );
    // "Whenever [it] becomes the target …" for a while: the target detector reads only a
    // permanent's own abilities.
    let warded = card(
        "Test Brief Ward",
        "U",
        "Instant",
        "A:SP$ Effect | ValidTgts$ Creature | RememberObjects$ Targeted | Triggers$ TrigTarget | SpellDescription$ Text.\n\
         SVar:TrigTarget:Mode$ BecomesTarget | ValidTarget$ Card.Self | TriggerZones$ Command | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1",
        "",
    );
    let b = forge_test_blockers(&warded);
    assert!(
        b.iter()
            .any(|x| x == "Effect:Triggers on an event of the object itself"),
        "{b:?}"
    );
    // "Of the chosen type": an ability of no object has no choice (CR 607.5a).
    let chosen = card(
        "Test Kin Watch",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         K:ETBReplacement:Other:ChooseCT\n\
         SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As this creature enters, choose a creature type.\n\
         A:AB$ Effect | Cost$ 1 | Triggers$ TrigEnter | SpellDescription$ Text.\n\
         SVar:TrigEnter:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.ChosenType+YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "",
    );
    let b = forge_test_blockers(&chosen);
    assert!(
        b.iter()
            .any(|x| x == "Effect:Triggers about a host or a choice"),
        "{b:?}"
    );
    // "Self" in what the ability does, inside an effect: the effect object, not this card.
    for body in [
        "SVar:TrigDo:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1",
        "SVar:TrigDo:DB$ GainLife | Defined$ You | LifeAmount$ X\nSVar:X:Count$CardPower",
    ] {
        let probe = card(
            "Test Self Probe",
            "1 W",
            "Creature Human",
            &format!(
                "PT:1/1\n\
                 A:AB$ Effect | Cost$ 1 | Triggers$ TrigEnter | SpellDescription$ Text.\n\
                 SVar:TrigEnter:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigDo | TriggerDescription$ Text.\n\
                 {body}"
            ),
            "",
        );
        let b = forge_test_blockers(&probe);
        assert!(!b.is_empty(), "{body}: must not compile");
    }
}

// CR 603.2d for a delayed ability that triggers once (603.7b, D-075): "{1}: At the beginning
// of the next end step, you gain 1 life", with "triggered abilities of permanents you
// control trigger an additional time" — the delayed ability is no ability of the permanent:
// once. And a client is told it is gone as it triggers (`DelayedEnded`).
#[test]
fn cr_603_2d_and_603_7b_a_one_shot_delayed_ability() {
    let drum = card(
        "Test Echo Drum",
        "4",
        "Artifact",
        "S:Mode$ Panharmonicon | ValidCard$ Permanent.YouCtrl | Description$ Text.",
        "",
    );
    let keeper = card(
        "Test Hour Keeper",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         A:AB$ DelayedTrigger | Cost$ 1 | Mode$ Phase | Phase$ End of Turn | Execute$ TrigGain | TriggerDescription$ Text. | SpellDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "",
    );
    let mut sc = scenario(2, &[&drum, &keeper]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Test Echo Drum", "Test Hour Keeper"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Hour Keeper").pay().pass_all();
    settle(&mut s);
    let made = s
        .events
        .iter()
        .find_map(|e| match e {
            Event::DelayedCreated {
                id,
                every_time: false,
                until_end_of_turn: false,
                ..
            } => Some(*id),
            _ => None,
        })
        .expect("made, to trigger once");
    main_phase_of(&mut s, P1);
    assert_eq!(s.st.player(P0).life, 41, "once, not twice");
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::DelayedEnded { id } if *id == made))
    );
    assert!(player_view(&s.st, P1).delayed.is_empty());
}

// CR 608.2g: a spell cast while another resolves (`Effect::PlayNow`) is cast like any other
// (601.2i): "whenever you cast a creature spell this turn" sees it.
#[test]
fn cr_608_2g_a_spell_cast_while_resolving_is_seen() {
    let glimpse = card(
        "Test Lasting Glimpse",
        "G",
        "Sorcery",
        "A:SP$ Effect | Triggers$ CreatureSpell | SpellDescription$ Text.\n\
         SVar:CreatureSpell:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "",
    );
    let expertise = card(
        "Test Lasting Expertise",
        "1 U",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True",
        "",
    );
    let mut sc = scenario(2, &[&glimpse, &expertise, &bear()]);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Island", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Lasting Glimpse",
            "Test Lasting Expertise",
            "Test Lasting Bear",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Lasting Glimpse").pay().pass_all();
    settle(&mut s);
    let bear = s.find(P0, Zone::Hand, "Test Lasting Bear").unwrap();
    s.cast("Test Lasting Expertise").pay().pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { .. }),
        "{:?}",
        s.options()
    );
    s.pick("the bear", |_, o| *o == OptionDesc::Card { card: bear });
    settle(&mut s);
    assert!(s.find(P0, Zone::Battlefield, "Test Lasting Bear").is_some());
    assert_eq!(s.st.player(P0).life, 41, "the cast was seen");
}

/// "When this creature enters, you may pay {1}. When you do, it deals damage equal to its
/// power to target player" — and, with `then`, more of the same ability after it.
fn ember(name: &str, then: &str) -> String {
    let sac = if then.is_empty() {
        ""
    } else {
        "\nSVar:DBSac:DB$ Sacrifice | SacValid$ Self"
    };
    card(
        name,
        "1 R",
        "Creature Hound",
        &format!(
            "PT:2/2\n\
             T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigImm | TriggerDescription$ Text.\n\
             SVar:TrigImm:AB$ ImmediateTrigger | Cost$ 1 | Execute$ TrigDmg{then} | TriggerDescription$ Text.\n\
             SVar:TrigDmg:DB$ DealDamage | ValidTgts$ Player | NumDmg$ X\n\
             SVar:X:Count$CardPower\n\
             A:AB$ Draw | Cost$ Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.{sac}"
        ),
        "",
    )
}

fn pay_and_target(s: &mut Script) {
    for _ in 0..20 {
        if s.kind() == ChoiceKind::PayUnlessCost {
            break;
        }
        s.pass();
    }
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    s.pay();
    s.target_player(P1);
}

// CR 113.7a / 608.2h: a reflexive ability whose source left the battlefield uses its last
// known information: when the same resolution sacrifices the source after making it ("…
// When you do, it deals damage equal to its power …. Then sacrifice it"), the power it had
// then.
#[test]
fn cr_113_7a_its_source_left_in_the_same_resolution() {
    let hound = ember("Test Ember Hound", " | SubAbility$ DBSac");
    let mut sc = scenario(2, &[&hound]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Ember Hound");
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Hound").pay().pass_all();
    pay_and_target(&mut s);
    assert!(
        s.find(P0, Zone::Graveyard, "Test Ember Hound").is_some(),
        "sacrificed as the trigger finished resolving"
    );
    settle(&mut s);
    assert_eq!(s.st.player(P1).life, 38, "2: its power as it last existed");
}

// CR 113.7a: … and when the source leaves while the reflexive ability waits on the stack,
// the power it had as it left (here pumped to 5 in response), not as the ability was made.
#[test]
fn cr_113_7a_its_source_left_while_it_waited() {
    let hound = ember("Test Ember Hound", "");
    let growth = card(
        "Test Ember Growth",
        "R",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +3 | SpellDescription$ Text.",
        "",
    );
    let mut sc = scenario(2, &[&hound, &growth]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Mountain", "Mountain", "Mountain", "Mountain"],
    );
    sc.cards(P0, Zone::Hand, &["Test Ember Hound", "Test Ember Growth"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Hound").pay().pass_all();
    pay_and_target(&mut s);
    assert_eq!(s.st.stack.len(), 1, "the reflexive ability waits");
    s.cast("Test Ember Growth")
        .target("Test Ember Hound")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1, "the pump resolved");
    s.activate("Test Ember Hound");
    for _ in 0..5 {
        if s.kind() != ChoiceKind::Priority {
            s.respond(Response::Pick(vec![0]));
        }
    }
    settle(&mut s);
    assert!(s.find(P0, Zone::Graveyard, "Test Ember Hound").is_some());
    assert_eq!(s.st.player(P1).life, 35, "5: its power as it left");
}

// CR 603.3 / 113.7a / 608.2h (2026-11-06): a triggered ability that has triggered waits to
// be put on the stack until a player would receive priority — after state-based actions
// (117.5). If its source leaves the battlefield meanwhile, the ability uses the source as it
// last existed there: a 3/0 creature's "when this creature enters, it deals damage equal to
// its power to target player" — the creature dies to 704.5f before the ability is put on
// the stack, and deals 3.
#[test]
fn cr_113_7a_a_pending_trigger_remembers_its_source() {
    let doomed = card(
        "Test Doomed Ember",
        "1 R",
        "Creature Elemental",
        "PT:3/0\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDmg | TriggerDescription$ Text.\n\
         SVar:TrigDmg:DB$ DealDamage | ValidTgts$ Player | NumDmg$ X\n\
         SVar:X:Count$CardPower",
        "",
    );
    let mut sc = scenario(2, &[&doomed]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Doomed Ember");
    let mut s = Script::new(sc.build());
    s.cast("Test Doomed Ember").pay().pass_all();
    assert!(
        s.find(P0, Zone::Graveyard, "Test Doomed Ember").is_some(),
        "it died before its trigger went on the stack"
    );
    s.target_player(P1);
    settle(&mut s);
    assert_eq!(s.st.player(P1).life, 37, "3: its power as it last existed");
}

// D-1784. Even an empty attack declaration visits recurring
// triggers, including those created by a spell that has resolved.
#[test]
fn a_recurring_trigger_with_no_live_source_survives_an_empty_combat() {
    let mut sc = scenario(4, &[&rally()]);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let mut s = Script::new(sc.build());
    s.cast("Test Rally Cry").pay().pass_all();
    settle(&mut s);
    assert!(s.find(P0, Zone::Graveyard, "Test Rally Cry").is_some());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        drive_until(g, |t| {
            t.st.turn.step == Step::PostcombatMain && t.kind() == ChoiceKind::Priority
        });
        assert_eq!(player_view(&g.st, P1).delayed.len(), 3);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(P0).life, 40);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
