//! CR 309 and 727. Each room is a trigger from a distinct dungeon visit.
use card_model::{AbilityId, CounterKind, Keyword, UndercityRoom as Room};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::LossReason,
    layers::chars,
    player_view,
    replacement::Proposed,
    testing::{Scenario, perform_batch},
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hidden Path";
const TAKE: &str = "Name:Test Hidden Path\nManaCost:0\nTypes:Instant\nA:SP$ TakeInitiative | SpellDescription$ Text.\nOracle:Text.";
const MOTH: &str = "Name:Test Cave Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Brave Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Enter | TriggerDescription$ Text.\nSVar:Enter:DB$ TakeInitiative\nOracle:Text.";
const HUSH: &str = "Name:Test Cave Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[
    (
        "c_a_treasure_sac",
        "Name:Test Copper Hoard\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:Text.",
    ),
    (
        "b_4_1_skeleton_menace",
        "Name:Test Bone Guard\nManaCost:no cost\nColors:black\nTypes:Creature Skeleton\nPT:4/1\nK:Menace\nOracle:Text.",
    ),
];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TAKE, MOTH, BIRD, HUSH, WATCH, SCOUT], TOKENS),
        1311,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME; 6]);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn room(s: &Script, p: PlayerId) -> Room {
    s.st.player(p).undercity.expect("in a dungeon").room
}
fn enter(s: &mut Script) {
    assert!(s.st.initiative.is_none());
    s.cast(NAME).pass_all();
    assert_eq!(s.st.initiative, Some(A));
    assert!(s.st.player(A).undercity.is_none());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(room(s, A), Room::SecretEntrance);
    let view = player_view(&s.st, B);
    assert_eq!(view.initiative, Some(A));
    assert_eq!(view.players[A.index()].undercity, s.st.player(A).undercity);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(player_view(&s.st, C).decision.is_none());
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
fn fork(s: &mut Script, next: Room) {
    s.cast(NAME).pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s.pick(
        "room",
        |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(next.name())),
    );
    assert_eq!(room(s, A), next);
}
fn single(s: &mut Script, next: Room) {
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(room(s, A), next);
}
#[test]
fn the_entrance_and_all_branches_use_real_room_triggers() {
    let mut sc = scene();
    let moth = sc.card(A, Battlefield, "Test Cave Moth");
    let mut s = Script::new(sc.build());
    enter(&mut s);
    fork(&mut s, Room::Forge);
    s.target_object(moth).pass_all();
    assert_eq!(s.st.object(moth).counters_of(CounterKind::PlusOne), 2);
    fork(&mut s, Room::Trap);
    s.target_player(C).pass_all();
    assert_eq!(s.st.player(C).life, 35);
    let hand = s.st.zones.hands[A.index()].len();
    single(&mut s, Room::Archives);
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), hand);
    let visit = s.st.player(A).undercity.unwrap();
    single(&mut s, Room::Throne);
    assert_eq!(s.st.player(A).completed_dungeons, 0);
    assert!(s.st.zones.command.contains(&visit.object));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        let before = g.count(|e| matches!(e, Event::Shuffled { player: A }));
        g.pass_all();
        assert!(g.st.player(A).undercity.is_none());
        assert_eq!(g.st.player(A).completed_dungeons, 1);
        assert!(!g.st.objects.contains_key(&visit.object));
        assert_eq!(
            g.count(|e| matches!(e, Event::Shuffled { player: A })),
            before + 1
        );
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn a_branch_without_a_legal_target_still_advances_the_marker() {
    let mut s = Script::new(scene().build());
    enter(&mut s);
    fork(&mut s, Room::Forge);
    assert!(s.st.stack.is_empty());
    fork(&mut s, Room::Arena);
    assert!(s.st.stack.is_empty());
    fork(&mut s, Room::Catacombs);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Bone Guard").is_some());
}
#[test]
fn well_stash_catacombs_and_throne_with_a_creature() {
    let mut sc = scene();
    sc.card(A, Library, "Test Cave Moth");
    let mut s = Script::new(sc.build());
    enter(&mut s);
    fork(&mut s, Room::LostWell);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    s.respond(Response::Pick(vec![]));
    if s.kind() == ChoiceKind::ScryOrder {
        s.respond(Response::Order(vec![0, 1]));
    }
    fork(&mut s, Room::Stash);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Copper Hoard").is_some());
    single(&mut s, Room::Catacombs);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Bone Guard").is_some());
    single(&mut s, Room::Throne);
    s.pass_all();
    if s.kind() == ChoiceKind::ChooseCards {
        s.respond(Response::Pick(vec![0]));
    }
    let id = s.find(A, Battlefield, "Test Cave Moth").unwrap();
    assert!(chars(&s.st, id).has(Keyword::Hexproof));
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
    assert_eq!(s.st.player(A).completed_dungeons, 1);
}
#[test]
fn loss_passes_the_initiative_to_the_active_or_next_player() {
    for (holder, expected) in [(B, A), (A, B)] {
        let mut st = scene().build();
        execute(&mut st, GameAction::TakeInitiative { player: holder });
        perform_batch(
            &mut st,
            vec![Proposed::LoseGame {
                player: holder,
                reason: LossReason::ZeroLife,
            }],
        );
        assert_eq!(st.initiative, Some(expected));
        // CR 800.4d. The departed holder's trigger is discarded
        // when pending triggers are put on the stack.
        let mut s = Script::new(st);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, expected);
        assert!(matches!(
            s.st.stack[0].kind,
            engine_core::stack::StackKind::Ability {
                ability: AbilityId::INITIATIVE_TAKEN,
                ..
            }
        ));
        s.pass_all();
        assert_eq!(room(&s, expected), Room::SecretEntrance);
    }
}

fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..160 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn simultaneous_attackers_transfer_once_and_both_dungeons_remain_independent() {
    let mut sc = scene();
    sc.card(B, Hand, NAME);
    sc.cards(A, Battlefield, &["Test Cave Moth"; 2]);
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pass_all().pass_all().pass_all();
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![]));
    assert_eq!(room(&s, B), Room::SecretEntrance);
    until(&mut s, A, Step::BeginningOfCombat);
    s.pass_all();
    for _ in 0..2 {
        s.pick("attack holder", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    until(&mut s, A, Step::CombatDamage);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    assert_eq!(s.st.stack[0].facts.player, Some(A));
    assert_eq!(s.st.initiative, Some(B));
    s.pass_all();
    assert_eq!(s.st.initiative, Some(A));
    s.pass_all().pass_all().respond(Response::Pick(vec![]));
    assert_ne!(s.st.player(A).undercity, s.st.player(B).undercity);
    until(&mut s, A, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s.pick("forge", |_, o| {
        matches!(o, OptionDesc::Instruction { index: 0, .. })
    });
    assert_eq!(room(&s, A), Room::Forge);
    assert_eq!(room(&s, B), Room::SecretEntrance);
}
#[test]
fn countering_a_room_ability_does_not_reverse_the_visit() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Cave Hush");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    let trigger = s.st.stack[0].id;
    s.pass()
        .cast("Test Cave Hush")
        .target_object(trigger)
        .pass_all();
    assert_eq!(room(&s, A), Room::SecretEntrance);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_new_venture_at_the_bottom_completes_before_the_old_trigger_resolves() {
    let mut s = Script::new(scene().build());
    enter(&mut s);
    fork(&mut s, Room::Forge);
    fork(&mut s, Room::Arena);
    fork(&mut s, Room::Archives);
    s.pass_all();
    single(&mut s, Room::Throne);
    let old = s.st.player(A).undercity.unwrap().object;
    single(&mut s, Room::SecretEntrance);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).completed_dungeons, 1);
    assert_ne!(s.st.player(A).undercity.unwrap().object, old);
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(room(&s, A), Room::SecretEntrance);
    assert_eq!(s.st.player(A).completed_dungeons, 1);
}

const WATCH: &str = "Name:Test Cave Watcher\nManaCost:2\nTypes:Creature Human\nPT:2/2\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Decide | TriggerDescription$ Text.\n\
SVar:Decide:DB$ Branch | BranchConditionSVar$ Visits | TrueSubAbility$ All | FalseSubAbility$ One\n\
SVar:All:DB$ UntapAll | ValidCards$ Creature.YouCtrl\n\
SVar:One:DB$ Untap | UntapExactly$ True | UntapType$ Creature.YouCtrl | Amount$ 1\n\
SVar:Visits:DungeonsCompleted$Amount\nOracle:Text.";
const SCOUT: &str = "Name:Test Tunnel Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckDefinedPlayer$ You.hasInitiative | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | CounterType$ P1P1\nOracle:Text.";

#[test]
fn the_first_untap_is_required_and_uses_only_tapped_creatures_you_control() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Cave Watcher");
    let moths = sc.cards(A, Battlefield, &["Test Cave Moth"; 2]);
    let other = sc.card(C, Battlefield, "Test Cave Moth");
    for &id in moths.iter().chain([&other]) {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    until(&mut s, B, Step::Upkeep);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Untap);
    assert_eq!(s.who(), A);
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 1, max: 1 }
    ));
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "second moth",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==moths[1]),
        );
        assert!(g.st.object(moths[0]).tapped);
        assert!(!g.st.object(moths[1]).tapped);
        assert!(g.st.object(other).tapped);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn dungeon_completion_during_an_upkeep_trigger_changes_its_branch_at_resolution() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Cave Watcher");
    let moths = sc.cards(A, Battlefield, &["Test Cave Moth"; 2]);
    for &id in &moths {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    enter(&mut s);
    fork(&mut s, Room::Forge);
    s.target_object(moths[0]).pass_all();
    fork(&mut s, Room::Trap);
    s.target_player(C).pass_all();
    single(&mut s, Room::Archives);
    s.pass_all();
    until(&mut s, B, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).completed_dungeons, 0);
    s.pass().pass();
    single(&mut s, Room::Throne);
    s.pass_all();
    assert_eq!(s.st.player(A).completed_dungeons, 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(moths.iter().all(|&id| !s.st.object(id).tapped));
}
#[test]
fn an_intervening_if_checks_the_current_holder_twice() {
    for (take, steal) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene();
        let scout = sc.card(A, Battlefield, "Test Tunnel Scout");
        sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        if take {
            enter(&mut s);
        }
        until(&mut s, A, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(take));
        if steal {
            s.pass().cast(NAME).pass_all().pass_all().pass_all();
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.initiative, Some(B));
        }
        if take {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(scout).counters_of(CounterKind::PlusOne),
            u32::from(take && !steal)
        );
    }
}
#[test]
fn conflicting_untap_bounds_and_unsupported_completion_counts_stay_blocked() {
    for input in [
        WATCH.replace("UntapExactly$ True", "UntapExactly$ True | UntapUpTo$ True"),
        WATCH.replace("UntapExactly$ True", "UntapExactly$ False"),
        WATCH.replace(
            "DungeonsCompleted$Amount",
            "DungeonsCompleted$DifferentCardNames",
        ),
        SCOUT.replace("You.hasInitiative", "Opponent.hasInitiative"),
    ] {
        assert!(!harness::forge_test_blockers(&input).is_empty());
    }
}
