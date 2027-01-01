//! D-176. Simultaneous sacrifice and look-back triggers.
//! CR 701.21a, 603.10a, 101.4 in docs/rules-notes/d176-sacrifice.md.
use engine_core::client::Seat;
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FISH: &str = "Test Reed Fish";
const CRAB: &str = "Test Crab Signet";
const ROBOT: &str = "Test Tin Crab";

fn spell(effect: &str) -> String {
    format!("Name:Test Reckoning\nManaCost:U\nTypes:Instant\nA:SP$ {effect}\nOracle:Text.")
}

fn scene(effect: &str, extra: &[&str]) -> Scenario {
    let text = spell(effect);
    let mut cards = vec![
        text.as_str(),
        "Name:Test Reed Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/1\nOracle:",
        "Name:Test Crab Signet\nManaCost:1\nTypes:Artifact\nOracle:",
        "Name:Test Tin Crab\nManaCost:U\nTypes:Artifact Creature Crab\nPT:2/2\nK:Indestructible\nOracle:Indestructible",
    ];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        176,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Zone::Battlefield, &["Island"; 3]);
    sc.card(A, Zone::Hand, "Test Reckoning");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Reckoning")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    s
}

fn pick(s: &mut Script, id: ObjectId) {
    s.pick("chosen card", |_, o| *o == OptionDesc::Card { card: id });
}

fn sacrifices(s: &Script, who: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==who))
}

#[test]
fn cr_701_21a_every_player_sacrifices_all_colored_permanents_including_indestructible() {
    let mut sc = scene(
        "SacrificeAll | ValidCards$ Permanent.nonColorless | SpellDescription$ Text.",
        &[],
    );
    for p in [A, B, C] {
        sc.cards(p, Zone::Battlefield, &[FISH, ROBOT, CRAB]);
    }
    let s = cast(sc);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for p in [A, B, C] {
        assert_eq!(sacrifices(&s, p), 2);
        assert!(s.find(p, Zone::Graveyard, FISH).is_some());
        assert!(s.find(p, Zone::Graveyard, ROBOT).is_some());
        assert!(s.find(p, Zone::Battlefield, CRAB).is_some());
    }
}

#[test]
fn remembers_each_sacrificed_object_once_even_when_it_matches_twice() {
    let mut sc = scene(
        "SacrificeAll | Controller$ You | ValidCards$ Creature.Blue,Artifact | RememberSacrificed$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
        SVar:Draw:DB$ Draw | NumCards$ N | SubAbility$ Clear\n\
        SVar:N:Remembered$Amount\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True",
        &[],
    );
    sc.cards(A, Zone::Battlefield, &[FISH, ROBOT, CRAB]);
    sc.card(B, Zone::Battlefield, ROBOT);
    let s = cast(sc);
    assert_eq!(sacrifices(&s, A), 3);
    assert_eq!(sacrifices(&s, B), 0);
    assert_eq!(s.st.zones.list(Zone::Hand, A).len(), 3);
    assert!(s.find(B, Zone::Battlefield, ROBOT).is_some());
}

