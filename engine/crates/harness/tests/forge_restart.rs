//! CR 728. See docs/rules-notes/d2548-restart.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER: &str = "Test Timekeeper";
const RESET:&str="Name:Test Timekeeper
ManaCost:7
Types:Legendary Planeswalker Test
Loyalty:6
A:AB$ ChangeZone | Cost$ AddCounter<4/LOYALTY> | Planeswalker$ True | ValidTgts$ Player | Origin$ Hand | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | Chooser$ Targeted | Hidden$ True | Mandatory$ True
A:AB$ ChangeZone | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Exile
A:AB$ RestartGame | Cost$ SubCounter<14/LOYALTY> | Planeswalker$ True | Ultimate$ True | RestrictFromZone$ Exile | RestrictFromValid$ Card.!ExiledWithSource,Spell,Card.Aura | SubAbility$ Put
SVar:Put:DB$ ChangeZoneAll | ChangeType$ Permanent.nonAura+ExiledWithSource | Origin$ Exile | Destination$ Battlefield | GainControl$ True
Oracle:Put onto the battlefield under your control.";
const GUEST: &str = "Test Voyage Herald";
const HERALD:&str="Name:Test Voyage Herald
ManaCost:1 G
Types:Legendary Creature Elf
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 3
Oracle:Text.";
const SORCERY: &str = "Name:Test Fresh Air
ManaCost:G
Types:Sorcery
A:SP$ GainLife | Defined$ You | LifeAmount$ 4
Oracle:Text.";
const AURA: &str = "Name:Test Crown
ManaCost:G
Types:Enchantment Aura
K:Enchant:Creature
S:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddPower$ 1
Oracle:Enchant creature.";

fn setup(config: GameConfig, who: PlayerId, n: u32) -> (Scenario, ObjectId) {
    let players = config.num_players;
    let mut sc = Scenario::new(
        config,
        forge_test_catalog(&[RESET, HERALD, SORCERY, AURA], &[]),
        487,
    );
    sc.turn(who, Step::PrecombatMain);
    for i in 0..players {
        sc.library(PlayerId(i), "Forest", 10);
    }
    let source = sc.card(who, Battlefield, WALKER);
    sc.counters(source, CounterKind::LOYALTY, n);
    (sc, source)
}

fn activate(s: &mut Script, id: ObjectId, index: u16) -> &mut Script {
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.index==index))
}
fn next_main(s: &mut Script, who: PlayerId) {
    let turn = s.st.turn.turn_number;
    for _ in 0..140 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == who
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("no next main")
}

fn keep(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::Mulligan);
    s.pick("keep", |_, o| *o == OptionDesc::Keep);
}

#[test]
fn last_loyalty_counter_no_old_continuations_and_fresh_seat_knowledge() {
    let (mut sc, source) = setup(GameConfig::constructed_1v1(), B, 10);
    let guest = sc.card(A, Hand, GUEST);
    sc.card(A, Hand, "Test Fresh Air");
    sc.card(A, Exile, "Island");
    sc.card(B, Graveyard, "Mountain");
    sc.life(A, 4);
    sc.life(B, 1);
    let state = sc.build();
    let mut spectator = EventView::new(&state, Seat::Spectator);
    let mut s = Script::new(state);
    activate(&mut s, source, 1).target_player(A).pass_all();
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("herald", |_, o| *o == OptionDesc::Card { card: guest });
    assert!(s.find(A, Exile, GUEST).is_some());
    next_main(&mut s, B);
    let before = s.st.decision_count;
    activate(&mut s, source, 3);
    assert!(s.find(B, Graveyard, WALKER).is_some());
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Mulligan, B));
    assert_eq!(s.st.turn.starting_player, Some(B));
    assert!(s.st.stack.is_empty() && s.st.decision_count > before);
    assert_eq!(s.st.player(A).life, 20);
    assert_eq!(s.st.player(B).life, 20);
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.st.zones.libraries[0].len(), 5);
    assert_eq!(s.st.zones.libraries[1].len(), 5);
    assert!(s.st.zones.graveyards.iter().all(Vec::is_empty));
    assert!(!s.events.iter().any(|e| matches!(
        e,
        Event::GameOver { .. } | Event::StartingPlayerChosen { .. }
    )));
    assert!(!s.st.objects.contains_key(&source));
    let events = spectator.redact(&s.events);
    let public = events
        .iter()
        .find_map(|e| {
            if let Event::GameRestarted { cards, .. } = e {
                Some(cards)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(public.len(), 1);
    assert_eq!(public[0].zone, Exile);
    assert_eq!(public[0].object, s.st.zones.exile[0]);
    let cut = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        keep(game);
        keep(game);
        assert_eq!(
            (
                game.st.turn.active,
                game.st.turn.turn_number,
                game.st.turn.step
            ),
            (B, 1, Step::Upkeep)
        );
        let id = game.find(A, Battlefield, GUEST).unwrap();
        assert_eq!(chars(&game.st, id).controller, B);
        assert!(!game.st.object(id).summoning_sick);
        assert_eq!(game.st.stack.len(), 1);
        assert_eq!(game.st.player(B).life, 20);
        game.pass_all();
        assert_eq!(game.st.player(B).life, 23);
        game.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[cut..], replay.events);
}

#[test]
fn commander_in_exile_remains_a_commander_and_old_damage_is_gone() {
    let (mut sc, source) = setup(GameConfig::commander(2), A, 17);
    let leader = sc.commander(B, Battlefield, GUEST);
    sc.commander(A, Command, GUEST);
    sc.commander_damage(A, leader, 16);
    let mut s = Script::new(sc.build());
    let original = s.st.object(leader).card_instance;
    activate(&mut s, source, 2).target_object(leader).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    s.pick("leave", |_, o| *o == OptionDesc::Decline);
    next_main(&mut s, A);
    activate(&mut s, source, 3).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.zones.command.len(), 1);
    let waiting = s.find(B, Exile, GUEST).unwrap();
    assert!(s.st.is_commander(waiting));
    assert!(s.st.player(A).commander_damage.is_empty());
    keep(&mut s);
    keep(&mut s);
    let returned = s.find(B, Battlefield, GUEST).unwrap();
    assert!(s.st.is_commander(returned));
    assert_eq!(s.st.object(returned).card_instance, original);
    assert_eq!(chars(&s.st, returned).controller, A);
    s.st.check_invariants().unwrap();
}

