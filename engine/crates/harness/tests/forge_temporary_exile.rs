//! D-149. Invented scripts and games. Rules in docs/rules-notes/d149-temporary-exile.md.
use card_model::describe::rules_text;
use engine_core::client::Seat;
use engine_core::layers::controller_of;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn spell(name: &str, body: &str) -> String {
    card(
        name,
        "Instant",
        &format!("A:SP$ {body} | SpellDescription$ Text."),
    )
}

fn cage(name: &str) -> String {
    card(
        name,
        "Artifact",
        "A:AB$ ChangeZone | Cost$ 1 | ValidTgts$ Permanent.nonLand+OppCtrl | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay | SpellDescription$ Text.",
    )
}

fn scenario(extra: &[&str]) -> Scenario {
    let cage = cage("Test Cage");
    let smash = spell("Test Smash", "Destroy | ValidTgts$ Artifact");
    let mut cards = vec![cage.as_str(), smash.as_str()];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &cards,
            &[(
                "g_1_1_test_sapling",
                "Name:Test Sapling Token\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/1\nOracle:",
            )],
        ),
        149,
    );
    for p in [P0, P1, P2] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn hold(s: &mut Script, id: ObjectId) -> ObjectId {
    s.activate("Test Cage").target_object(id).pay().pass_all();
    assert!(!s.st.objects.contains_key(&id));
    *s.st.zones.exile.last().unwrap()
}

fn free(s: &mut Script) {
    s.cast("Test Smash").target("Test Cage").pay().pass_all();
}

// CR 610.3a,b. Losing the source changes only the initial exile. A
// legal target and another independent instruction still matter.
#[test]
fn removal_in_response_to_an_activated_or_triggered_ability() {
    let lock = card(
        "Test Lock",
        "Artifact",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hold | TriggerDescription$ Text.\n\
        SVar:Hold:DB$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay | SubAbility$ Life\n\
        SVar:Life:DB$ GainLife | LifeAmount$ 2",
    );
    let blink = card(
        "Test Recast",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Restore | SpellDescription$ Text.\n\
        SVar:Restore:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
        SVar:Forget:DB$ Cleanup | ClearRemembered$ True",
    );
    for triggered in [false, true] {
        let mut sc = scenario(&[&lock, &blink]);
        let response = if triggered {
            "Test Smash"
        } else {
            "Test Recast"
        };
        let name = if triggered { "Test Lock" } else { "Test Cage" };
        let source = sc.card(
            P0,
            if triggered {
                Zone::Hand
            } else {
                Zone::Battlefield
            },
            name,
        );
        sc.card(P0, Zone::Hand, response);
        let id = sc.card(P1, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(source))
                .join(" ")
                .contains("leaves the battlefield")
        );
        let life = s.st.player(P0).life;
        if triggered {
            s.cast(name).pay().pass_all().target_object(id);
        } else {
            s.activate(name).target_object(id).pay();
        }
        s.cast(response).target(name).pay().pass_all().pass_all();
        if !triggered {
            let reentered = s.find(P0, Zone::Battlefield, name).unwrap();
            assert_ne!(source, reentered);
        }
        assert!(s.st.zones.battlefield.contains(&id));
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.player(P0).life, life + if triggered { 2 } else { 0 });
    }
}

// CR 610.3c, 400.7. The owner's card gets a new identity on both moves.
// Even a spectator can tell which permanent keeps it in exile.
#[test]
fn a_stolen_creature_returns_to_its_owner() {
    let aura = card(
        "Test Leash",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | GainControl$ You | Description$ Text.",
    );
    let mut sc = scenario(&[&aura]);
    let source = sc.card(P0, Zone::Battlefield, "Test Cage");
    let id = sc.card(P0, Zone::Battlefield, "Test Golem");
    let leash = sc.card(P1, Zone::Battlefield, "Test Leash");
    sc.attach(leash, id);
    sc.card(P0, Zone::Hand, "Test Smash");
    let mut s = Script::new(sc.build());
    assert_eq!(controller_of(&s.st, id), P1);
    let old = s.st.object(id).card_instance;
    let ex = hold(&mut s, id);
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).exile[0].exiled_until,
        Some(source)
    );
    assert_eq!(s.st.object(ex).card_instance, old);
    assert!(s.find(P1, Zone::Graveyard, "Test Leash").is_some());
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    free(&mut s);
    assert!(s.st.stack.is_empty());
    let new = s.find(P0, Zone::Battlefield, "Test Golem").unwrap();
    assert!(!s.st.objects.contains_key(&ex));
    assert_ne!(new, id);
    assert_eq!(s.st.object(new).card_instance, old);
    assert_eq!(controller_of(&s.st, new), P0);
    assert_eq!(s.st.object(new).exiled_until, None);
}