#[test]
fn cr_603_10a_current_controller_sacrifices_a_stolen_permanent_which_sees_itself() {
    let aura = "Name:Test Leash\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | GainControl$ You | Description$ Text.\nOracle:Text.";
    let watch = "Name:Test Pilot\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = scene(
        "SacrificeAll | ValidCards$ Creature,Enchantment | SpellDescription$ Text.",
        &[aura, watch],
    );
    let pilot = sc.card(B, Zone::Battlefield, "Test Pilot");
    let leash = sc.card(A, Zone::Battlefield, "Test Leash");
    sc.attach(leash, pilot);
    let mut s = cast(sc);
    assert_eq!(sacrifices(&s, A), 2);
    assert_eq!(sacrifices(&s, B), 0);
    assert!(s.find(B, Zone::Graveyard, "Test Pilot").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_603_2c_a_sacrificed_source_sees_every_sacrifice_in_the_batch() {
    let watch = "Name:Test Witness\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        T:Mode$ Sacrificed | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scene(
        "SacrificeAll | ValidCards$ Creature | SpellDescription$ Text.",
        &[watch],
    );
    sc.card(A, Zone::Battlefield, "Test Witness");
    sc.cards(B, Zone::Battlefield, &[FISH, ROBOT]);
    let mut s = cast(sc);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 3);
    if s.decision().prim == Primitive::Order {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn cr_603_10a_sacrifice_is_independent_of_dying() {
    let watch = "Name:Test Beacon\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ Sacrificed | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 2\n\
        A:AB$ Draw | Cost$ Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let replacement = "Name:Test Mist\nManaCost:U\nTypes:Enchantment\n\
        R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Artifact | ReplaceWith$ Exile | Description$ Text.\n\
        SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
    let mut sc = scene(
        "DestroyAll | ValidCards$ Artifact | SpellDescription$ Text.",
        &[watch, replacement],
    );
    sc.card(A, Zone::Battlefield, "Test Beacon");
    sc.card(B, Zone::Battlefield, "Test Mist");
    sc.card(B, Zone::Battlefield, "Test Beacon");
    let mut s = Script::new(sc.build());
    s.activate("Test Beacon").pay();
    assert!(s.find(A, Zone::Exile, "Test Beacon").is_some());
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.cast("Test Reckoning").pay().pass_all();
    assert!(s.find(B, Zone::Exile, "Test Beacon").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_101_4_public_choices_go_in_turn_order_then_everything_moves_together() {
    let mut sc = scene(
        "Sacrifice | Defined$ Player | SacValid$ Creature.!token | SacMessage$ a nontoken creature | SpellDescription$ Text.",
        &[],
    );
    let first = sc.cards(B, Zone::Battlefield, &[FISH, ROBOT]);
    let second = sc.cards(C, Zone::Battlefield, &[FISH, ROBOT]);
    let last = sc.card(A, Zone::Battlefield, FISH);
    sc.turn(B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass().pass().cast("Test Reckoning").pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    pick(&mut s, first[1]);
    assert_eq!(s.who(), C);
    assert_eq!(
        seat_view(&s.st, Seat::Player(C)).public_choices,
        [(B, vec![first[1]])]
    );
    pick(&mut s, second[0]);
    assert_eq!(s.who(), A);
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        [(B, vec![first[1]]), (C, vec![second[0]])]
    );
    for id in [first[1], second[0], last] {
        assert!(s.st.objects.contains_key(&id));
    }
    pick(&mut s, last);
    assert!(seat_view(&s.st, Seat::Spectator).public_choices.is_empty());
    for p in [A, B, C] {
        assert_eq!(sacrifices(&s, p), 1);
    }
}

#[test]
fn cr_101_4a_discard_choices_stay_hidden() {
    let mut sc = scene(
        "Discard | Defined$ Player | NumCards$ 1 | Mode$ TgtChoose | SpellDescription$ Text.",
        &[],
    );
    let a = sc.card(A, Zone::Hand, FISH);
    sc.card(B, Zone::Hand, ROBOT);
    let mut s = cast(sc);
    pick(&mut s, a);
    assert_eq!(s.who(), B);
    assert!(seat_view(&s.st, Seat::Player(B)).public_choices.is_empty());
    assert!(seat_view(&s.st, Seat::Spectator).public_choices.is_empty());
}

#[test]
fn cr_608_2d_optional_sacrifices_can_be_zero_or_a_subset_of_disjoint_or_overlapping_filters() {
    for picks in [vec![], vec![0], vec![1, 2], vec![0, 1, 2]] {
        let mut sc = scene(
            "Sacrifice | Defined$ You | SacValid$ Creature.Blue,Artifact | Amount$ X | Optional$ True | RememberSacrificed$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
            SVar:X:Count$Valid Creature.Blue+YouCtrl,Artifact.YouCtrl\n\
            SVar:Draw:DB$ Draw | NumCards$ N | SubAbility$ Clear\n\
            SVar:N:Remembered$Amount\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True",
            &[],
        );
        sc.cards(A, Zone::Battlefield, &[FISH, ROBOT, CRAB]);
        sc.card(B, Zone::Battlefield, FISH);
        let mut s = cast(sc);
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
        assert_eq!(s.options().len(), 3);
        let n = picks.len();
        s.respond(Response::Pick(picks)).keep_graveyard_order();
        assert_eq!(sacrifices(&s, A), n);
        assert_eq!(s.st.zones.list(Zone::Hand, A).len(), n);
    }
}

#[test]
fn cr_609_3_only_the_targeted_player_sacrifices_as_many_as_possible() {
    let mut sc = scene(
        "Sacrifice | ValidTgts$ Player | SacValid$ Creature.Blue,Artifact | Amount$ 4 | SpellDescription$ Text.",
        &[],
    );
    sc.cards(B, Zone::Battlefield, &[FISH, ROBOT]);
    sc.card(C, Zone::Battlefield, FISH);
    let mut s = Script::new(sc.build());
    s.cast("Test Reckoning").target_player(B).pay().pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(sacrifices(&s, B), 2);
    assert_eq!(sacrifices(&s, C), 0);
}

#[test]
fn cr_400_7j_a_later_instruction_returns_only_cards_exiled_before_the_sacrifice() {
    let mut sc = scene(
        "ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Sweep | SpellDescription$ Text.\n\
        SVar:Sweep:DB$ SacrificeAll | ValidCards$ Creature | SubAbility$ Return\n\
        SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clear\n\
        SVar:Clear:DB$ Cleanup | ClearRemembered$ True",
        &[],
    );
    for p in [A, B, C] {
        sc.card(p, Zone::Graveyard, FISH);
        sc.card(p, Zone::Battlefield, ROBOT);
    }
    let s = cast(sc);
    for p in [A, B, C] {
        assert!(s.find(p, Zone::Battlefield, FISH).is_some());
        assert!(s.find(p, Zone::Graveyard, ROBOT).is_some());
    }
}

#[test]
fn sacrifice_options_and_other_shapes_are_checked_strictly() {
    for fields in [
        "SacrificeAll | ValidCards$ Creature | ImprintSacrificed$ True",
        "SacrificeAll | ValidCards$ Creature | Defined$ Self",
        "SacrificeAll | ValidCards$ Creature.YouCtrl | Controller$ Opponent",
        "SacrificeAll | ValidCards$ Creature | ValidTgts$ Player",
        "SacrificeAll | ValidCards$ Creature | Optional$ True",
        "SacrificeAll | Defined$ Enchanted",
        "SacrificeAll | Defined$ Remembered",
        "SacrificeAll | Defined$ DelayTriggerRememberedLKI | Controller$ You",
        "SacrificeAll | Controller$ Targeted",
        "Sacrifice | SacValid$ Creature | ChangeNum$ 2",
        "Sacrifice | ValidTgts$ Player,Creature | SacValid$ Creature | Optional$ True",
        "Sacrifice | SacValid$ Creature | Optional$ False",
        "Sacrifice | SacValid$ Creature | Optional$ True | StrictAmount$ True",
        "Sacrifice | SacValid$ Creature | Destroy$ True",
        "Sacrifice | SacValid$ Creature | Random$ True",
        "Sacrifice | SacValid$ Creature | ValidCard$ Card.Self",
    ] {
        assert!(!forge_test_blockers(&spell(fields)).is_empty(), "{fields}");
    }
}

#[test]
fn cr_603_12_another_target_excludes_the_card_the_sacrificed_source_became() {
    use engine_core::stack::Target;
    let source = "Name:Test Keel\nManaCost:U\nTypes:Artifact\n\
        A:AB$ Mill | Cost$ T | NumCards$ 1 | Defined$ You | SubAbility$ Pay | SpellDescription$ Text.\n\
        SVar:Pay:DB$ Sacrifice | SacValid$ Self | Optional$ True | RememberSacrificed$ True | SubAbility$ Check\n\
        SVar:Check:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | Execute$ Raise | SubAbility$ Clear | TriggerDescription$ Text.\n\
        SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Permanent.Other+YouCtrl\n\
        SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    for accept in [true, false] {
        let mut sc = scene(
            "DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
            &[source],
        );
        sc.card(A, Zone::Battlefield, "Test Keel");
        let other = sc.card(A, Zone::Graveyard, "Test Keel");
        let mut s = Script::new(sc.build());
        s.activate("Test Keel").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("sacrifice", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        if accept {
            let new =
                s.st.zones
                    .list(Zone::Graveyard, A)
                    .iter()
                    .copied()
                    .find(|&id| id != other && s.name(id) == "Test Keel")
                    .unwrap();
            assert!(!s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Object(new)
                }));
            s.target_object(other).pass_all();
            assert!(s.find(A, Zone::Hand, "Test Keel").is_some());
            assert!(s.st.objects.contains_key(&new));
        } else {
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Zone::Battlefield, "Test Keel").is_some());
        }
    }
}

