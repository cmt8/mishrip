//! D-214. Invented scripts. See docs/rules-notes/d214-damage-history.md.
use card_model::{CounterKind, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::events::DamageTarget;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const UNIT: &str = "Name:Test Dusk Guard\nManaCost:0\nTypes:Creature Golem\nPT:2/3\nOracle:";
const PING: &str = "Name:Test Dusk Pulse\nManaCost:0\nTypes:Creature Archer\nPT:1/2\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Dusk Ward\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Dusk Strike\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Dusk Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HURT: &str = "Name:Test Dusk Finish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.wasDealtDamageThisTurn | SpellDescription$ Text.\nOracle:Text.";
const SENDER: &str = "Name:Test Dusk Catch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.dealtDamageThisTurn | SpellDescription$ Text.\nOracle:Text.";
const YOU: &str = "Name:Test Dusk Justice\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.dealtDamageToYouThisTurn | SpellDescription$ Text.\nOracle:Text.";

fn game(extra: &[&str]) -> Scenario {
    let mut cards = vec![UNIT, PING, WARD, HIT, BACK, HURT, SENDER, YOU];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &cards,
            &[(
                "test_dusk_fly",
                "Name:Test Dusk Fly\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:",
            )],
        ),
        214,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn targets(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

fn next(s: &mut Script) {
    for _ in 0..120 {
        if s.st.turn.active == B
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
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
    panic!("unreached upkeep")
}

// D-1865. Count actual damage rather than the remaining marks.
const HIVE: &str = "Name:Test Dusk Hive\nManaCost:2\nTypes:Creature Insect\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Flies | TriggerDescription$ Text.\n\
SVar:Flies:DB$ Token | TokenAmount$ X | TokenScript$ test_dusk_fly | TokenOwner$ You\n\
SVar:X:Count$TotalDamageReceivedThisTurn\nOracle:Text.";
const EMBER: &str = "Name:Test Dusk Ember\nManaCost:2\nTypes:Creature Elemental\nPT:2/3\n\
A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | CheckOnTriggeredCard$ X GE4 | Execute$ Refill | TriggerDescription$ Text.\n\
SVar:Refill:DB$ Draw | NumCards$ 3\nSVar:X:Count$TotalDamageReceivedThisTurn\nOracle:Text.";

#[test]
fn cr_120_3_total_damage_combines_wither_and_ordinary_hits_after_prevention() {
    for prevent in [true, false] {
        let rust = PING
            .replace("Test Dusk Pulse", "Test Dusk Rust")
            .replace("PT:1/2", "PT:1/2\nK:Wither");
        let mut sc = game(&[HIVE, &rust]);
        sc.card(A, Battlefield, "Test Dusk Rust");
        let hive = sc.card(B, Battlefield, "Test Dusk Hive");
        sc.cards(A, Hand, &["Test Dusk Ward", "Test Dusk Strike"]);
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(hive)).join(" ");
        assert!(words.contains("damage dealt to it this turn"), "{words}");
        s.activate("Test Dusk Rust").target_object(hive).pass_all();
        assert_eq!(s.st.object(hive).damage_marked, 0);
        assert_eq!(
            s.st.object(hive)
                .damage_history
                .as_ref()
                .unwrap()
                .amount_received_this_turn,
            1
        );
        if prevent {
            s.cast("Test Dusk Ward")
                .target_object(hive)
                .pay()
                .pass_all();
        }
        s.cast("Test Dusk Strike")
            .target_object(hive)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            let flies =
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == "Test Dusk Fly")
                    .count();
            assert_eq!(flies, if prevent { 3 } else { 4 });
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn cr_603_4_both_damage_threshold_checks_use_the_turn_of_death() {
    for previous in [false, true] {
        let mut sc = game(&[EMBER]);
        let source = sc.card(A, Battlefield, "Test Dusk Ember");
        sc.card(A, Battlefield, "Test Dusk Pulse");
        sc.card(if previous { B } else { A }, Hand, "Test Dusk Strike");
        let mut s = Script::new(sc.build());
        s.activate("Test Dusk Ember").target_player(C).pass_all();
        s.activate("Test Dusk Pulse")
            .target_object(source)
            .pass_all();
        if previous {
            next(&mut s);
            let h = s.st.object(source).damage_history.as_ref().unwrap();
            assert!(h.ever_dealt && !h.received_this_turn);
            assert_eq!(h.amount_received_this_turn, 0);
        }
        s.cast("Test Dusk Strike")
            .target_object(source)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!previous));
        if !previous {
            s.pass_all();
            assert_eq!(s.count(|e| matches!(e, engine_core::Event::Drew { .. })), 3);
        }
    }
}

#[test]
fn unsupported_damage_thresholds_and_other_objects_stay_blocked() {
    assert!(forge_test_blockers(EMBER).is_empty());
    for bad in [
        EMBER.replace("Card.Self", "Creature"),
        EMBER.replace("GE4", "LE4"),
        EMBER.replace("X GE4", "Y GE4"),
        EMBER.replace("Count$TotalDamageReceivedThisTurn", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_120_3d_history_survives_wither_and_separates_source_and_receiver() {
    let mut sc = game(&[
        "Name:Test Dusk Rust\nManaCost:0\nTypes:Creature Archer\nPT:1/2\nK:Wither\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Wither",
    ]);
    let source = sc.card(A, Battlefield, "Test Dusk Rust");
    let target = sc.card(B, Battlefield, "Test Dusk Guard");
    sc.card(C, Battlefield, "Test Dusk Guard");
    sc.cards(A, Hand, &["Test Dusk Catch", "Test Dusk Finish"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Dusk Finish") && !s.can_cast("Test Dusk Catch"));
    s.activate("Test Dusk Rust")
        .target_object(target)
        .pass_all();
    assert_eq!(s.st.object(target).damage_marked, 0);
    assert_eq!(s.st.object(target).counters_of(CounterKind::MinusOne), 1);
    let public = player_view(&s.st, C);
    assert!(public.battlefield.iter().any(|o| {
        o.id == target
            && o.damage_history
                .as_ref()
                .is_some_and(|h| h.received_this_turn)
    }));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast("Test Dusk Finish");
    assert_eq!(targets(&s), vec![target]);
    s.target_object(target).pass_all().cast("Test Dusk Catch");
    assert_eq!(targets(&s), vec![source]);
    s.target_object(source).pass_all();
    assert!(s.find(A, Graveyard, "Test Dusk Rust").is_some());
}

#[test]
fn cr_615_6_prevention_and_zero_damage_create_no_history() {
    let mut sc = game(&[]);
    let source = sc.card(A, Battlefield, "Test Dusk Pulse");
    let target = sc.card(B, Battlefield, "Test Dusk Guard");
    sc.cards(
        A,
        Hand,
        &["Test Dusk Ward", "Test Dusk Catch", "Test Dusk Finish"],
    );
    let mut st = sc.build();
    execute(
        &mut st,
        GameAction::Damage {
            source,
            target: DamageTarget::Object(target),
            amount: 0,
            combat: false,
            deathtouch: false,
            infect: false,
            wither: false,
        },
    );
    let mut s = Script::new(st);
    s.cast("Test Dusk Ward").target_object(target).pass_all();
    s.activate("Test Dusk Pulse")
        .target_object(target)
        .pass_all();
    assert!(s.st.object(target).damage_history.is_none());
    assert!(s.st.object(source).damage_history.is_none());
    assert!(!s.can_cast("Test Dusk Finish") && !s.can_cast("Test Dusk Catch"));
}

#[test]
fn cr_701_19_regeneration_removes_marks_but_not_the_event() {
    let mut sc = game(&[]);
    let id = sc.card(A, Battlefield, "Test Dusk Guard");
    sc.cards(
        A,
        Hand,
        &["Test Dusk Strike", "Test Dusk Return", "Test Dusk Finish"],
    );
    let mut st = sc.build();
    execute(&mut st, GameAction::AddRegenerationShield { object: id });
    let mut s = Script::new(st);
    s.cast("Test Dusk Strike").target_object(id).pass_all();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert!(s.can_cast("Test Dusk Finish"));
    s.cast("Test Dusk Return").target_object(id).pass_all();
    s.cast("Test Dusk Guard").pass_all();
    let fresh = s.find(A, Battlefield, "Test Dusk Guard").unwrap();
    assert_ne!(fresh, id);
    assert!(s.st.object(fresh).damage_history.is_none());
    assert!(!s.can_cast("Test Dusk Finish"));
}

#[test]
fn cr_120_4_damaged_players_are_specific_and_turn_history_expires() {
    let mut sc = game(&[]);
    let source = sc.card(A, Battlefield, "Test Dusk Pulse");
    sc.card(A, Hand, "Test Dusk Justice");
    sc.card(B, Hand, "Test Dusk Justice");
    sc.card(C, Hand, "Test Dusk Justice");
    let mut s = Script::new(sc.build());
    s.activate("Test Dusk Pulse").target_player(C).pass_all();
    assert!(!s.can_cast("Test Dusk Justice"));
    s.pass();
    assert!(!s.can_cast("Test Dusk Justice"));
    s.pass();
    assert!(s.can_cast("Test Dusk Justice"));
    next(&mut s);
    s.pass();
    assert_eq!(s.who(), C);
    assert!(!s.can_cast("Test Dusk Justice"));
    let h = s.st.object(source).damage_history.as_ref().unwrap();
    assert!(h.ever_dealt && !h.dealt_this_turn && h.players_this_turn.is_empty());
}

#[test]
fn cr_611_3a_ever_dealt_is_a_property_of_the_object_across_turns() {
    let mut sc = game(&[
        "Name:Test Dusk Knight\nManaCost:0\nTypes:Creature Knight\nPT:2/2\nS:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.!dealtDamagetoAny | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.",
    ]);
    let id = sc.card(A, Battlefield, "Test Dusk Knight");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, id).has(Keyword::Hexproof));
    while s.kind() == ChoiceKind::Priority {
        s.pass();
    }
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    next(&mut s);
    assert_eq!(s.st.player(B).life, 38);
    assert!(!chars(&s.st, id).has(Keyword::Hexproof));
}

#[test]
fn cr_608_2h_last_known_damage_history_of_a_destroyed_target() {
    for hurt in [true, false] {
        let mut sc = game(&[
            "Name:Test Dusk Price\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Draw | SpellDescription$ Text.\nSVar:Draw:DB$ Draw | NumCards$ 2 | Defined$ TargetedController | ConditionDefined$ Targeted | ConditionPresent$ Card.!wasDealtDamageThisTurn\nOracle:Text.",
        ]);
        sc.card(A, Battlefield, "Test Dusk Pulse");
        let target = sc.card(B, Battlefield, "Test Dusk Guard");
        sc.card(A, Hand, "Test Dusk Price");
        let mut s = Script::new(sc.build());
        if hurt {
            s.activate("Test Dusk Pulse")
                .target_object(target)
                .pass_all();
        }
        s.cast("Test Dusk Price").target_object(target).pass_all();
        assert!(s.find(B, Graveyard, "Test Dusk Guard").is_some());
        assert_eq!(s.st.zones.hands[1].len(), if hurt { 0 } else { 2 });
    }
}

#[test]
fn reject_unproven_damage_forms() {
    for test in [
        "wasDealtDamageThisTurn+dealtDamageThisTurn",
        "wasDealtDamageThisTurnExtra",
        "dealtDamageToOppThisTurn+dealtDamageToYouThisTurn",
        "wasDealtDamageThisGameBy Self",
    ] {
        assert!(
            !forge_test_blockers(&HURT.replace("wasDealtDamageThisTurn", test)).is_empty(),
            "{test}"
        );
    }
}

#[test]
fn cr_608_2h_no_optional_target_cannot_pass_a_negative_test() {
    for target in [false, true] {
        let mut sc = game(&[
            "Name:Test Dusk Option\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Draw | SpellDescription$ Text.\nSVar:Draw:DB$ Draw | NumCards$ 1 | ConditionDefined$ Targeted | ConditionPresent$ Card.!wasDealtDamageThisTurn\nOracle:Text.",
        ]);
        let id = sc.card(B, Battlefield, "Test Dusk Guard");
        sc.card(A, Hand, "Test Dusk Option");
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Option");
        if target {
            s.target_object(id);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.object(id).tapped, target);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(target));
    }
}

#[test]
fn cr_608_2c_damage_is_available_to_the_next_instruction() {
    let mut sc = game(&[
        "Name:Test Dusk Sweep\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ Sweep | SpellDescription$ Text.\nSVar:Sweep:DB$ DestroyAll | ValidCards$ Creature.YouDontCtrl+wasDealtDamageThisTurn\nOracle:Text.",
    ]);
    let victim = sc.card(C, Battlefield, "Test Dusk Guard");
    let other = sc.card(B, Battlefield, "Test Dusk Guard");
    sc.card(A, Hand, "Test Dusk Sweep");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Sweep").target_object(victim).pass_all();
    assert!(s.st.zones.battlefield.contains(&other));
    assert!(s.find(C, Graveyard, "Test Dusk Guard").is_some());
}