// CR 903.9a: the effect can find the commander only if it has stayed in exile.
#[test]
fn commander_owner_chooses_whether_the_return_can_happen() {
    for accept in [false, true] {
        let mut sc = scenario(&[]);
        sc.card(P0, Zone::Battlefield, "Test Cage");
        sc.card(P0, Zone::Hand, "Test Smash");
        let id = sc.commander(P1, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        let ex = hold(&mut s, id);
        assert_eq!(
            (s.who(), s.kind()),
            (P1, ChoiceKind::CommanderToCommandZone)
        );
        s.pick("commander", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.st.zones.exile.contains(&ex), !accept);
        free(&mut s);
        let zone = if accept {
            Zone::Command
        } else {
            Zone::Battlefield
        };
        let new = s.find(P1, zone, "Test Golem").unwrap();
        assert!(s.st.is_commander(new));
        assert_eq!(s.st.object(new).exiled_until, None);
        assert!(s.st.zones.exile.is_empty());
    }
}

// CR 800.4a. The return is a one-shot effect. It can happen when no
// player could put a trigger of the departed source on the stack.
#[test]
fn departure_of_either_owner() {
    let bolt = spell("Test Finish", "DealDamage | ValidTgts$ Player | NumDmg$ 2");
    for leaving in [P0, P1] {
        let mut sc = scenario(&[&bolt]);
        sc.card(P0, Zone::Battlefield, "Test Cage");
        sc.card(P0, Zone::Hand, "Test Finish");
        sc.life(leaving, 2);
        let id = sc.card(P1, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        hold(&mut s, id);
        s.cast("Test Finish")
            .target_player(leaving)
            .pay()
            .pass_all();
        assert!(!s.st.in_game(leaving));
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(
            s.find(P1, Zone::Battlefield, "Test Golem").is_some(),
            leaving == P0
        );
        assert!(s.st.stack.is_empty());
    }
}

// CR 303.4f–g. The owner attaches a returning Aura without targeting.
// If nothing is legal, the one-shot effect still expires.
#[test]
fn aura_host_choice_and_no_host() {
    let aura = card("Test Pin", "Enchantment Aura", "K:Enchant:Creature");
    let sweep = spell("Test Cull", "DestroyAll | ValidCards$ Creature");
    for empty in [false, true] {
        let mut sc = scenario(&[&aura, &sweep]);
        sc.card(P0, Zone::Battlefield, "Test Cage");
        let mine = sc.card(P0, Zone::Battlefield, "Test Golem");
        let other = sc.card(P2, Zone::Battlefield, "Test Golem");
        let id = sc.card(P1, Zone::Battlefield, "Test Pin");
        sc.attach(id, mine);
        sc.cards(P0, Zone::Hand, &["Test Smash", "Test Cull"]);
        let mut s = Script::new(sc.build());
        let ex = hold(&mut s, id);
        if empty {
            s.cast("Test Cull").pay().pass_all();
        }
        free(&mut s);
        if empty {
            assert!(s.st.zones.exile.contains(&ex));
            assert_eq!(s.st.object(ex).exiled_until, None);
        } else {
            assert_eq!((s.who(), s.kind()), (P1, ChoiceKind::AuraHost));
            assert_eq!(
                s.options(),
                [
                    OptionDesc::Card { card: mine },
                    OptionDesc::Card { card: other }
                ]
            );
            let hash = s.st.state_hash();
            assert!(step(&mut s.st, Response::Pick(vec![2])).is_err());
            assert_eq!(s.st.state_hash(), hash);
            let mut saved = load_json(&save_json(&s.st)).unwrap();
            let start = s.events.len();
            let answer = Response::Pick(vec![1]);
            let out = step(&mut saved, answer.clone()).unwrap();
            s.respond(answer);
            assert_eq!(out.truth, s.events[start..]);
            assert_eq!(saved.state_hash(), s.st.state_hash());
            let new = s.find(P1, Zone::Battlefield, "Test Pin").unwrap();
            assert_eq!(s.st.object(new).attached_to, Some(other));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}

// CR 610.3d and 603.6a. A creature that enters alongside another
// sees that creature enter even if it was the second card exiled.
#[test]
fn simultaneous_departures_produce_simultaneous_returns() {
    let box_two = cage("Test Second Cage");
    let sweep = spell("Test Reset", "DestroyAll | ValidCards$ Artifact");
    let observer = card(
        "Test Reader",
        "Creature Elf",
        "PT:1/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ 1",
    );
    let seed = card("Test Seed", "Creature Plant", "PT:0/0\nK:etbCounter:P1P1:2");
    let mut sc = scenario(&[&box_two, &sweep, &observer, &seed]);
    sc.cards(P0, Zone::Battlefield, &["Test Cage", "Test Second Cage"]);
    sc.card(P0, Zone::Hand, "Test Reset");
    let id = sc.card(P1, Zone::Battlefield, "Test Seed");
    sc.counters(id, card_model::CounterKind::PlusOne, 3);
    let watch = sc.card(P1, Zone::Battlefield, "Test Reader");
    let mut s = Script::new(sc.build());
    let life = s.st.player(P1).life;
    hold(&mut s, id);
    s.activate("Test Second Cage")
        .target_object(watch)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast("Test Reset").pay().pass_all().keep_graveyard_order();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    let new = s.find(P1, Zone::Battlefield, "Test Seed").unwrap();
    assert_eq!(
        s.st.object(new)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
    s.pass_all();
    assert_eq!(s.st.player(P1).life, life + 1);
}

// CR 608.2c. The next instruction of the same spell can destroy
// the returned creature. This doesn't give priority first.
#[test]
fn immediate_return_then_the_next_instruction() {
    let both = spell(
        "Test Smash and Cull",
        "Destroy | ValidTgts$ Artifact | SubAbility$ Cull | SpellDescription$ Text.\nSVar:Cull:DB$ DestroyAll | ValidCards$ Creature",
    );
    let mut sc = scenario(&[&both]);
    sc.card(P0, Zone::Battlefield, "Test Cage");
    sc.card(P0, Zone::Hand, "Test Smash and Cull");
    let id = sc.card(P1, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    hold(&mut s, id);
    s.cast("Test Smash and Cull")
        .target("Test Cage")
        .pay()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(P1, Zone::Graveyard, "Test Golem").is_some());
}

// CR 702.26d: a source phasing out did not leave the battlefield,
// whether the event happens before or after resolution.
#[test]
fn phasing_preserves_the_source_identity() {
    let phase = spell("Test Phase", "Phases | ValidTgts$ Artifact");
    for response in [false, true] {
        let mut sc = scenario(&[&phase]);
        let source = sc.card(P0, Zone::Battlefield, "Test Cage");
        sc.card(P0, Zone::Hand, "Test Phase");
        let id = sc.card(P1, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        s.activate("Test Cage").target_object(id).pay();
        if !response {
            s.pass_all();
        }
        s.cast("Test Phase").target_object(source).pay().pass_all();
        assert_eq!(s.st.object(source).zone, Zone::PhasedOut);
        if response {
            s.pass_all();
        }
        let ex = s.find(P1, Zone::Exile, "Test Golem").unwrap();
        assert_eq!(s.st.object(ex).exiled_until, Some(source));
    }
}

#[test]
fn reject_other_durations_zone_pairs_and_unimplemented_return_abilities() {
    let base = cage("Test Bad");
    for (from, to) in [
        ("UntilHostLeavesPlay", "UntilHostLeavesPlayOrEOT"),
        (
            "UntilHostLeavesPlay",
            "UntilHostLeavesPlay | ReturnAbility$ Gain",
        ),
        (
            "UntilHostLeavesPlay",
            "UntilHostLeavesPlay | ReturnValid$ Creature",
        ),
        (
            "UntilHostLeavesPlay",
            "UntilHostLeavesPlay | ExileFaceDown$ True",
        ),
        ("Destination$ Exile", "Destination$ Hand"),
        ("Origin$ Battlefield", "Origin$ Graveyard"),
        ("ValidTgts$ Permanent.nonLand+OppCtrl", "Defined$ Self"),
        ("ValidTgts$ Permanent.nonLand+OppCtrl", "ValidTgts$ Player"),
        ("Cost$ 1", "Cost$ 1 | ActivationZone$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&base.replace(from, to)).is_empty(),
            "{to}"
        );
    }
    let not_a_permanent = spell(
        "Test Mistake",
        "ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay",
    );
    assert!(!forge_test_blockers(&not_a_permanent).is_empty());
}

// CR 111.8. The token leaves the battlefield and no card is owed.
#[test]
fn a_token_cannot_return() {
    let grow = spell("Test Grow", "Token | TokenScript$ g_1_1_test_sapling");
    let own = cage("Test Own Cage").replace("Permanent.nonLand+OppCtrl", "Creature");
    let mut sc = scenario(&[&own, &grow]);
    sc.card(P0, Zone::Battlefield, "Test Own Cage");
    sc.cards(P0, Zone::Hand, &["Test Grow", "Test Smash"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Grow").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Sapling Token").unwrap();
    s.activate("Test Own Cage")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    s.cast("Test Smash")
        .target("Test Own Cage")
        .pay()
        .pass_all();
    assert!(
        s.find(P0, Zone::Battlefield, "Test Sapling Token")
            .is_none()
    );
}

// CR 712.11: the front face is a sorcery, so even a card that was a
// creature on the battlefield can't return this way.
#[test]
fn instant_or_sorcery_front_faces_stay_in_exile() {
    let modal = "Name:Test Insight\nManaCost:1\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Knower\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
    let own = cage("Test Own Cage").replace("Permanent.nonLand+OppCtrl", "Creature");
    let mut sc = scenario(&[&own, modal]);
    sc.card(P0, Zone::Battlefield, "Test Own Cage");
    sc.cards(P0, Zone::Hand, &["Test Insight", "Test Smash"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Knower").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Knower").unwrap();
    s.activate("Test Own Cage")
        .target_object(id)
        .pay()
        .pass_all();
    let ex = s.find(P0, Zone::Exile, "Test Insight").unwrap();
    s.cast("Test Smash")
        .target("Test Own Cage")
        .pay()
        .pass_all();
    assert_eq!(s.st.object(ex).zone, Zone::Exile);
    assert_eq!(s.st.object(ex).exiled_until, None);
}

// CR 608.2b. Zero targets is legal for "up to", and a vanished
// target in a group doesn't prevent the other from moving.
#[test]
fn up_to_two_and_one_is_illegal() {
    let pair = cage("Test Pair").replace(
        "Permanent.nonLand+OppCtrl",
        "Creature.OppCtrl | TargetMin$ 0 | TargetMax$ 2",
    );
    let remove = spell("Test Cull", "Destroy | ValidTgts$ Creature");
    for empty in [false, true] {
        let mut sc = scenario(&[&pair, &remove]);
        sc.card(P0, Zone::Battlefield, "Test Pair");
        sc.cards(P0, Zone::Hand, &["Test Smash", "Test Cull"]);
        let a = sc.card(P1, Zone::Battlefield, "Test Golem");
        let b = sc.card(P2, Zone::Battlefield, "Test Golem");
        let mut s = Script::new(sc.build());
        s.activate("Test Pair");
        if empty {
            s.respond(Response::Pick(vec![])).pay();
        } else {
            s.target_object(a).target_object(b).pay();
            s.cast("Test Cull").target_object(a).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), usize::from(!empty));
        s.cast("Test Smash").target("Test Pair").pay().pass_all();
        assert!(s.st.zones.exile.is_empty());
        let back = s.find(P2, Zone::Battlefield, "Test Golem").unwrap();
        assert_eq!(back == b, empty);
    }
}

// CR 509.3, 610.3. The subject is the actual blocker, even with shroud.
// A response can remove the blocker before this non-targeted trigger resolves.
#[test]
fn the_blocking_creature_is_not_a_target() {
    let trap = card(
        "Test Catcher",
        "Artifact Creature Golem",
        "PT:3/3\nT:Mode$ AttackerBlockedByCreature | ValidCard$ Card.Self | ValidBlocker$ Creature | Execute$ Catch | TriggerDescription$ Text.\n\
        SVar:Catch:DB$ ChangeZone | Defined$ TriggeredBlockerLKICopy | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay",
    );
    let guard = card("Test Guard", "Creature Cat", "PT:1/1\nK:Shroud");
    let remove = spell("Test Clear", "DestroyAll | ValidCards$ Creature.OppCtrl");
    for response in [false, true] {
        let mut sc = scenario(&[&trap, &guard, &remove]);
        let source = sc.card(P0, Zone::Battlefield, "Test Catcher");
        let id = sc.card(P1, Zone::Battlefield, "Test Guard");
        sc.cards(P0, Zone::Hand, &["Test Smash", "Test Clear"]);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: source,
                defender: P1,
            }
        });
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        s.pick("block", |_, o| {
            *o == OptionDesc::Block {
                attacker: source,
                blocker: id,
            }
        });
        assert_eq!(s.st.stack.len(), 1);
        if response {
            s.cast("Test Clear").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), usize::from(!response));
        s.cast("Test Smash").target_object(source).pay().pass_all();
        let zone = if response {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert!(s.find(P1, zone, "Test Guard").is_some());
    }
}