#[test]
fn cr_701_21a_the_host_is_sacrificed_by_its_own_controller() {
    for restrict in ["", " | Controller$ You"] {
        let aura = format!(
            "Name:Test Barnacles\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
            A:AB$ SacrificeAll | Cost$ U | Defined$ Enchanted{restrict} | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scene(
            "DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
            &[&aura],
        );
        let barnacles = sc.card(A, Zone::Battlefield, "Test Barnacles");
        let bird = sc.card(B, Zone::Battlefield, FISH);
        sc.attach(barnacles, bird);
        let mut s = Script::new(sc.build());
        s.activate("Test Barnacles").pay().pass_all();
        assert_eq!(sacrifices(&s, B), usize::from(restrict.is_empty()));
        assert_eq!(s.st.objects.contains_key(&bird), !restrict.is_empty());
        assert_eq!(sacrifices(&s, A), 0);
    }
}

#[test]
fn cr_701_21a_you_cannot_sacrifice_a_source_an_opponent_gained_control_of() {
    let body = "Name:Test Diver\nManaCost:U\nTypes:Creature Fish\nPT:1/2\n\
        A:AB$ SacrificeAll | Cost$ U | Defined$ Self | Controller$ You | SpellDescription$ Text.\nOracle:Text.";
    let steal = "Name:Test Theft\nManaCost:U\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(
        "DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
        &[body, steal],
    );
    let diver = sc.card(A, Zone::Battlefield, "Test Diver");
    sc.card(B, Zone::Battlefield, "Island");
    sc.card(B, Zone::Hand, "Test Theft");
    let mut s = Script::new(sc.build());
    s.activate("Test Diver")
        .pay()
        .pass()
        .cast("Test Theft")
        .target_object(diver)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, diver), B);
    assert_eq!(sacrifices(&s, B), 0);
    assert_eq!(sacrifices(&s, A), 0);
}

