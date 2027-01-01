//! Phasing (D-108, CR 702.26): a phased-out permanent is treated as though it doesn't
//! exist (702.26b) but doesn't change zones (702.26d); what is attached phases with it
//! (702.26g); permanents phase in during their controller's untap step, and those with
//! phasing phase out then (702.26a, 502.1); leaving the game (702.26k, 702.26n). Invented
//! cards in Forge's format. Rules text: docs/rules-notes/d108-phasing.md.

use card_model::{CounterKind, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn spell(name: &str, cost: &str, ability: &str) -> String {
    card(
        name,
        cost,
        "Instant",
        &format!("A:SP$ {ability} | SpellDescription$ Text."),
    )
}

const TOKENS: [(&str, &str); 2] = [
    (
        "g_2_2_test_bear",
        "Name:Test Bear Token\nManaCost:no cost\nColors:green\nTypes:Creature Bear\nPT:2/2\nOracle:",
    ),
    (
        "w_1_1_test_soldier",
        "Name:Test Soldier Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:",
    ),
];

fn base() -> Vec<String> {
    vec![
        card("Test Bear", "1 G", "Creature Bear", "PT:2/2"),
        card(
            "Test Blinker",
            "1 U",
            "Creature Illusion",
            "PT:2/2\nK:Phasing",
        ),
        spell(
            "Test Fade",
            "U",
            "Phases | ValidTgts$ Creature | TgtPrompt$ Text",
        ),
        spell(
            "Test Total Fade",
            "U",
            "Phases | Defined$ Valid Permanent.YouCtrl",
        ),
        spell("Test Bolt", "R", "DealDamage | ValidTgts$ Any | NumDmg$ 3"),
        spell("Test Nick", "R", "DealDamage | ValidTgts$ Any | NumDmg$ 1"),
        card(
            "Test Fade Wrath",
            "W",
            "Sorcery",
            "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
        ),
        card(
            "Test Fade Anthem",
            "W",
            "Enchantment",
            "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.",
        ),
        card(
            "Test Fade Aura",
            "W",
            "Enchantment Aura",
            "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.",
        ),
        card(
            "Test Phase Watcher",
            "G",
            "Creature Elf",
            "PT:1/1\n\
             T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
             T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
             SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        ),
    ]
}

fn scenario(players: u8, extra: &[String]) -> Scenario {
    let mut all = base();
    all.extend(extra.iter().cloned());
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&refs, &TOKENS),
        26,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn on_battlefield(s: &Script, id: ObjectId) -> bool {
    s.st.zones.battlefield.contains(&id)
}

fn phased_out(st: &GameState, id: ObjectId) -> bool {
    st.zones.phased_out.contains(&id) && st.object(id).zone == Zone::PhasedOut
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
            Primitive::Allocate { total, per_min, .. } => {
                let mut a = per_min.clone();
                a[0] += total - per_min.iter().sum::<u32>();
                Response::Allocate(a)
            }
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// Until `p`'s upkeep (after their untap step).
fn to_upkeep(s: &mut Script, p: PlayerId) {
    drive_until(s, |s| {
        s.st.turn.active == p && s.st.turn.step == Step::Upkeep
    });
}

// CR 702.26b (2026-11-06): "a phased-out permanent is treated as though it does not exist.
// It can't affect or be affected by anything else in the game." Example: "You control a
// phased-out creature. You cast a spell that says 'Destroy all creatures.' The phased-out
// creature is not destroyed." It can't be targeted; a spell that targeted it doesn't
// resolve (608.2b); its static ability doesn't apply.
#[test]
fn cr_702_26b_a_phased_out_permanent_is_treated_as_though_it_does_not_exist() {
    let mut sc = scenario(2, &[]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Plains", "Mountain"],
    );
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let other = sc.card(P0, Zone::Battlefield, "Test Bear");
    let anthem = sc.card(P0, Zone::Battlefield, "Test Fade Anthem");
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Bolt",
            "Test Fade",
            "Test Total Fade",
            "Test Fade Wrath",
        ],
    );
    let mut s = Script::new(sc.build());
    assert_eq!(engine_core::layers::chars(&s.st, bear).power, Some(3));
    // A spell targeting it, then it phases out in response: the spell doesn't resolve.
    s.cast("Test Bolt").target_object(bear).pay();
    s.cast("Test Fade").target_object(bear).pay();
    s.pass_all();
    assert!(phased_out(&s.st, bear));
    assert!(!on_battlefield(&s, bear));
    s.pass_all();
    assert!(s.events.iter().any(|e| matches!(e, Event::Fizzled { .. })));
    assert_eq!(s.st.object(bear).damage_marked, 0);
    // The anthem phases out too (with everything else of P0's but the bear, already out):
    // the other bear loses its bonus.
    s.cast("Test Total Fade").pay().pass_all();
    assert!(phased_out(&s.st, anthem) && phased_out(&s.st, other));
    // A wrath: nothing it can see.
    let theirs = s.st.zones.battlefield.clone();
    assert!(!theirs.contains(&other));
    execute(
        &mut s.st,
        GameAction::PhaseIn {
            objects: vec![other],
        },
    );
    assert_eq!(
        engine_core::layers::chars(&s.st, other).power,
        Some(2),
        "the phased-out anthem doesn't apply"
    );
}

