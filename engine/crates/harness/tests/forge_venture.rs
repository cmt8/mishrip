//! D-1900. See docs/rules-notes/d1900-venture-dungeons.md.
use card_model::{CounterKind, Dungeon, DungeonRoom as Room, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALK: &str = "Test Cave Walk";
const VENTURE: &str = "Name:Test Cave Walk\nManaCost:0\nTypes:Instant\nA:SP$ Venture | Defined$ You | SpellDescription$ Text.\nOracle:Venture into the dungeon.";
const INIT: &str = "Name:Test Cave Torch\nManaCost:0\nTypes:Instant\nA:SP$ TakeInitiative | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Cave Fox\nManaCost:8\nTypes:Creature Fox\nPT:5/3\nOracle:";
const BOTH: &str =
    "Name:Test Cave Bot\nManaCost:1\nTypes:Artifact Creature Construct\nPT:2/2\nOracle:";
const DRIFT: &str =
    "Name:Test Cave Drift\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:2\nOracle:Dredge 2";
const LIGHT: &str = "Name:Test Cave Glow\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const HUSH: &str = "Name:Test Cave Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[
    (
        "test_cave_zombie",
        "Name:Test Cave Zombie\nManaCost:no cost\nColors:black\nTypes:Creature Zombie\nPT:2/2\nOracle:",
    ),
    (
        "c_a_treasure_sac",
        "Name:Test Cave Gold\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
    ),
    (
        "b_4_1_skeleton_menace",
        "Name:Test Cave Guard\nManaCost:no cost\nColors:black\nTypes:Creature Skeleton\nPT:4/1\nK:Menace\nOracle:Text.",
    ),
    (
        "r_1_1_goblin",
        "Name:Test Cave Scout\nManaCost:no cost\nColors:red\nTypes:Creature Goblin\nPT:1/1\nOracle:",
    ),
    (
        "b_1_1_skeleton",
        "Name:Test Cave Bones\nManaCost:no cost\nColors:black\nTypes:Creature Skeleton\nPT:1/1\nOracle:",
    ),
    (
        "the_atropal",
        "Name:Test Cave Horror\nManaCost:no cost\nColors:black\nTypes:Legendary Creature God Horror\nPT:4/4\nK:Deathtouch\nOracle:Deathtouch",
    ),
];

fn scene() -> Scenario {
    scene_with(&[])
}
fn scene_with(extra: &[&str]) -> Scenario {
    let mut scripts = vec![
        VENTURE, INIT, FOX, BOTH, DRIFT, LIGHT, HUSH, SPLIT, GUARD, OUT,
    ];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&scripts, TOKENS),
        1900,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[WALK; 10]);
    sc.card(A, Hand, "Test Cave Torch");
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
    }
    sc
}
fn current(s: &Script) -> Room {
    s.st.player(A).undercity.unwrap().room
}
fn walk(s: &mut Script, room: Room) {
    s.cast(WALK).pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseOne { .. }) {
        assert!(player_view(&s.st, B).decision.is_none());
        let name = if room == room.dungeon().entrance() {
            room.dungeon().name()
        } else {
            room.name()
        };
        s.pick(
            "room",
            |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(name)),
        );
    }
    assert_eq!(current(s), room);
    let visit = s.st.player(A).undercity.unwrap();
    assert_eq!(s.st.object(visit.object).card, room.dungeon().card());
    assert_eq!(player_view(&s.st, B).players[0].undercity, Some(visit));
}
fn scry(s: &mut Script, n: usize) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert_eq!(s.options().len(), n);
    s.respond(Response::Pick(vec![]));
    if s.kind() == ChoiceKind::ScryOrder {
        s.respond(Response::Order((0..n).collect()));
    }
}
fn card(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id })
        .keep_graveyard_order();
}
#[test]
fn choosing_a_path_and_advancing_it_with_initiative() {
    let mut s = Script::new(scene().build());
    let spell = s.find(A, Hand, WALK).unwrap();
    assert!(
        rules_text(s.st.card_def(spell))
            .join(" ")
            .contains("enture into the dungeon")
    );
    s.cast(WALK).pass_all();
    assert_eq!(s.options().len(), 3);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Instruction{text,..} if !text.contains("Undercity")))
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0]));
        scry(g, 1);
        let id = g.st.player(A).undercity.unwrap().object;
        g.cast("Test Cave Torch").pass_all().pass_all();
        assert_eq!(g.options().len(), 2);
        g.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(current(g), Room::GoblinLair);
        let scout = g.find(A, Battlefield, "Test Cave Scout").unwrap();
        walk(g, Room::Storeroom);
        g.target_object(scout).pass_all();
        assert_eq!(g.st.object(scout).counters_of(CounterKind::PlusOne), 1);
        walk(g, Room::Temple);
        assert_eq!(g.st.player(A).completed_dungeons, 0);
        let size = g.st.zones.hands[0].len();
        g.pass_all();
        assert_eq!(g.st.zones.hands[0].len(), size + 1);
        assert_eq!(g.st.player(A).completed_dungeons, 1);
        assert!(!g.st.player(A).completed_tomb);
        assert!(!g.st.zones.command.contains(&id));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(&s.events[n..], loaded.events);
}
#[test]
fn a_regular_venture_continues_undercity() {
    let mut s = Script::new(scene().build());
    s.cast("Test Cave Torch")
        .pass_all()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert_eq!(current(&s), Room::SecretEntrance);
    walk(&mut s, Room::LostWell);
    scry(&mut s, 2);
}
#[test]
fn countering_the_final_room_still_completes_the_visit() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Cave Silence");
    let mut s = Script::new(sc.build());
    walk(&mut s, Room::CaveEntrance);
    scry(&mut s, 1);
    walk(&mut s, Room::MineTunnels);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Cave Gold").is_some());
    walk(&mut s, Room::DarkPool);
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [41, 39, 39]);
    walk(&mut s, Room::Temple);
    let final_room = s.st.stack[0].id;
    s.cast("Test Cave Silence")
        .target_object(final_room)
        .pass_all();
    assert!(s.st.player(A).undercity.is_none());
    assert_eq!(s.st.player(A).completed_dungeons, 1);
}
#[test]
fn a_new_venture_in_the_bottom_room_completes_the_old_visit_first() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, "Test Cave Fox");
    let mut s = Script::new(sc.build());
    walk(&mut s, Room::CaveEntrance);
    scry(&mut s, 1);
    walk(&mut s, Room::MineTunnels);
    s.pass_all();
    walk(&mut s, Room::FungiCavern);
    s.target_object(fox).pass_all();
    assert_eq!(chars(&s.st, fox).power, Some(1));
    walk(&mut s, Room::Temple);
    let old = s.st.player(A).undercity.unwrap().object;
    s.cast(WALK).pass_all();
    assert_eq!(s.st.player(A).completed_dungeons, 1);
    assert!(s.st.player(A).undercity.is_none());
    s.respond(Response::Pick(vec![1]));
    assert_eq!(current(&s), Room::TrappedEntry);
    assert_ne!(s.st.player(A).undercity.unwrap().object, old);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(current(&s), Room::TrappedEntry);
    assert_eq!(s.st.player(A).completed_dungeons, 1);
}