#[test]
fn optional_amount_has_a_real_cap_when_the_count_is_a_different_filter() {
    let mut sc = scene(
        "Sacrifice | SacValid$ Creature | Amount$ N | Optional$ True | SpellDescription$ Text.\n\
        SVar:N:Count$Valid Artifact.YouCtrl",
        &[],
    );
    sc.cards(A, Zone::Battlefield, &[ROBOT, FISH, FISH]);
    let mut s = cast(sc);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.respond(Response::Pick(vec![2]));
    assert_eq!(sacrifices(&s, A), 1);
}

// D-1356. Opponents can pay separately before the count is known.
const DUE: &str = "Name:Test Quay Due\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:DB$ Sacrifice | Defined$ Opponent | SacValid$ Creature.!token | RememberSacrificed$ True | Optional$ True | SubAbility$ Loss\n\
SVar:Loss:DB$ LoseLife | Defined$ OppNonRememberedController | LifeAmount$ Count | SubAbility$ End\n\
SVar:Count:SVar$Cards/Times.3\nSVar:Cards:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SHORE: &str = "Name:Test Quay Shore\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Quay Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/2\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const EXIT: &str = "Name:Test Quay Exit\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Send | Description$ Text.\nSVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn dues() -> Scenario {
    let mut sc = scene(
        "GainLife | LifeAmount$ 1 | SpellDescription$ Text.",
        &[DUE, SHORE, WALL, EXIT],
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Zone::Battlefield, "Test Quay Due");
    sc.cards(
        A,
        Zone::Graveyard,
        &["Test Quay Shore", "Test Reckoning", ROBOT],
    );
    sc.card(B, Zone::Graveyard, "Test Quay Shore");
    sc
}
#[test]
fn only_nonpayers_lose_life_after_all_public_sacrifices() {
    for (pay, replaced) in [(true, false), (false, false), (true, true)] {
        let mut sc = dues();
        let b = sc.card(B, Zone::Battlefield, ROBOT);
        sc.card(B, Zone::Battlefield, "Test Quay Wall");
        let c = sc.card(C, Zone::Battlefield, FISH);
        if replaced {
            sc.card(A, Zone::Battlefield, "Test Quay Exit");
        }
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(
            s.st.card_def(s.find(A, Zone::Battlefield, "Test Quay Due").unwrap()),
        )
        .join(" ");
        assert!(
            text.contains("each opponent may sacrifice a nontoken creature")
                && text.contains("in your graveyard"),
            "{text}"
        );
        s.pass_all().pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
        pick(&mut s, b);
        assert_eq!(s.who(), C);
        assert_eq!(
            seat_view(&s.st, Seat::Spectator).public_choices,
            [(B, vec![b])]
        );
        assert_eq!(sacrifices(&s, B), 0);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            if pay {
                pick(game, c);
            } else {
                game.respond(Response::Pick(vec![]));
            }
            assert_eq!(game.st.player(A).life, 40);
            assert_eq!(game.st.player(B).life, 40);
            assert_eq!(game.st.player(C).life, if pay { 40 } else { 34 });
            assert!(
                game.find(
                    B,
                    if replaced {
                        Zone::Exile
                    } else {
                        Zone::Graveyard
                    },
                    ROBOT
                )
                .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_stolen_manifested_spell_is_counted_after_payment_even_if_the_other_player_cannot_pay() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = dues();
    let source = sc.card(B, Zone::Battlefield, CRAB);
    let card = sc.card(A, Zone::Battlefield, "Test Reckoning");
    sc.card(C, Zone::Battlefield, "Test Quay Wall");
    let mut st = sc.build();
    execute(
        &mut st,
        GameAction::FaceDown {
            object: card,
            how: card_model::FaceDown::Manifest,
        },
    );
    let definition = st.object(source).card;
    execute(
        &mut st,
        GameAction::AddContinuous {
            source,
            controller: B,
            affected: vec![card],
            effects: vec![card_model::ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card: definition,
        },
    );
    let mut s = Script::new(st);
    s.pass_all().pass_all();
    assert_eq!(s.who(), B);
    pick(&mut s, card);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 31);
}
#[test]
fn mismatched_opponents_and_follow_ups_stay_blocked() {
    for (from, to) in [
        ("Optional$ True", "Optional$ False"),
        ("OppNonRememberedController", "OppNonRememberedOwner"),
        ("Defined$ Opponent", "Defined$ Player"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let bad = DUE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1476. The controller of the resolving spell or ability matters, not
// the owner of the permanent or the player currently making a decision.
const HARBOR: &str = "Name:Test Inner Harbor\nManaCost:U\nTypes:Enchantment\nS:Mode$ CantSacrifice | ValidCard$ Card.YouCtrl | ValidCause$ SpellAbility.OppCtrl | ForCost$ False | Description$ Text.\nOracle:Text.";
const SAFE: &str = "Test Inner Harbor";

#[test]
fn opposing_sacrifice_all_cannot_remove_the_protection_or_its_neighbors() {
    let mut sc = scene(
        "SacrificeAll | ValidCards$ Permanent.nonColorless | SpellDescription$ Text.",
        &[HARBOR],
    );
    sc.card(A, Zone::Battlefield, SAFE);
    let source = sc.card(B, Zone::Battlefield, SAFE);
    for p in [A, B, C] {
        sc.cards(p, Zone::Battlefield, &[FISH, ROBOT]);
    }
    let s = cast(sc);
    assert_eq!([A, B, C].map(|p| sacrifices(&s, p)), [3, 0, 2]);
    assert_eq!(s.find(B, Zone::Battlefield, SAFE), Some(source));
    for n in [FISH, ROBOT] {
        assert!(s.find(B, Zone::Battlefield, n).is_some());
    }
    assert!(
        card_model::describe::rules_text(s.st.card_def(source))
            .join(" ")
            .contains("opponents control can't cause you to sacrifice")
    );
}

#[test]
fn opposing_sacrifice_skips_the_protected_player_in_turn_order() {
    let mut sc = scene(
        "Sacrifice | Defined$ Player | SacValid$ Creature.!token | SacMessage$ a nontoken creature | SpellDescription$ Text.",
        &[HARBOR],
    );
    for p in [A, B] {
        sc.card(p, Zone::Battlefield, SAFE);
    }
    let [a, _, c] = [A, B, C].map(|p| sc.cards(p, Zone::Battlefield, &[FISH, ROBOT])[0]);
    let mut s = cast(sc);
    assert_eq!(s.who(), A);
    pick(&mut s, a);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, C));
    assert!(s.st.objects.contains_key(&a));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        pick(game, c);
        assert!(game.find(B, Zone::Battlefield, FISH).is_some());
        assert!(game.find(B, Zone::Battlefield, ROBOT).is_some());
        assert!(game.find(A, Zone::Graveyard, FISH).is_some());
        assert!(game.find(C, Zone::Graveyard, FISH).is_some());
    }
}

#[test]
fn impossible_optional_sacrifice_does_not_cancel_the_alternative() {
    let mut sc = scene(
        "GainLife | LifeAmount$ 1 | SpellDescription$ Text.",
        &[DUE, SHORE, HARBOR],
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Zone::Battlefield, "Test Quay Due");
    sc.card(A, Zone::Graveyard, "Test Quay Shore");
    sc.cards(B, Zone::Battlefield, &[SAFE, FISH]);
    let c = sc.card(C, Zone::Battlefield, ROBOT);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Sacrifice));
    pick(&mut s, c);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!([B, C].map(|p| sacrifices(&s, p)), [0, 1]);
}