// CR 702.26b example 2 and 702.26d: "Destroy all creatures" doesn't destroy a phased-out
// creature; a phased-out token keeps existing (704.5d isn't about it); its counters stay.
#[test]
fn cr_702_26d_wrath_tokens_and_counters() {
    let maker = spell(
        "Test Bear Call",
        "G",
        "Token | TokenScript$ g_2_2_test_bear | TokenAmount$ 1",
    );
    let mut sc = scenario(2, &[maker]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Plains", "Forest"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Bear Call", "Test Total Fade", "Test Fade Wrath"],
    );
    let mut st = sc.build();
    st.objects
        .get_mut(&bear)
        .unwrap()
        .counters
        .insert(CounterKind::PlusOne, 2);
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Bear Call").pay().pass_all();
    let token = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(token).is_token);
    s.cast("Test Total Fade").pay().pass_all();
    assert!(phased_out(&s.st, bear) && phased_out(&s.st, token));
    s.cast("Test Fade Wrath").pay().pass_all();
    assert!(
        !s.st.objects.contains_key(&theirs),
        "the opponent's bear is destroyed"
    );
    assert!(
        phased_out(&s.st, bear) && phased_out(&s.st, token),
        "704.5d: still there"
    );
    to_upkeep(&mut s, P0);
    assert!(on_battlefield(&s, bear) && on_battlefield(&s, token));
    assert_eq!(s.st.object(bear).counters_of(CounterKind::PlusOne), 2);
}