#[test]
fn restart_only_includes_players_still_in_the_game_and_keeps_seat_ids() {
    let (mut sc, source) = setup(GameConfig::free_for_all(3), C, 14);
    sc.life(A, 0);
    let mut s = Script::new(sc.build());
    assert!(!s.st.in_game(A));
    activate(&mut s, source, 3).pass_all();
    assert_eq!(s.who(), C);
    keep(&mut s);
    assert_eq!(s.who(), B);
    keep(&mut s);
    assert_eq!((s.st.turn.active, s.st.turn.step), (C, Step::Upkeep));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.players_in_game(), 2);
    assert!(s.st.objects.values().all(|o| o.owner != A));
    s.st.check_invariants().unwrap();
}

#[test]
fn reject_different_exemptions_choosers_and_follow_ups() {
    assert!(forge_test_blockers(RESET).is_empty());
    for bad in [
        RESET.replace("Card.Aura", "Card.Creature"),
        RESET.replace("Permanent.nonAura", "Permanent"),
        RESET.replace("GainControl$ True", "GainControl$ False"),
        RESET.replace("Chooser$ Targeted", "Chooser$ You"),
        RESET.replace("Destination$ Battlefield", "Destination$ Hand"),
        RESET.replace("Ultimate$ True", "Ultimate$ True | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn auras_and_sorceries_return_to_the_owners_deck() {
    let (mut sc, source) = setup(GameConfig::constructed_1v1(), A, 6);
    let aura = sc.card(B, Hand, "Test Crown");
    let spell = sc.card(B, Hand, "Test Fresh Air");
    let mut game = Script::new(sc.build());
    for card in [aura, spell] {
        activate(&mut game, source, 1).target_player(B).pass_all();
        game.pick("exclude", |_, o| *o == OptionDesc::Card { card });
        next_main(&mut game, A);
    }
    assert_eq!(game.st.zones.exile.len(), 2);
    activate(&mut game, source, 3).pass_all();
    assert_eq!(game.kind(), ChoiceKind::Mulligan);
    assert!(game.st.zones.exile.is_empty());
    for name in ["Test Crown", "Test Fresh Air"] {
        assert!(
            game.find(B, Hand, name)
                .or_else(|| game.find(B, Library, name))
                .is_some()
        );
    }
    keep(&mut game);
    keep(&mut game);
    assert!(game.st.zones.battlefield.is_empty());
}

#[test]
fn choosing_the_command_zone_instead_breaks_the_link() {
    let (mut sc, source) = setup(GameConfig::commander(2), A, 17);
    let leader = sc.commander(B, Battlefield, GUEST);
    let mut game = Script::new(sc.build());
    activate(&mut game, source, 2)
        .target_object(leader)
        .pass_all();
    game.pick("command", |_, o| *o == OptionDesc::Accept);
    next_main(&mut game, A);
    activate(&mut game, source, 3).pass_all();
    keep(&mut game);
    keep(&mut game);
    assert!(game.find(B, Command, GUEST).is_some());
    assert!(game.st.zones.exile.is_empty() && game.st.zones.battlefield.is_empty());
    game.st.check_invariants().unwrap();
}

#[test]
fn an_opening_draw_shortfall_waits_until_upkeep_even_after_a_mulligan() {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RESET], &[]),
        817,
    );
    let source = sc.card(A, Battlefield, WALKER);
    sc.counters(source, CounterKind::LOYALTY, 14);
    sc.library(A, "Island", 9);
    sc.library(B, "Forest", 6);
    let mut game = Script::new(sc.build());
    activate(&mut game, source, 3).pass_all();
    assert!(game.st.player(B).drew_from_empty_library);
    keep(&mut game);
    game.pick("again", |_, o| *o == OptionDesc::Mulligan);
    assert_eq!((game.kind(), game.who()), (ChoiceKind::MulliganBottom, B));
    game.respond(Response::Pick(vec![0]));
    assert!(!game.st.is_over());
    keep(&mut game);
    let upkeep = game
        .events
        .iter()
        .position(|e| matches!(e, Event::StepBegan { step: Step::Upkeep }))
        .unwrap();
    let loss = game
        .events
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::PlayerLost {
                    player: B,
                    reason: engine_core::events::LossReason::DrewFromEmptyLibrary
                }
            )
        })
        .unwrap();
    assert!(loss > upkeep);
    assert_eq!(
        game.count(|e| matches!(e, Event::GameOver { winner: Some(A) })),
        1
    );
}

