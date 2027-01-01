//! D-121. Invented spells, activated abilities and triggers in Forge's format.
//! Rule extracts and the decisions they imply: docs/rules-notes/d121-damage.md.

use engine_core::client::Seat;
use engine_core::events::DamageTarget;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn instant(name: &str, cost: &str, body: &str) -> String {
    card(
        name,
        cost,
        "Instant",
        &format!("A:SP$ {body} | SpellDescription$ Text."),
    )
}

fn setup(players: u8, cards: &[String]) -> Scenario {
    let refs: Vec<_> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::free_for_all(players),
        forge_test_catalog(&refs, &[]),
        121,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.player(p).life
}

fn pass_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..100 {
        if done(s) {
            return;
        }
        s.pass();
    }
    panic!("unreached decision");
}

fn attack(s: &mut Script) {
    pass_until(s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: P1, .. })
        });
    }
}

fn ward(n: u32) -> String {
    instant(
        "Test Shell",
        "W",
        &format!("PreventDamage | ValidTgts$ Any | Amount$ {n}"),
    )
}

// CR 615.7, 514.2 (2026-11-06). The player and the permanent are distinct
// recipients. A shield persists across sources and expires in cleanup.
#[test]
fn finite_prevention_is_spent_point_by_point() {
    let mut sc = setup(2, &[ward(3)]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Mountain", "Mountain", "Mountain"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Shell",
            "Test Shell",
            "Test Shock",
            "Test Shock",
            "Test Shock",
        ],
    );
    let o = sc.card(P1, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    s.cast("Test Shell").target_object(o).pay().pass_all();
    s.cast("Test Shell").target_player(P1).pay().pass_all();
    s.cast("Test Shock").target_object(o).pay().pass_all();
    s.cast("Test Shock").target_player(P1).pay().pass_all();
    let view = seat_view(&s.st, Seat::Spectator);
    assert_eq!(view.shields.len(), 2);
    assert_eq!(view.shields[0].target, Target::Object(o));
    assert_eq!(view.shields[1].target, Target::Player(P1));
    assert!(view.shields.iter().all(|sh| sh.remaining == 1));
    s.cast("Test Shock").target_player(P1).pay().pass_all();
    assert_eq!(life(&s, P1), 19);
    assert_eq!(s.st.object(o).damage_marked, 0);
    assert_eq!(player_view(&s.st, P1).shields.len(), 1);
    pass_until(&mut s, |s| s.st.turn.active == P1);
    assert!(player_view(&s.st, P0).shields.is_empty());
}

// CR 608.2b, 400.7 (2026-11-06). If the target dies in response no
// shield is created, and a shield doesn't follow a card off the battlefield.
#[test]
fn protection_does_not_follow_a_zone_change() {
    for resolves in [false, true] {
        let mut sc = setup(2, &[ward(3)]);
        sc.cards(P0, Zone::Battlefield, &["Plains", "Mountain", "Mountain"]);
        sc.cards(P0, Zone::Hand, &["Test Shell", "Test Doom"]);
        let o = sc.card(P1, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        s.cast("Test Shell").target_object(o).pay();
        if resolves {
            s.pass_all();
            assert_eq!(player_view(&s.st, P1).shields.len(), 1);
        }
        s.cast("Test Doom").target_object(o).pay().pass_all();
        if !resolves {
            s.pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        }
        assert!(player_view(&s.st, P1).shields.is_empty());
    }
}

// CR 608.2h, 615.7 (2026-11-06). Targets, defined recipients, a count
// taken once on resolution and the announced X in a spell's cost.
#[test]
fn counted_shields_and_defined_recipients() {
    let mut sc = setup(
        2,
        &[
            card(
                "Test Shieldkeeper",
                "W",
                "Creature Cleric",
                "PT:1/4\nA:AB$ PreventDamage | Cost$ PayLife<1> | Defined$ Self | Amount$ 1 | SpellDescription$ Text.",
            ),
            card(
                "Test Dome",
                "W",
                "Artifact",
                "A:AB$ PreventDamage | Cost$ T | ValidTgts$ Creature | Amount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature",
            ),
            card(
                "Test Reserve",
                "X W",
                "Instant",
                "A:SP$ PreventDamage | Defined$ You | Amount$ X | SubAbility$ More | SpellDescription$ Text.\nSVar:X:Count$xPaid\nSVar:More:DB$ Draw | NumCards$ 1",
            ),
        ],
    );
    let sentry = sc.card(P0, Zone::Battlefield, "Test Shieldkeeper");
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Dome",
            "Plains",
            "Plains",
            "Plains",
            "Mountain",
            "Forest",
        ],
    );
    sc.cards(P0, Zone::Hand, &["Test Shock", "Test Reserve", "Test Elf"]);
    let golem = sc.card(P1, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    s.activate("Test Shieldkeeper").pass_all();
    s.cast("Test Shock").target_object(sentry).pay().pass_all();
    assert_eq!(s.st.object(sentry).damage_marked, 1);
    assert_eq!(life(&s, P0), 19);
    s.activate("Test Dome").target_object(golem).pass_all();
    s.cast("Test Elf").pay().pass_all();
    s.cast("Test Reserve").x(2).pay().pass_all();
    let view = player_view(&s.st, P0);
    assert_eq!(view.hand.len(), 1, "the chained draw");
    assert_eq!(view.shields.len(), 2);
    assert_eq!(view.shields[0].target, Target::Object(golem));
    assert_eq!(view.shields[1].target, Target::Player(P0));
    assert!(view.shields.iter().all(|sh| sh.remaining == 2));
}