// CR 702.26a, 502.1: permanents that phased out under a player's control phase in during
// that player's untap step — not another player's — before untapping (so a tapped one
// phases in and untaps); a permanent with phasing phases out then, and in at the next one.
// CR 702.26d: same object, no "enters" or "leaves" trigger, and its history isn't
// interrupted (a creature that came under its controller's control this turn and phased
// out can attack after it phases in).
#[test]
fn cr_702_26a_the_untap_step() {
    let mut sc = scenario(2, &[]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.sick(bear);
    sc.tapped(bear);
    let blinker = sc.card(P1, Zone::Battlefield, "Test Blinker");
    sc.card(P1, Zone::Battlefield, "Test Phase Watcher");
    sc.card(P0, Zone::Hand, "Test Fade");
    let mut s = Script::new(sc.build());
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    assert!(phased_out(&s.st, bear));
    // P1's untap step: the blinker phases out (P1 controls it); the bear stays out.
    to_upkeep(&mut s, P1);
    assert!(phased_out(&s.st, bear));
    assert!(phased_out(&s.st, blinker));
    // P0's untap step: the bear phases in, then untaps; same object.
    to_upkeep(&mut s, P0);
    assert!(on_battlefield(&s, bear));
    assert!(!s.st.object(bear).tapped);
    assert!(
        !s.st.object(bear).summoning_sick,
        "702.26d: its history isn't interrupted"
    );
    assert!(phased_out(&s.st, blinker));
    // P1's next untap step: the blinker phases in (and not out again at the same time).
    to_upkeep(&mut s, P1);
    assert!(s.st.zones.battlefield.contains(&blinker));
    assert_eq!(s.st.player(P1).life, 40, "no enters or leaves trigger");
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::ZoneChange { old, .. } if *old == bear || *old == blinker))
    );
    // And out again at the one after.
    to_upkeep(&mut s, P0);
    to_upkeep(&mut s, P1);
    assert!(phased_out(&s.st, blinker));
}