#[test]
fn the_tomb_collects_choices_before_moving_cards_and_tracks_completion() {
    let mut sc = scene();
    sc.card(B, Hand, "Island");
    let a = sc.card(A, Battlefield, "Test Cave Bot");
    let b = sc.card(B, Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    walk(&mut s, Room::TrappedEntry);
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [39, 39, 39]);
    walk(&mut s, Room::VeilsOfFear);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardOrLose { cards: 1, life: 2 });
    assert_eq!(s.who(), A);
    s.pick("take loss", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.who(), B);
    assert_eq!(s.st.player(A).life, 39);
    s.pick("discard", |_, o| *o == OptionDesc::Accept)
        .respond(Response::Pick(vec![0]));
    assert!(s.find(B, Graveyard, "Island").is_some());
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [37, 39, 37]);
    walk(&mut s, Room::SandfallCell);
    s.pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    card(&mut s, a);
    assert_eq!(s.who(), B);
    assert!(s.st.zones.battlefield.contains(&a));
    assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Graveyard, "Test Cave Bot").is_some());
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [37, 37, 35]);
    walk(&mut s, Room::Cradle);
    assert!(!s.st.player(A).completed_tomb);
    s.pass_all();
    assert!(s.st.player(A).completed_tomb);
    assert!(player_view(&s.st, B).players[0].completed_tomb);
    assert!(!s.st.player(B).completed_tomb);
    let horror = s.find(A, Battlefield, "Test Cave Horror").unwrap();
    assert!(chars(&s.st, horror).has(Keyword::Deathtouch));
    assert_eq!(
        s.count(|e| matches!(e, Event::CompletedDungeon { player: A, .. })),
        1
    );
}
#[test]
fn oubliette_uses_distinct_permanents_and_keeps_each_sacrifice_pending() {
    let mut sc = scene();
    let both = sc.card(A, Battlefield, "Test Cave Bot");
    let fox = sc.card(A, Battlefield, "Test Cave Fox");
    let land = sc.card(A, Battlefield, "Forest");
    let spare = sc.card(A, Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    walk(&mut s, Room::TrappedEntry);
    s.pass_all();
    walk(&mut s, Room::Oubliette);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    card(&mut s, both);
    assert!(!s.options().contains(&OptionDesc::Card { card: both }));
    card(&mut s, land);
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
    assert!(s.st.zones.battlefield.contains(&both));
    let n = s.events.len();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        card(g, fox);
        for id in [both, land, fox] {
            assert!(!g.st.zones.battlefield.contains(&id));
        }
        assert!(g.st.zones.battlefield.contains(&spare));
        walk(g, Room::Cradle);
        g.pass_all();
        assert!(g.st.player(A).completed_tomb);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(&s.events[n..], loaded.events);
}

fn descent(s: &mut Script) {
    walk(s, Room::YawningPortal);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    walk(s, Room::DungeonLevel);
    scry(s, 1);
}
#[test]
fn runestone_caverns_offers_immediate_plays_and_respects_the_land_limit() {
    for used in [false, true] {
        let mut sc = scene();
        sc.card(A, Library, "Forest");
        sc.card(A, Library, "Test Cave Glow");
        sc.card(A, Hand, "Mountain");
        let mut s = Script::new(sc.build());
        if used {
            s.pick(
                "land",
                |s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Mountain"),
            );
        }
        descent(&mut s);
        walk(&mut s, Room::GoblinBazaar);
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Cave Gold").is_some());
        walk(&mut s, Room::LostLevel);
        scry(&mut s, 2);
        walk(&mut s, Room::RunestoneCaverns);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
        assert_eq!(s.options().len(), if used { 1 } else { 2 });
        let glow = s.find(A, Exile, "Test Cave Glow").unwrap();
        card(&mut s, glow);
        if !used {
            let forest = s.find(A, Exile, "Forest").unwrap();
            card(&mut s, forest);
            assert!(s.find(A, Battlefield, "Forest").is_some());
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 44);
        assert!(s.find(A, Graveyard, "Test Cave Glow").is_some());
        assert_eq!(s.find(A, Exile, "Forest").is_some(), used);
    }
}
#[test]
fn a_replaced_draw_is_not_revealed_or_cast_by_the_lair() {
    for replaced in [false, true] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Cave Fox");
        sc.cards(A, Library, &["Test Cave Fox"; 4]);
        let drift = replaced.then(|| sc.card(A, Graveyard, "Test Cave Drift"));
        let mut s = Script::new(sc.build());
        descent(&mut s);
        walk(&mut s, Room::TwistedCaverns);
        s.target_object(fox).pass_all();
        assert!(
            s.st.lasting
                .iter()
                .any(|e| e.about == Some(fox) && e.until_your_turn_begins)
        );
        walk(&mut s, Room::LostLevel);
        scry(&mut s, 2);
        walk(&mut s, Room::MuiralsGraveyard);
        s.pass_all();
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.name(**id) == "Test Cave Bones")
                .count(),
            2
        );
        walk(&mut s, Room::DeepMines);
        scry(&mut s, 3);
        walk(&mut s, Room::Lair);
        let n = s.events.len();
        s.pass_all();
        if let Some(id) = drift {
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            s.pick("dredge", |_, o| *o == OptionDesc::Dredge { card: id, n: 2 })
                .keep_graveyard_order();
            assert!(s.find(A, Hand, "Test Cave Drift").is_some());
        }
        let count = if replaced { 2 } else { 3 };
        let drawn: Vec<_> = s.events[n..]
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player: A, card } => Some(*card),
                _ => None,
            })
            .collect();
        assert_eq!(drawn.len(), count);
        assert!(
            s.events[n..]
                .iter()
                .any(|e| matches!(e,Event::Revealed{player:A,cards} if *cards==drawn))
        );
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), count);
        for id in &drawn {
            assert!(s.options().contains(&OptionDesc::Card { card: *id }));
        }
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            card(g, drawn[0]);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.player(A).completed_dungeons, 1);
            assert!(g.st.player(A).undercity.is_none());
            g.pass_all();
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|id| g.name(**id) == "Test Cave Fox")
                    .count(),
                2
            );
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn reject_venture_for_another_player_and_unknown_restrictions() {
    for other in [
        "Defined$ Opponent",
        "ValidTgts$ Player",
        "Defined$ You | Dungeon$ Tomb of Annihilation",
    ] {
        let bad = VENTURE.replace("Defined$ You", other);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const SPLIT: &str = "Name:Test Cave East\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Cave West\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
#[test]
fn runestone_caverns_offers_both_halves_of_a_split_card() {
    let mut sc = scene();
    sc.card(A, Library, "Test Cave East // Test Cave West");
    let mut s = Script::new(sc.build());
    descent(&mut s);
    walk(&mut s, Room::GoblinBazaar);
    s.pass_all();
    walk(&mut s, Room::LostLevel);
    scry(&mut s, 2);
    walk(&mut s, Room::RunestoneCaverns);
    s.pass_all();
    s.cast_face("Test Cave West");
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn all_rooms_are_reachable_with_matching_triggers_and_one_final_room() {
    let s = Script::new(scene().build());
    for (d, n) in [
        (Dungeon::Undercity, 9),
        (Dungeon::LostMine, 7),
        (Dungeon::Tomb, 5),
        (Dungeon::MadMage, 9),
    ] {
        let mut reached = vec![d.entrance()];
        assert_eq!(d.rooms().len(), n);
        for (i, &room) in d.rooms().iter().enumerate() {
            assert!(reached.contains(&room));
            assert_eq!(room.dungeon(), d);
            assert_eq!(
                s.st.catalog.ability(room.ability()),
                &s.st.catalog.get(d.card()).abilities[i]
            );
            assert_eq!(room.final_room(), i + 1 == n);
            for next in room.exits() {
                assert!(d.rooms()[i + 1..].contains(next));
                reached.push(*next);
            }
        }
    }
}

// D-1901. Synthetic creature exercises both instructions in one game.
const ARCH: &str = "Test Cave Warden";
const GUARD: &str = "Name:Test Cave Warden\nManaCost:0\nTypes:Creature Wizard\nPT:5/5\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | CheckSVar$ X | SVarCompare$ LT1 | Execute$ Back | TriggerDescription$ Text.\nSVar:X:DungeonsCompleted$Valid Card.namedTomb of Annihilation\nSVar:Back:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | SubAbility$ Then\nSVar:Then:DB$ Venture\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Repeat | TriggerDescription$ Text.\nSVar:Repeat:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Make\nSVar:Make:DB$ Token | TokenScript$ test_cave_zombie | UnlessCost$ Sac<1/Creature> | UnlessPayer$ Player.IsRemembered\nOracle:Text.";
const OUT: &str = "Name:Test Cave Leave\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn return_requires_an_incomplete_tomb_at_both_checks() {
    for timing in 0..=2 {
        let mut sc = scene();
        sc.card(A, Hand, ARCH);
        let mut s = Script::new(sc.build());
        walk(&mut s, Room::TrappedEntry);
        s.pass_all();
        walk(&mut s, Room::Oubliette);
        s.pass_all();
        let pay = s.find(A, Hand, WALK).unwrap();
        card(&mut s, pay);
        assert!(s.st.stack.is_empty());
        if timing != 0 {
            s.cast(ARCH).pass_all();
            assert_eq!(s.st.stack.len(), 1);
        }
        if timing == 1 {
            s.pass_all();
            assert!(s.find(A, Hand, ARCH).is_some());
            assert_eq!(current(&s), Room::Cradle);
        } else {
            walk(&mut s, Room::Cradle);
        }
        s.pass_all();
        assert!(s.st.player(A).completed_tomb);
        if timing == 2 {
            s.pass_all();
        } else {
            s.cast(ARCH).pass_all();
        }
        assert!(s.st.stack.is_empty());
        let guard = s.find(A, Battlefield, ARCH).unwrap();
        assert!(s.st.player(A).undercity.is_none());
        let text = rules_text(s.st.card_def(guard)).join(" ");
        assert!(
            text.contains("haven't completed Tomb of Annihilation")
                && text.contains("sacrifices a creature"),
            "{text}"
        );
    }
}

#[test]
fn removed_source_still_advances_an_unrelated_dungeon() {
    let mut sc = scene();
    sc.cards(A, Hand, &[ARCH, "Test Cave Leave"]);
    let mut s = Script::new(sc.build());
    walk(&mut s, Room::YawningPortal);
    s.pass_all();
    s.cast(ARCH).pass_all();
    let id = s.find(A, Battlefield, ARCH).unwrap();
    s.cast("Test Cave Leave").target_object(id).pass_all();
    assert!(s.find(A, Exile, ARCH).is_some());
    s.pass_all();
    assert_eq!(current(&s), Room::DungeonLevel);
    scry(&mut s, 1);
}

#[test]
fn each_opponent_can_pay_before_a_single_sacrifice_and_creation_event() {
    for (first, second) in [(true, true), (false, false), (true, false), (false, true)] {
        let mut sc = scene();
        sc.turn(A, Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, ARCH);
        let b = sc.card(B, Battlefield, "Test Cave Bot");
        let c = sc.card(C, Battlefield, "Test Cave Fox");
        sc.card(C, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.who(), B);
        if first {
            card(&mut s, b)
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.who(), C);
        assert_eq!(s.options(), [OptionDesc::Card { card: c }]);
        assert_eq!(
            player_view(&s.st, C).public_choices,
            vec![(B, if first { vec![b] } else { vec![] })]
        );
        assert!(s.st.zones.battlefield.contains(&b));
        assert!(s.find(A, Battlefield, "Test Cave Zombie").is_none());
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            if second {
                card(g, c)
            } else {
                g.respond(Response::Pick(vec![]));
            }
            assert_eq!(g.st.zones.battlefield.contains(&b), !first);
            assert_eq!(g.st.zones.battlefield.contains(&c), !second);
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|id| g.name(**id) == "Test Cave Zombie")
                    .count(),
                2 - usize::from(first) - usize::from(second)
            );
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn reject_a_different_dungeon_or_payment_clause() {
    for bad in [
        GUARD.replace("Tomb of Annihilation", "Dungeon of the Mad Mage"),
        GUARD.replace("LT1", "GT1"),
        GUARD.replace("Player.IsRemembered", "You"),
        GUARD.replace("Sac<1/Creature>", "Sac<2/Creature>"),
        GUARD.replace("UnlessPayer$", "TokenAmount$ 2 | UnlessPayer$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1902. Different objects observe the same completed visit.
const READER: &str = "Name:Test Cave Reader\nManaCost:0\nTypes:Creature Human\nPT:1/2\nT:Mode$ ChangesZoneAll | ValidCards$ Creature.YouOwn+!token | Origin$ Any | Destination$ Graveyard | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Explore | TriggerDescription$ Text.\nSVar:Explore:DB$ Venture\nT:Mode$ DungeonCompleted | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Find | TriggerDescription$ Text.\nSVar:Find:DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield\nOracle:Whenever one or more creature cards are put into your graveyard from anywhere, venture into the dungeon. This ability triggers only once each turn.\\nWhenever you complete a dungeon, return target creature card from your graveyard to the battlefield.";
const SPELLS: &str = "Name:Test Cave Echo\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\nT:Mode$ SpellCast | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Execute$ Again | ActivatorThisTurnCast$ EQ2 | ValidActivatingPlayer$ You | TriggerDescription$ Text.\nSVar:Again:DB$ CopySpellAbility | Amount$ Y | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nSVar:X:DungeonsCompleted$Amount\nSVar:Y:Count$Compare X GE1.2.1\nOracle:Whenever you cast your second spell each turn, copy it once or twice. You may choose new targets for the copies.";
const SCOUT: &str = "Name:Test Cave Scout\nManaCost:0\nTypes:Creature Scout\nPT:2/2\nT:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Walk | TriggerZones$ Battlefield | TriggerController$ TriggeredSourceController | TriggerDescription$ Text.\nSVar:Walk:DB$ Venture\nOracle:Text.";
const KEY: &str = "Name:Test Cave Key\nManaCost:0\nTypes:Artifact\nA:AB$ Venture | Cost$ 0 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Cave Drop\nManaCost:0\nTypes:Artifact\nA:AB$ Mill | Cost$ 0 | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn completing_early_and_completing_by_rule_each_trigger_exactly_once() {
    for early in [false, true] {
        let mut sc = scene_with(&[READER]);
        let reader = sc.card(A, Battlefield, "Test Cave Reader");
        sc.card(B, Battlefield, "Test Cave Reader");
        let fox = sc.card(A, Graveyard, "Test Cave Fox");
        sc.card(B, Graveyard, "Test Cave Bot");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(reader))
                .join(" ")
                .contains("Whenever you complete a dungeon")
        );
        walk(&mut s, Room::CaveEntrance);
        scry(&mut s, 1);
        walk(&mut s, Room::MineTunnels);
        s.pass_all();
        walk(&mut s, Room::DarkPool);
        s.pass_all();
        walk(&mut s, Room::Temple);
        assert_eq!(s.st.stack.len(), 1);
        if early {
            s.cast(WALK).pass_all();
            assert_eq!(s.st.player(A).completed_dungeons, 1);
            s.respond(Response::Pick(vec![1]));
            assert_eq!(current(&s), Room::TrappedEntry);
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
        } else {
            s.pass_all();
        }
        assert_eq!(s.who(), A);
        s.target_object(fox);
        assert_eq!(s.st.stack.len(), if early { 3 } else { 1 });
        for _ in 0..s.st.stack.len() {
            s.pass_all();
        }
        assert!(s.find(A, Battlefield, "Test Cave Fox").is_some());
        assert!(s.find(B, Graveyard, "Test Cave Bot").is_some());
        assert_eq!(s.st.player(A).completed_dungeons, 1);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn creature_card_arrivals_in_the_graveyard_trigger_venture_only_once_this_turn() {
    let mut sc = scene_with(&[READER, MILL]);
    sc.card(A, Battlefield, "Test Cave Reader");
    sc.card(A, Battlefield, "Test Cave Drop");
    sc.cards(A, Library, &["Test Cave Bot", "Test Cave Fox"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Cave Drop").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().respond(Response::Pick(vec![1])).pass_all();
    assert_eq!(current(&s), Room::TrappedEntry);
    s.activate("Test Cave Drop").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Cave Fox").is_some());
    assert!(s.find(A, Graveyard, "Test Cave Bot").is_some());
}
#[test]
fn copying_the_second_spell_counts_completion_at_resolution() {
    for complete in [true, false] {
        let mut sc = scene_with(&[SPELLS, KEY]);
        let echo = sc.card(A, Battlefield, "Test Cave Echo");
        sc.card(A, Battlefield, "Test Cave Key");
        sc.cards(A, Hand, &["Test Cave Glow"; 2]);
        let mut s = Script::new(sc.build());
        let key = "Test Cave Key";
        s.activate(key).pass_all().respond(Response::Pick(vec![0]));
        assert_eq!(current(&s), Room::CaveEntrance);
        scry(&mut s, 1);
        s.activate(key).pass_all().pick("tunnels",|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(Room::MineTunnels.name()))).pass_all();
        s.activate(key).pass_all().pick("pool",|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(Room::DarkPool.name()))).pass_all();
        s.cast("Test Cave Glow").pass_all().cast("Test Cave Glow");
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.player(A).completed_dungeons, 0);
        if complete {
            s.activate(key).pass_all().pass_all();
        }
        assert_eq!(s.st.player(A).completed_dungeons, u32::from(complete));
        s.pass_all();
        assert_eq!(s.st.stack.len(), if complete { 3 } else { 2 });
        let before = s.st.player(A).life;
        for _ in 0..s.st.stack.len() {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, before + if complete { 9 } else { 6 });
        let text = rules_text(s.st.card_def(echo)).join(" ");
        assert!(text.contains("completed a dungeon"), "{text}");
    }
}

#[test]
fn own_combat_damage_uses_the_controller_at_the_hit() {
    let mut sc = scene_with(&[SCOUT]);
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Cave Scout");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::CombatDamage);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(current(&s), Room::TrappedEntry);
    assert!(s.st.player(B).undercity.is_none());
}
#[test]
fn reject_foreign_controller_and_unknown_dungeon_counts() {
    for bad in [
        READER.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        SCOUT.replace("TriggeredSourceController", "TriggeredTarget"),
        SCOUT.replace("Card.Self", "Creature.YouCtrl"),
        SCOUT.replace("CombatDamage$ True", "CombatDamage$ False"),
        SPELLS.replace(
            "DungeonsCompleted$Amount",
            "DungeonsCompleted$Valid Card.Other",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