fn incoming(n: u32, extra: &[String]) -> (Script, Vec<ObjectId>) {
    let mut cards = vec![
        ward(n),
        card("Test Leech", "B", "Creature Leech", "PT:2/2\nK:Lifelink"),
    ];
    cards.extend_from_slice(extra);
    let mut sc = setup(2, &cards);
    let attackers = sc.cards(P0, Zone::Battlefield, &["Test Golem", "Test Leech"]);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P0, Zone::Hand, "Test Shell");
    for script in extra {
        sc.card(
            P1,
            Zone::Battlefield,
            script
                .lines()
                .next()
                .unwrap()
                .strip_prefix("Name:")
                .unwrap(),
        );
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Shell").target_player(P1).pay().pass_all();
    attack(&mut s);
    pass_until(&mut s, |s| {
        s.kind() != ChoiceKind::Priority || s.st.turn.step == Step::PostcombatMain
    });
    (s, attackers)
}

// CR 510.2, 615.7 (2026-11-06). Prevent either source or a point of each.
// Exercise both agents, public/private views and save/load at the new suspension.
#[test]
fn the_player_allocates_prevention_among_simultaneous_sources() {
    for n in 0..=2 {
        let (mut s, attackers) = incoming(2, &[]);
        let view = player_view(&s.st, P1);
        let id = view.shields[0].id;
        assert_eq!(s.who(), P1);
        assert_eq!(
            s.kind(),
            ChoiceKind::PreventDamage {
                target: DamageTarget::Player(P1),
                shield: Some(id)
            }
        );
        assert_eq!(
            s.decision().prim,
            Primitive::Allocate {
                total: 2,
                per_min: vec![0, 0],
                per_max: vec![2, 2]
            }
        );
        for (o, source) in s.options().iter().zip(attackers) {
            assert_eq!(
                o,
                &OptionDesc::DamageSource {
                    source,
                    amount: 2,
                    replacement: None
                }
            );
        }
        let public = seat_view(&s.st, Seat::Spectator);
        assert_eq!(public.waiting, Some((P1, s.kind())));
        assert!(public.decision.is_none());
        assert_eq!(view.decision.as_ref(), Some(s.decision()));
        let mut ai = ai::HeuristicAgent::new(1, s.st.catalog.clone());
        assert_eq!(
            ai.decide(&view, s.decision()),
            Response::Allocate(vec![0, 2])
        );
        let mut random = ai::RandomAgent::new(1);
        s.decision()
            .validate(&random.decide(&view, s.decision()))
            .unwrap();
        let hash = s.st.state_hash();
        for bad in [vec![0, 1], vec![0, 3], vec![2]] {
            assert!(step(&mut s.st, Response::Allocate(bad)).is_err());
            assert_eq!(s.st.state_hash(), hash);
        }
        let replay = load_json(&save_json(&s.st)).unwrap();
        let mut cloned = s.st.clone();
        let response = Response::Allocate(vec![n, 2 - n]);
        let mut loaded = replay;
        let first = step(&mut cloned, response.clone()).unwrap();
        let second = step(&mut loaded, response.clone()).unwrap();
        assert_eq!(first.truth, second.truth);
        assert_eq!(first.next, second.next);
        s.respond(response);
        assert_eq!(s.st.state_hash(), loaded.state_hash());
        assert_eq!(s.st.state_hash(), cloned.state_hash());
        assert_eq!(life(&s, P1), 18);
        assert_eq!(
            life(&s, P0),
            20 + n as i32,
            "lifelink sees only unprevented damage"
        );
        assert!(player_view(&s.st, P0).shields.is_empty());
    }
    let (s, _) = incoming(5, &[]);
    assert_eq!(
        s.st.turn.step,
        Step::PostcombatMain,
        "all damage fits, no choice"
    );
    assert_eq!(player_view(&s.st, P1).shields[0].remaining, 1);
    assert_eq!((life(&s, P0), life(&s, P1)), (20, 20));
}