// CR 702.26g: "When a permanent phases out, any Auras, Equipment, or Fortifications
// attached to that permanent phase out at the same time" — indirectly; they phase in with
// it, still attached, and no state-based action touches them. CR 702.26b, 506.4: a
// permanent that phases out is removed from combat.
#[test]
fn cr_702_26g_auras_phase_with_it_and_combat() {
    let mut sc = scenario(2, &[]);
    sc.cards(P1, Zone::Battlefield, &["Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let aura = sc.card(P0, Zone::Battlefield, "Test Fade Aura");
    sc.attach(aura, bear);
    sc.card(P1, Zone::Hand, "Test Fade");
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == bear && *defender == P1)
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    assert!(phased_out(&s.st, bear) && phased_out(&s.st, aura));
    assert_eq!(s.st.object(aura).attached_to, Some(bear));
    assert!(
        s.st.combat
            .as_ref()
            .is_none_or(|c| c.attackers.iter().all(|a| a.attacker != bear)),
        "removed from combat"
    );
    let seen = s.events.iter().find_map(|e| match e {
        Event::PhasedOut {
            objects,
            indirectly,
        } => Some((objects.clone(), indirectly.clone())),
        _ => None,
    });
    assert_eq!(seen, Some((vec![bear], vec![aura])));
    drive_until(&mut s, |s| s.st.turn.step == Step::End);
    assert_eq!(s.st.player(P1).life, 40, "it dealt no damage");
    to_upkeep(&mut s, P0);
    assert!(on_battlefield(&s, bear) && on_battlefield(&s, aura));
    assert_eq!(s.st.object(aura).attached_to, Some(bear));
    assert_eq!(engine_core::layers::chars(&s.st, bear).power, Some(4));
}

// CR 514.2: "all damage marked on permanents (including phased-out permanents) is
// removed".
#[test]
fn cr_514_2_damage_wears_off_a_phased_out_permanent() {
    let mut sc = scenario(2, &[]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Nick", "Test Fade"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Nick").target_object(bear).pay().pass_all();
    assert_eq!(s.st.object(bear).damage_marked, 1);
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    to_upkeep(&mut s, P1);
    assert!(phased_out(&s.st, bear));
    assert_eq!(s.st.object(bear).damage_marked, 0);
}

// Every seat sees phasing (it is public): the events, and the phased-out permanents in
// `PlayerView::phased_out` (not in `battlefield`).
#[test]
fn clients_see_phasing() {
    let mut sc = scenario(2, &[]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.card(P0, Zone::Hand, "Test Fade");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    for seat in [Seat::Player(P0), Seat::Player(P1), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert!(v.phased_out.iter().any(|o| o.id == bear), "{seat:?}");
        assert!(v.battlefield.iter().all(|o| o.id != bear), "{seat:?}");
        let mut view = EventView::new(&st0, seat);
        let told = view.redact(&s.events);
        assert!(
            told.iter()
                .any(|e| matches!(e, Event::PhasedOut { objects, .. } if objects == &vec![bear])),
            "{seat:?}"
        );
    }
    to_upkeep(&mut s, P0);
    let v = player_view(&s.st, P1);
    assert!(v.phased_out.is_empty());
    assert!(v.battlefield.iter().any(|o| o.id == bear));
    let mut view = EventView::new(&st0, Seat::Player(P1));
    assert!(
        view.redact(&s.events)
            .iter()
            .any(|e| matches!(e, Event::PhasedIn { objects } if objects.contains(&bear)))
    );
}

/// `source`'s controller gains control of `creature` for good (a resolved layer-2 effect).
fn steal(st: &mut GameState, creature: ObjectId, source: ObjectId) {
    let card = st.object(source).card;
    let controller = st.object(source).controller;
    execute(
        st,
        GameAction::AddContinuous {
            source,
            controller,
            affected: vec![creature],
            effects: vec![card_model::ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    assert_eq!(engine_core::layers::controller_of(st, creature), controller);
}

/// `p` loses and leaves the game (CR 104.3, 800.4a).
fn leave(st: &mut GameState, p: PlayerId) {
    st.players[p.index()].has_lost = true;
    execute(st, GameAction::LeaveGame { player: p });
}

// CR 702.26k: "Phased-out permanents owned by a player who leaves the game also leave the
// game." CR 800.4a, 702.26d, 702.26n: one another player owns that phased out under the
// leaving player's control isn't controlled by them, so it isn't exiled; it "phases in during
// the next untap step after that player's next turn would have begun".
#[test]
fn cr_702_26k_n_leaving_the_game() {
    let mut sc = scenario(3, &[]);
    let mine = sc.card(P1, Zone::Battlefield, "Test Bear");
    let borrowed = sc.card(P2, Zone::Battlefield, "Test Bear");
    let mut st = sc.build();
    steal(&mut st, borrowed, mine);
    execute(
        &mut st,
        GameAction::PhaseOut {
            objects: vec![mine, borrowed],
        },
    );
    assert_eq!(st.object(borrowed).phased.unwrap().by, P1);
    // P1 leaves during P0's turn.
    leave(&mut st, P1);
    assert!(!st.objects.contains_key(&mine), "702.26k");
    assert!(phased_out(&st, borrowed), "not exiled (800.4a)");
    // P1's next turn would have begun after P0's; the next untap step after that is P2's.
    let mut s = Script::new(st);
    to_upkeep(&mut s, P2);
    assert!(on_battlefield(&s, borrowed));
    assert_eq!(engine_core::layers::controller_of(&s.st, borrowed), P2);
}

// CR 702.26n when the player leaves during their own turn: their next turn would have begun
// a round later, so the next player's untap step right after doesn't phase it in, the one
// after that does.
#[test]
fn cr_702_26n_leaving_during_their_own_turn() {
    let mut sc = scenario(3, &[]);
    sc.turn(P1, Step::PrecombatMain);
    let source = sc.card(P1, Zone::Battlefield, "Test Bear");
    let borrowed = sc.card(P2, Zone::Battlefield, "Test Bear");
    let mut st = sc.build();
    steal(&mut st, borrowed, source);
    execute(
        &mut st,
        GameAction::PhaseOut {
            objects: vec![borrowed],
        },
    );
    leave(&mut st, P1);
    let mut s = Script::new(st);
    to_upkeep(&mut s, P2);
    assert!(
        phased_out(&s.st, borrowed),
        "P1's next turn would not have begun yet"
    );
    to_upkeep(&mut s, P0);
    assert!(phased_out(&s.st, borrowed));
    to_upkeep(&mut s, P2);
    assert!(on_battlefield(&s, borrowed));
}

// The text of a compiled card: "Phasing", "target creature phases out", "all permanents you
// control phase out".
#[test]
fn phasing_text() {
    let cat = forge_test_catalog(
        &base().iter().map(String::as_str).collect::<Vec<_>>(),
        &TOKENS,
    );
    let text =
        |name: &str| card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ");
    assert_eq!(text("Test Blinker"), "Phasing");
    assert_eq!(text("Test Fade"), "Target creature phases out.");
    assert_eq!(
        text("Test Total Fade"),
        "All permanents you control phase out."
    );
    assert!(
        engine_core::layers::Characteristics::printed(
            cat.find("Test Blinker").unwrap(),
            cat.get(cat.find("Test Blinker").unwrap()),
            P0
        )
        .has(Keyword::Phasing)
    );
}

// Not built, named (invariant 15): phasing in or out by an effect, "phases out until …"
// without the untap step (CR 610.4), "any number of", triggers on phasing.
#[test]
fn what_is_not_built_is_named() {
    let blocked = |line: &str| {
        forge_test_blockers(&card(
            "Test Odd Fade",
            "U",
            "Creature Illusion",
            &format!("PT:1/1\n{line}"),
        ))
    };
    let has = |line: &str, what: &str| {
        let b = blocked(line);
        assert!(b.iter().any(|x| x == what), "{line}: {b:?}");
    };
    has(
        "A:AB$ Phases | Cost$ T | ValidTgts$ Creature | PhaseInOrOut$ True | SpellDescription$ Text.",
        "param:Phases.PhaseInOrOut",
    );
    has(
        "A:AB$ Phases | Cost$ T | ValidTgts$ Creature | WontPhaseInNormal$ True | SpellDescription$ Text.",
        "param:Phases.WontPhaseInNormal",
    );
    has(
        "A:AB$ Phases | Cost$ T | AllValid$ Creature.YouCtrl | AnyNumber$ True | SpellDescription$ Text.",
        "param:Phases.AnyNumber",
    );
    let trig = blocked(
        "T:Mode$ PhaseIn | ValidCard$ Card.Self | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    assert!(
        trig.iter().any(|b| b.starts_with("trig:PhaseIn")),
        "{trig:?}"
    );
}

// CR 702.26b as a property (D-108): in whole games of random players with decks full of
// phasing (permanents with phasing, "target creature phases out", "all permanents you
// control phase out", Auras, Equipment, tokens, sweepers), nothing ever touches a phased-out
// permanent — no event names one while it is out (`harness::phased_out_untouched`) — and
// the state's invariants hold after every step (`GameState::check_invariants`: a phased-out
// permanent is in no combat, nothing on the battlefield is attached to one, …).
#[test]
fn cr_702_26b_nothing_touches_a_phased_out_permanent() {
    let extra = [
        spell(
            "Test Bear Call",
            "G",
            "Token | TokenScript$ g_2_2_test_bear | TokenAmount$ 2",
        ),
        card(
            "Test Fade Blade",
            "1",
            "Artifact Equipment",
            "K:Equip:1\nS:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | Description$ Text.",
        ),
        card(
            "Test Shifter",
            "1 U",
            "Creature Illusion",
            "PT:2/1\nA:AB$ Phases | Cost$ U | Defined$ Self | SpellDescription$ Text.",
        ),
        card(
            "Test Fade Sweep",
            "1 R",
            "Sorcery",
            "A:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.",
        ),
        card(
            "Test Mass Fade",
            "2 U",
            "Instant",
            "A:SP$ Phases | AllValid$ Creature | SpellDescription$ Text.",
        ),
    ];
    let mut all = base();
    all.extend(extra.iter().cloned());
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let catalog = forge_test_catalog(&refs, &TOKENS);
    let names: Vec<&str> = refs
        .iter()
        .map(|t| t.lines().next().unwrap().trim_start_matches("Name:"))
        .collect();
    let lands = ["Island", "Plains", "Forest", "Mountain"];
    let mut phasings = 0;
    for seed in 0..12u64 {
        let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r % n as u64) as usize
        };
        let decks: Vec<Vec<card_model::CardDefId>> = (0..4)
            .map(|_| {
                let mut d: Vec<card_model::CardDefId> = (0..24)
                    .map(|_| catalog.find(names[next(names.len())]).unwrap())
                    .collect();
                for l in lands {
                    d.extend(std::iter::repeat_n(catalog.find(l).unwrap(), 4));
                }
                d
            })
            .collect();
        let st = engine_core::new_game(GameConfig::free_for_all(4), catalog.clone(), &decks, seed)
            .expect("valid setup");
        let opts = harness::PlayOptions {
            check_invariants: true,
            max_decisions: Some(6_000),
            ..Default::default()
        };
        match harness::play_from(st, seed, opts) {
            Ok(rec) => {
                phasings += rec
                    .events
                    .iter()
                    .filter(|e| matches!(e, Event::PhasedOut { .. }))
                    .count()
            }
            // A long game is no failure of phasing; anything else is.
            Err(harness::HarnessError::Stuck { .. }) => {}
            Err(e) => panic!("seed {seed}: {e:?}"),
        }
    }
    assert!(phasings > 20, "phasing was exercised: {phasings}");
}

// CR 800.4a: "any effects which give that player control of any objects or players end"
// as the player leaves — a creature another player stole returns to its owner (it isn't
// exiled with what the leaving player still controls).
#[test]
fn cr_800_4a_control_effects_of_a_leaving_player_end() {
    let mut sc = scenario(3, &[]);
    let source = sc.card(P1, Zone::Battlefield, "Test Bear");
    let stolen = sc.card(P2, Zone::Battlefield, "Test Bear");
    let mut st = sc.build();
    steal(&mut st, stolen, source);
    leave(&mut st, P1);
    assert!(st.zones.battlefield.contains(&stolen));
    assert_eq!(engine_core::layers::controller_of(&st, stolen), P2);
}

// CR 702.26n: "game rules may cause a phased-out permanent … to be exiled once a player
// leaves the game (See rules 800.4a …)" — one the leaving player controls by default (put
// onto the battlefield under their control: 800.4a's Bribery example) is still theirs, and
// is exiled with what else they control; it doesn't phase in first.
#[test]
fn cr_702_26n_one_they_control_by_default_is_exiled() {
    let mut sc = scenario(3, &[]);
    let bribed = sc.card(P2, Zone::Battlefield, "Test Bear");
    let mut st = sc.build();
    // As if put onto the battlefield under P1's control.
    st.objects.get_mut(&bribed).unwrap().controller = P1;
    st.objects.get_mut(&bribed).unwrap().last_controller = P1;
    st.generation += 1;
    execute(
        &mut st,
        GameAction::PhaseOut {
            objects: vec![bribed],
        },
    );
    leave(&mut st, P1);
    assert!(!st.objects.contains_key(&bribed));
    assert_eq!(st.zones.exile.len(), 1);
    assert_eq!(st.object(st.zones.exile[0]).owner, P2);
    assert!(st.zones.phased_out.is_empty());
}

// CR 506.4c: "If a creature is attacking a planeswalker …, removing that planeswalker …
// from combat doesn't remove that creature from combat. … If it is unblocked, it will deal
// no combat damage." A planeswalker that phases out is removed from combat (506.4); the
// creature attacking it hits nobody.
#[test]
fn cr_506_4c_an_attacked_planeswalker_phases_out() {
    let walker = "Name:Test Fade Walker\nManaCost:2 U\nTypes:Legendary Planeswalker Test\nLoyalty:3\n\
        A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\n\
        Oracle:[+1]: You gain 1 life."
        .to_string();
    let ripple = spell(
        "Test Ripple",
        "U",
        "Phases | ValidTgts$ Permanent | TgtPrompt$ Text",
    );
    let mut sc = scenario(2, &[walker, ripple]);
    sc.cards(P1, Zone::Battlefield, &["Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let pw = sc.card(P1, Zone::Battlefield, "Test Fade Walker");
    sc.card(P1, Zone::Hand, "Test Ripple");
    let mut st = sc.build();
    st.objects
        .get_mut(&pw)
        .unwrap()
        .counters
        .insert(CounterKind::LOYALTY, 3);
    st.generation += 1;
    let mut s = Script::new(st);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack the planeswalker", |_, o| {
        matches!(o, OptionDesc::AttackPlaneswalker { attacker, planeswalker } if *attacker == bear && *planeswalker == pw)
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
    s.pass();
    s.cast("Test Ripple").target_object(pw).pay().pass_all();
    assert!(phased_out(&s.st, pw));
    assert!(
        s.st.combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().any(|a| a.attacker == bear)),
        "still attacking"
    );
    drive_until(&mut s, |s| s.st.turn.step == Step::End);
    assert_eq!(s.st.player(P1).life, 40, "no damage to the player");
    assert_eq!(s.st.object(pw).counters_of(CounterKind::LOYALTY), 3);
}

// CR 608.2h, 113.7a: an ability whose source phases out in response uses the source's last
// known information — here its power as pumped, not as printed.
#[test]
fn cr_608_2h_a_phased_out_source_by_its_last_known_information() {
    let pinger = card(
        "Test Strong Pinger",
        "R",
        "Creature Giant",
        "PT:1/1\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$CardPower",
    );
    let might = spell(
        "Test Fade Might",
        "R",
        "Pump | ValidTgts$ Creature | NumAtt$ +2 | TgtPrompt$ Text",
    );
    let mut sc = scenario(2, &[pinger, might]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Island"]);
    let pinger = sc.card(P0, Zone::Battlefield, "Test Strong Pinger");
    sc.cards(P0, Zone::Hand, &["Test Fade Might", "Test Fade"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Fade Might")
        .target_object(pinger)
        .pay()
        .pass_all();
    assert_eq!(engine_core::layers::chars(&s.st, pinger).power, Some(3));
    s.activate("Test Strong Pinger").target_player(P1).pay();
    s.cast("Test Fade").target_object(pinger).pay();
    s.pass_all();
    assert!(phased_out(&s.st, pinger));
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 40 - 3);
}

// --- Meeting points with D-106 (reflexive and lasting triggers) and D-107 (tokens that
// enter attacking).

// CR 113.7a, 603.3, 608.2h: a triggered ability waiting to be put on the stack whose source
// phases out before it is (in the same resolution) uses the source's last known information
// — the one mechanism that also serves a source leaving the battlefield
// (`actions::remember_as_it_was`): here its power as pumped by the spell that
// phased it out.
#[test]
fn cr_113_7a_a_pending_trigger_whose_source_phases_out() {
    let pinger = card(
        "Test Charged Pinger",
        "R",
        "Creature Giant",
        "PT:1/1\n\
         T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDmg | TriggerDescription$ Text.\n\
         SVar:TrigDmg:DB$ DealDamage | ValidTgts$ Player | NumDmg$ X\n\
         SVar:X:Count$CardPower",
    );
    let slip = card(
        "Test Slip Away",
        "U",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | SubAbility$ DBGain | SpellDescription$ Text.\n\
         SVar:DBGain:DB$ GainLife | Defined$ You | LifeAmount$ 1 | SubAbility$ DBPhase\n\
         SVar:DBPhase:DB$ Phases | Defined$ Targeted",
    );
    let mut sc = scenario(2, &[pinger, slip]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    let pinger = sc.card(P0, Zone::Battlefield, "Test Charged Pinger");
    sc.card(P0, Zone::Hand, "Test Slip Away");
    let mut s = Script::new(sc.build());
    s.cast("Test Slip Away")
        .target_object(pinger)
        .pay()
        .pass_all();
    assert!(phased_out(&s.st, pinger));
    // The trigger goes on the stack: its target, then it resolves.
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::ChooseTargets { slot: 0 }
            || (s.kind() == ChoiceKind::Priority && s.st.stack.is_empty())
    });
    s.target_player(P1);
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 40 - 3, "power 3 as it phased out");
}

// CR 603.7b, 702.26b: an "every time" delayed ability ("whenever a creature you control dies
// this turn, you gain 1 life") doesn't see a phased-out permanent — a wrath destroys the
// others, not it, and only their deaths count.
#[test]
fn cr_603_7b_a_lasting_trigger_does_not_see_a_phased_out_permanent() {
    let wake = card(
        "Test Fade Wake",
        "W",
        "Sorcery",
        "A:SP$ Effect | Triggers$ TrigDies | SpellDescription$ Text.\n\
         SVar:TrigDies:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
    );
    let mut sc = scenario(2, &[wake]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Plains", "Plains"]);
    let bears = sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Bear", "Test Bear", "Test Bear"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Fade", "Test Fade Wake", "Test Fade Wrath"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Fade").target_object(bears[0]).pay().pass_all();
    s.cast("Test Fade Wake").pay().pass_all();
    s.cast("Test Fade Wrath").pay().pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
            && s.st.pending_triggers.is_empty()
    });
    assert!(phased_out(&s.st, bears[0]));
    assert_eq!(s.st.player(P0).life, 40 + 2);
}

// CR 702.26d, 603.7c: phasing is no zone change, so a delayed ability about a permanent
// ("destroy it at the beginning of your next upkeep") still finds it after it phased out and
// back in: the same object.
#[test]
fn cr_702_26d_a_delayed_ability_still_finds_it_after_it_phased_in() {
    let doom = card(
        "Test Fade Doom",
        "B",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SubAbility$ DelTrig | SpellDescription$ Text.\n\
         SVar:DelTrig:DB$ DelayedTrigger | Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ TrigDestroy | RememberObjects$ Targeted | TriggerDescription$ Text.\n\
         SVar:TrigDestroy:DB$ Destroy | Defined$ DelayTriggerRemembered",
    );
    let mut sc = scenario(2, &[doom]);
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Fade Doom", "Test Fade"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Fade Doom")
        .target_object(bear)
        .pay()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    assert!(phased_out(&s.st, bear));
    // P0's next untap step: it phases in; then the upkeep: the delayed ability destroys it.
    drive_until(&mut s, |s| {
        s.st.turn.active == P0 && s.st.turn.turn_number > 1 && s.st.turn.step == Step::Draw
    });
    assert!(
        !s.st.objects.contains_key(&bear),
        "destroyed: still the same object"
    );
    assert!(s.st.delayed.is_empty());
}

// CR 508.4 (D-107) with 702.26b, 506.4: a token put onto the battlefield attacking that phases
// out is removed from combat and deals no damage.
#[test]
fn cr_506_4_a_token_that_entered_attacking_phases_out() {
    let rush = card(
        "Test Fade Rush",
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_1_test_soldier | TokenAttacking$ True | SpellDescription$ Text.",
    );
    let mut sc = scenario(2, &[rush]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Island"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Fade Rush", "Test Fade"]);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == bear && *defender == P1)
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
    s.cast("Test Fade Rush").pay().pass_all();
    let token = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(token).is_token);
    assert!(
        s.st.combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().any(|a| a.attacker == token))
    );
    s.cast("Test Fade").target_object(token).pay().pass_all();
    assert!(phased_out(&s.st, token));
    assert!(
        s.st.combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().all(|a| a.attacker != token)),
        "removed from combat"
    );
    drive_until(&mut s, |s| s.st.turn.step == Step::End);
    assert_eq!(s.st.player(P1).life, 40 - 2, "only the bear's damage");
}