#[test]
fn activation_cost_is_payable_and_the_protected_player_is_still_a_legal_target() {
    const ALTAR: &str = "Name:Test Little Altar\nManaCost:1\nTypes:Artifact\nA:AB$ Sacrifice | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | SacValid$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(
        "GainLife | LifeAmount$ 1 | SpellDescription$ Text.",
        &[HARBOR, ALTAR],
    );
    sc.cards(A, Zone::Battlefield, &[SAFE, "Test Little Altar"]);
    sc.cards(B, Zone::Battlefield, &[SAFE, FISH]);
    let mut s = Script::new(sc.build());
    s.activate("Test Little Altar")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!([A, B].map(|p| sacrifices(&s, p)), [1, 0]);
    assert!(s.find(B, Zone::Battlefield, FISH).is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Little Altar").is_some());
}

#[test]
fn unsupported_sacrifice_prohibitions_do_not_turn_into_blanket_protection() {
    for bad in [
        HARBOR.replace("ForCost$ False", "ForCost$ True"),
        HARBOR.replace("SpellAbility.OppCtrl", "SpellAbility.YouCtrl"),
        HARBOR.replace("Card.YouCtrl", "Creature.YouCtrl"),
        HARBOR.replace("ForCost$ False", "ForCost$ False | ActiveZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