// CR 616.1e–f (2026-11-06). A different prevention may be applied first
// to the second source. Applying the shield first may leave nothing for it.
#[test]
fn other_prevention_on_a_later_source_can_go_first() {
    let veil = card(
        "Test Veil",
        "W",
        "Enchantment",
        "R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Creature.Black | ValidTarget$ You | Prevent$ True | Description$ Text.",
    );
    for shield_first in [true, false] {
        let (mut s, attackers) = incoming(2, std::slice::from_ref(&veil));
        assert_eq!(
            s.kind(),
            ChoiceKind::PreventDamage {
                target: DamageTarget::Player(P1),
                shield: None
            }
        );
        assert_eq!(s.who(), P1);
        assert_eq!(s.options().len(), 2);
        if shield_first {
            s.pick("shield", |_, o| matches!(o, OptionDesc::Shield { .. }));
            s.respond(Response::Allocate(vec![0, 2]));
            assert_eq!(life(&s, P1), 18);
        } else {
            s.pick("veil", |_, o| matches!(o, OptionDesc::DamageSource { source, replacement: Some(_), .. } if *source == attackers[1]));
            assert_eq!(life(&s, P1), 20);
        }
        assert_eq!(life(&s, P0), 20);
    }
}

// CR 611.2c, 615.1, 514.2 (2026-11-06). The source can leave as the cost.
// Later arrivals and both damage steps are covered. A separate burn spell isn't.
#[test]
fn fog_lasts_for_the_turn_and_only_prevents_combat_damage() {
    let mut sc = setup(
        2,
        &[
            card(
                "Test Incense",
                "1",
                "Artifact",
                "A:AB$ Fog | Cost$ Sac<1/CARDNAME> | SpellDescription$ Text.",
            ),
            card(
                "Test Swift",
                "R",
                "Creature Warrior",
                "PT:2/2\nK:Haste\nK:Double Strike",
            ),
        ],
    );
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Incense", "Mountain", "Mountain"],
    );
    sc.cards(P0, Zone::Hand, &["Test Swift", "Test Shock"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Incense").pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Incense").is_some());
    assert_eq!(player_view(&s.st, P1).lasting.len(), 1);
    s.cast("Test Swift").pay().pass_all();
    s.cast("Test Shock").target_player(P1).pay().pass_all();
    attack(&mut s);
    pass_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert_eq!(life(&s, P1), 18);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamagePrevented {
                target: DamageTarget::Player(P1),
                amount: 2
            }
        )),
        2
    );
    pass_until(&mut s, |s| s.st.turn.active == P1);
    assert!(player_view(&s.st, P1).lasting.is_empty());
}