#[test]
fn opening_actions_precede_the_return_and_an_entry_replacement_can_pause() {
    let enchantment="Name:Test Census Ledger
ManaCost:U
Types:Enchantment
K:MayEffectFromOpeningHand:First
SVar:First:DB$ ChangeZone | Defined$ Self | Origin$ Hand | Destination$ Battlefield | SpellDescription$ Text.
K:ETBReplacement:Other:Type
SVar:Type:DB$ ChooseType | Type$ Creature | SpellDescription$ Text.
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ ChosenType | Description$ Text.
Oracle:As this enters, choose a creature type. Creatures you control are the chosen type.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RESET, enchantment], &[]),
        187,
    );
    let source = sc.card(A, Battlefield, WALKER);
    sc.counters(source, CounterKind::LOYALTY, 17);
    let census = sc.card(B, Battlefield, "Test Census Ledger");
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    let mut game = Script::new(sc.build());
    activate(&mut game, source, 2)
        .target_object(census)
        .pass_all();
    next_main(&mut game, A);
    activate(&mut game, source, 3).pass_all();
    keep(&mut game);
    keep(&mut game);
    for player in [A, B] {
        assert_eq!((game.who(), game.kind()), (player, ChoiceKind::OpeningHand));
        assert!(game.find(B, Exile, "Test Census Ledger").is_some());
        game.pick("decline", |_, o| *o == OptionDesc::Decline);
    }
    assert!(matches!(game.kind(), ChoiceKind::Choose { .. }));
    assert_eq!(game.st.turn.turn_number, 0);
    assert_eq!(game.who(), A);
    assert!(game.st.stack.is_empty());
    let mut replay = Script::new(load_json(&save_json(&game.st)).unwrap());
    for current in [&mut game, &mut replay] {
        current.respond(Response::Pick(vec![0]));
        assert_eq!(
            (current.st.turn.step, current.kind()),
            (Step::Upkeep, ChoiceKind::Priority)
        );
        let census = current.find(B, Battlefield, "Test Census Ledger").unwrap();
        assert_eq!(chars(&current.st, census).controller, A);
        current.st.check_invariants().unwrap();
    }
    assert_eq!(game.st.state_hash(), replay.st.state_hash());
}