// CR 120.9, 603.2c, 615.6 (2026-11-06). One activation, one batch,
// one trigger counting the total actually dealt after prevention.
#[test]
fn damage_to_permanents_and_players_is_one_event() {
    let mut sc = setup(
        3,
        &[
            ward(1),
            card(
                "Test Emitter",
                "R",
                "Creature Warrior",
                "PT:1/4\n\
        A:AB$ DamageAll | Cost$ T | NumDmg$ 2 | ValidCards$ Creature.OppCtrl | ValidPlayers$ Player.Opponent | SpellDescription$ Text.\n\
        T:Mode$ DamageDealtOnce | ValidSource$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$DamageAmount",
            ),
            instant(
                "Test Afterburn",
                "R",
                "DamageAll | ValidPlayers$ Player | ValidCards$ Creature | NumDmg$ 1",
            ),
        ],
    );
    let source = sc.card(P0, Zone::Battlefield, "Test Emitter");
    sc.cards(P0, Zone::Battlefield, &["Plains", "Mountain"]);
    sc.cards(P0, Zone::Hand, &["Test Shell", "Test Afterburn"]);
    let shielded = sc.card(P1, Zone::Battlefield, "Test Golem");
    let other = sc.card(P2, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    s.cast("Test Shell")
        .target_object(shielded)
        .pay()
        .pass_all();
    s.activate("Test Emitter").pass_all();
    assert_eq!(s.st.object(source).damage_marked, 0);
    assert_eq!(s.st.object(shielded).damage_marked, 1);
    assert_eq!(s.st.object(other).damage_marked, 2);
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { source: id, .. } if *id == source)),
        1
    );
    s.pass_all();
    assert_eq!((life(&s, P0), life(&s, P1), life(&s, P2)), (27, 18, 18));
    s.cast("Test Afterburn").pay().pass_all();
    assert_eq!(s.st.object(source).damage_marked, 1);
    assert_eq!(s.st.object(shielded).damage_marked, 2);
    assert!(s.find(P2, Zone::Graveyard, "Test Golem").is_some());
    assert_eq!((life(&s, P0), life(&s, P1), life(&s, P2)), (26, 17, 17));
}

#[test]
fn unimplemented_damage_forms_still_name_their_blocker() {
    for (body, reason) in [
        ("PreventDamage | ValidTgts$ Any", "PreventDamage:no-Amount"),
        (
            "PreventDamage | Amount$ 2 | ValidTgts$ Any | DividedAsYouChoose$ 2",
            "param:PreventDamage.DividedAsYouChoose",
        ),
        (
            "PreventDamage | Amount$ 1 | Defined$ You | CombatDamage$ True",
            "param:PreventDamage.CombatDamage",
        ),
        (
            "PreventDamage | Amount$ 1 | ValidTgts$ Creature | Radiance$ True",
            "param:PreventDamage.Radiance",
        ),
        (
            "PreventDamage | Amount$ 1 | ValidTgts$ Creature | PreventionSubAbility$ More",
            "param:PreventDamage.PreventionSubAbility",
        ),
        ("Fog | ValidSource$ Creature", "param:Fog.ValidSource"),
        (
            "DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | ValidTgts$ Player",
            "param:DamageAll.ValidTgts",
        ),
        (
            "DamageAll | ValidCards$ Creature | ValidPlayers$ Targeted | NumDmg$ 1",
            "param:DamageAll.ValidPlayers=Targeted",
        ),
        (
            "DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | DamageSource$ Targeted",
            "param:DamageAll.DamageSource",
        ),
    ] {
        let blockers = forge_test_blockers(&instant("Test Unknown", "W", body));
        assert!(
            blockers.iter().any(|s| s == reason),
            "{body} blocked by {blockers:?}"
        );
    }
}

// CR 510.2, 615.7 (2026-11-06): a creature's controller gets the
// allocation, even if someone else cast the shield. Deathtouch is
// prevented only by covering the whole hit from that blocker.
#[test]
fn the_permanents_controller_chooses_which_blocker_to_prevent() {
    for (shares, lives) in [(vec![0, 2], true), (vec![1, 1], false)] {
        let mut sc = setup(
            2,
            &[
                ward(2),
                card("Test Thorn", "G", "Creature Snake", "PT:2/4\nK:Deathtouch"),
            ],
        );
        let attacker = sc.card(P0, Zone::Battlefield, "Test Golem");
        sc.cards(
            P1,
            Zone::Battlefield,
            &["Plains", "Test Golem", "Test Thorn"],
        );
        sc.card(P1, Zone::Hand, "Test Shell");
        let mut s = Script::new(sc.build());
        s.pass()
            .cast("Test Shell")
            .target_object(attacker)
            .pay()
            .pass_all();
        attack(&mut s);
        pass_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        while s.kind() == ChoiceKind::DeclareBlockers {
            s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
        }
        pass_until(&mut s, |s| s.kind() == ChoiceKind::AssignCombatDamage);
        s.respond(Response::Allocate(vec![1, 1]));
        assert_eq!(s.who(), P0);
        assert!(
            matches!(s.kind(), ChoiceKind::PreventDamage { target: DamageTarget::Object(o), shield: Some(_) } if o == attacker)
        );
        s.respond(Response::Allocate(shares));
        assert_eq!(s.st.zones.battlefield.contains(&attacker), lives);
    }
}

// CR 608.2 (2026-11-06), D-105. Conditional multi-color mana on a prior
// link belongs entirely to that link. The third resolution alone deals
// the simultaneous damage.
#[test]
fn only_the_selected_link_of_a_resolution_count_chain_happens() {
    let mut sc = setup(
        2,
        &[card(
            "Test Clock",
            "1",
            "Artifact",
            "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
         SVar:Gain:DB$ GainLife | LifeAmount$ 1 | ConditionCheckSVar$ Times | ConditionSVarCompare$ EQ1 | SubAbility$ Mana\n\
         SVar:Mana:DB$ Mana | Produced$ R B U | ConditionCheckSVar$ Times | ConditionSVarCompare$ EQ2 | SubAbility$ Burn\n\
         SVar:Burn:DB$ DamageAll | ValidCards$ Creature.OppCtrl | ValidPlayers$ Opponent | NumDmg$ 1 | ConditionCheckSVar$ Times | ConditionSVarCompare$ EQ3\n\
         SVar:Times:Count$ResolvedThisTurn",
        )],
    );
    sc.card(P0, Zone::Battlefield, "Test Clock");
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc.cards(P0, Zone::Hand, &["Test Elf"; 4]);
    let golem = sc.card(P1, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    for (mana, marked) in [(0, 0), (3, 0), (3, 1), (3, 1)] {
        s.cast("Test Elf").pay().pass_all().pass_all();
        assert_eq!(s.st.player(P0).mana_pool.total(), mana);
        assert_eq!(life(&s, P0), 21);
        assert_eq!(life(&s, P1), 20 - marked as i32);
        assert_eq!(s.st.object(golem).damage_marked, marked);
    }
}

// CR 608.2b, 615.7 (2026-11-06): each recipient of a multi-target
// instruction gets its own shield, including when another target dies.
#[test]
fn independent_shields_are_not_a_divided_amount() {
    for destroy in [false, true] {
        let mut sc = setup(
            2,
            &[instant(
                "Test Twins",
                "W",
                "PreventDamage | ValidTgts$ Creature | Amount$ 3 | TargetMin$ 2 | TargetMax$ 2",
            )],
        );
        sc.cards(P0, Zone::Battlefield, &["Plains", "Mountain", "Mountain"]);
        sc.cards(P0, Zone::Hand, &["Test Twins", "Test Doom"]);
        let pair = sc.cards(P1, Zone::Battlefield, &["Test Golem"; 2]);
        let mut s = Script::new(sc.build());
        s.cast("Test Twins")
            .target_object(pair[0])
            .target_object(pair[1])
            .pay();
        if destroy {
            s.cast("Test Doom").target_object(pair[1]).pay().pass_all();
        }
        s.pass_all();
        let view = player_view(&s.st, P0);
        assert_eq!(view.shields.len(), if destroy { 1 } else { 2 });
        assert!(view.shields.iter().all(|sh| sh.remaining == 3));
        assert_eq!(view.shields[0].target, Target::Object(pair[0]));
    }
}