#[test]
fn include_physical_components_phase_out_and_private_reveals() {
    use card_model::FaceDown;
    use engine_core::{
        actions::{GameAction, execute},
        objects::MergedPart,
    };
    let (mut sc, source) = setup(GameConfig::constructed_1v1(), A, 14);
    let token = sc.card(B, Battlefield, GUEST);
    let under = sc.card(B, Battlefield, "Island");
    let part = MergedPart::of(sc.st.object(under));
    sc.st.zones.battlefield.retain(|&id| id != under);
    sc.st.objects.remove(&under);
    let o = sc.st.objects.get_mut(&token).unwrap();
    o.is_token = true;
    o.merged.push(part);
    let phased = sc.card(B, Battlefield, "Mountain");
    let face = sc.card(B, Battlefield, "Plains");
    sc.st.objects.get_mut(&face).unwrap().face_down = Some(FaceDown::Manifest);
    let private = sc.card(B, Exile, "Swamp");
    sc.st.objects.get_mut(&private).unwrap().face_down = Some(FaceDown::Exiled);
    let mut st = sc.build();
    execute(
        &mut st,
        GameAction::PhaseOut {
            objects: vec![phased],
        },
    );
    assert_eq!(st.object(phased).zone, PhasedOut);
    let mut view = EventView::new(&st, Seat::Spectator);
    let mut game = Script::new(st);
    activate(&mut game, source, 3).pass_all();
    let events = view.redact(&game.events);
    let reveal = events
        .iter()
        .position(|e| matches!(e,Event::Revealed{cards,..}if cards.contains(&face)))
        .unwrap();
    let reset = events
        .iter()
        .position(|e| matches!(e, Event::GameRestarted { .. }))
        .unwrap();
    assert!(reveal < reset);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::Identified{object,..} if *object==private))
    );
    assert_eq!(game.st.zones.libraries[1].len(), 7);
    assert!(
        game.st
            .objects
            .values()
            .all(|o| !o.is_token && o.face_down.is_none() && o.merged.is_empty())
    );
    for name in ["Island", "Mountain", "Plains", "Swamp"] {
        assert!(
            game.find(B, Library, name)
                .or_else(|| game.find(B, Hand, name))
                .is_some()
        );
    }
    assert!(!game.st.objects.values().any(|o| game.name(o.id) == GUEST));
    game.st.check_invariants().unwrap();
}

#[test]
fn an_outside_registration_can_be_used_again_but_a_companion_brought_in_is_a_card() {
    use engine_core::{
        actions::{GameAction, execute},
        new_game_with_companions,
    };
    let ally = "Name:Test Waiting Cat\nManaCost:1 G\nTypes:Legendary Creature Cat\nPT:2/2\nK:Companion:Card.cmcM20:Text.\nOracle:Text.";
    let walker = RESET
        .replace("ManaCost:7", "ManaCost:0")
        .replace("Loyalty:6", "Loyalty:14");
    let catalog = forge_test_catalog(&[ally, &walker], &[]);
    let mut decks = vec![vec![catalog.find("Forest").unwrap(); 60]; 2];
    decks[0][0] = catalog.find(WALKER).unwrap();
    let companion = catalog.find("Test Waiting Cat").unwrap();
    for take in [false, true] {
        let mut cfg = GameConfig::constructed_1v1();
        // The entire deck in the starting hand makes the zero-cost
        // walker available without depending on one lucky shuffle.
        cfg.starting_hand_size = 60;
        let state = new_game_with_companions(
            cfg,
            catalog.clone(),
            &decks,
            &[],
            &[],
            &[Some(companion), None],
            834,
        )
        .unwrap();
        let mut game = Script::new(state);
        game.pick("first", |_, o| *o == OptionDesc::Player { player: A });
        assert_eq!(game.kind(), ChoiceKind::ChooseCompanion);
        if take {
            game.pick("reveal", |_, o| {
                matches!(o, OptionDesc::RevealCompanion { .. })
            });
        } else {
            game.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        keep(&mut game);
        keep(&mut game);
        game.pass_all();
        assert_eq!(game.st.turn.step, Step::PrecombatMain);
        if take {
            execute(&mut game.st, GameAction::TakeCompanion { player: A });
        }
        game.cast(WALKER).pass_all();
        let id = game.find(A, Battlefield, WALKER).unwrap();
        game.st = load_json(&save_json(&game.st)).unwrap();
        activate(&mut game, id, 3).pass_all();
        if take {
            assert_eq!(game.kind(), ChoiceKind::Mulligan);
            assert_eq!(
                game.st
                    .objects
                    .values()
                    .filter(|o| o.card == companion)
                    .count(),
                1
            );
            assert_eq!(game.st.zones.libraries[0].len(), 1);
            assert!(game.st.companions.is_empty());
        } else {
            assert_eq!(game.kind(), ChoiceKind::ChooseCompanion);
            assert!(game.st.objects.values().all(|o| o.card != companion));
            assert!(player_view(&game.st, B).companions.is_empty());
            game.pick("reveal", |_, o| {
                matches!(o, OptionDesc::RevealCompanion { .. })
            });
            assert_eq!(game.st.companions.get(&A), Some(&companion));
        }
        game.st.check_invariants().unwrap();
    }
}
