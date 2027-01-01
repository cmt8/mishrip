//! D-361. Invented scripts. See docs/rules-notes/d361-hideaway.md.
mod knowledge;
use card_model::{CardDefId, FaceDown};
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, seat_view, step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hidden Casket";
const CACHE: &str = "Name:Test Hidden Casket\nManaCost:0\nTypes:Artifact\nK:Hideaway:3\n\
    A:AB$ Play | Cost$ T | Defined$ ExiledWith | Amount$ All | Controller$ You | WithoutManaCost$ True | Optional$ True | SpellDescription$ Text.\nOracle:Hideaway 3\\n{T}: You may play the exiled card without paying its mana cost.";
const POTION: &str = "Name:Test Plum Potion\nManaCost:7 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const OFFERING: &str = "Name:Test Tithed Potion\nManaCost:6 U\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 6 U Discard<1/Card> | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Test Double Potion\nManaCost:5 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\nALTERNATE\n\
    Name:Test Hidden Island\nManaCost:no cost\nTypes:Land Island\nOracle:";
const RAT: &str = "Name:Test Mighty Rat\nManaCost:3\nTypes:Creature Rat\nPT:5/5\nOracle:";
const DESTROY: &str = "Name:Test Rat Trap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Casket Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Borrowed Treasure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Doubling Charm\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn setup(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                source, POTION, OFFERING, MODAL, RAT, DESTROY, BOUNCE, STEAL, COPY,
            ],
            &[],
        ),
        361,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

fn choose(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::Hideaway);
    s.pick(
        "hide",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

fn hide(s: &mut Script, name: &str) -> ObjectId {
    s.cast(NAME).pass_all().pass_all();
    choose(s, name);
    *s.st.zones.exile.last().unwrap()
}

fn play(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("play", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_702_75a_private_look_random_bottom_and_saved_selection() {
    let mut sc = setup(CACHE);
    let first = sc.card(A, Library, "Test Plum Potion");
    let second = sc.card(A, Library, "Mountain");
    let third = sc.card(A, Library, "Island");
    let mut s = Script::new(sc.build());
    let real = s.st.object(first).card;
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Hideaway);
    assert_eq!(
        s.options(),
        [third, second, first].map(|card| OptionDesc::Card { card })
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    let mut replay = load_json(&save_json(&s.st)).unwrap();
    let r = Response::Pick(vec![2]);
    step(&mut replay, r.clone()).unwrap();
    s.respond(r);
    assert_eq!(save_json(&s.st), save_json(&replay));
    let library = &s.st.zones.libraries[A.index()];
    assert_eq!(library.len(), 10);
    let mut bottom = library[..2]
        .iter()
        .map(|id| s.name(*id).to_string())
        .collect::<Vec<_>>();
    bottom.sort();
    assert_eq!(bottom, ["Island", "Mountain"]);
    assert!(library[2..].iter().all(|id| s.name(*id) == "Forest"));
    assert_eq!(player_view(&s.st, A).exile[0].underneath, Some(real));
    assert_eq!(player_view(&s.st, B).exile[0].underneath, None);
    let id = s.st.zones.exile[0];
    assert!(engine_core::layers::chars(&s.st, id).name.is_empty());
    assert!(s.st.object(id).face_down == Some(FaceDown::Hideaway));
    assert!(!s.can_cast("Test Plum Potion"));
}

#[test]
fn cr_406_3_public_results_are_identical_even_when_only_one_card_can_be_played() {
    let mut before = None;
    for name in ["Test Plum Potion", "Test Tithed Potion"] {
        let mut sc = setup(CACHE);
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let actual = start.object(top).card;
        let mut s = Script::new(start.clone());
        let id = hide(&mut s, name);
        s.activate(NAME).pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), usize::from(name == "Test Plum Potion"));
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut events = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = events.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(view.decision.is_none() && view.exile[0].underneath.is_none());
            assert!(seen.iter().any(|e|matches!(e,Event::MovedUnseen{old:HIDDEN,new,from:Library,to:Exile,..} if *new==id)));
            assert!(
                !seen
                    .iter()
                    .any(|e| matches!(e,Event::Identified{card,..} if *card==actual))
            );
            reports.push((view, seen));
        }
        if let Some(prior) = before {
            assert_eq!(prior, reports);
        }
        before = Some(reports);
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Hideaway));
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_608_2g_free_cast_reveals_once_before_announcement_and_keeps_discard() {
    let mut sc = setup(CACHE);
    sc.card(A, Hand, "Island");
    sc.card(A, Library, "Test Tithed Potion");
    let mut s = Script::new(sc.build());
    let id = hide(&mut s, "Test Tithed Potion");
    s.activate(NAME).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        play(g, id);
        assert_eq!(g.kind(), ChoiceKind::Discard);
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Graveyard, "Island").is_some());
        let spell = g.st.stack.last().unwrap().id;
        assert_eq!(g.name(spell), "Test Tithed Potion");
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Exile);
        assert!(g.st.object(spell).face_down.is_none());
        assert!(g.st.object(spell).special_exile.is_none());
        let revealed = g
            .events
            .iter()
            .position(|e| matches!(e,Event::Revealed{cards,..} if cards==&[id]))
            .unwrap();
        let moved = g
            .events
            .iter()
            .position(|e| matches!(e,Event::ZoneChange{old,..} if *old==id))
            .unwrap();
        assert!(revealed < moved);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 45);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_305_2b_land_play_checks_turn_and_land_allowance() {
    for spent in [false, true] {
        let mut sc = setup(CACHE);
        sc.card(A, Library, "Mountain");
        let land = sc.card(A, Hand, "Island");
        let mut s = Script::new(sc.build());
        let id = hide(&mut s, "Mountain");
        if spent {
            s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        }
        s.activate(NAME).pass_all();
        if spent {
            assert!(s.options().is_empty());
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.zones.exile, [id]);
        } else {
            play(&mut s, id);
            assert!(s.find(A, Battlefield, "Mountain").is_some());
            assert!(!s.options().contains(&OptionDesc::PlayLand { card: land }));
        }
        assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    }
}

#[test]
fn cr_712_9_offer_a_land_face_and_a_free_spell_without_revealing_either() {
    let mut sc = setup(CACHE);
    sc.card(A, Library, "Test Double Potion");
    let mut s = Script::new(sc.build());
    let card = hide(&mut s, "Test Double Potion");
    s.activate(NAME).pass_all();
    assert!(s.options().contains(&OptionDesc::Card { card }));
    assert!(player_view(&s.st, B).exile[0].underneath.is_none());
    s.pick("back land", |_, o| {
        *o == OptionDesc::PlayLandFace { card, face: 1 }
    });
    assert!(
        player_view(&s.st, A)
            .battlefield
            .iter()
            .any(|o| o.name == "Test Hidden Island")
    );
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
}

#[test]
fn cr_406_3_later_controllers_may_look_and_keep_permission_after_losing_control() {
    let mut sc = setup(CACHE);
    let top = sc.card(A, Library, "Test Plum Potion");
    sc.card(A, Hand, "Test Borrowed Treasure");
    sc.card(B, Hand, "Test Borrowed Treasure");
    let mut s = Script::new(sc.build());
    let real = s.st.object(top).card;
    hide(&mut s, "Test Plum Potion");
    assert!(player_view(&s.st, B).exile[0].underneath.is_none());
    s.pass()
        .cast("Test Borrowed Treasure")
        .target(NAME)
        .pass_all();
    for p in [A, B] {
        assert_eq!(player_view(&s.st, p).exile[0].underneath, Some(real));
    }
    s.cast("Test Borrowed Treasure").target(NAME).pass_all();
    for p in [A, B] {
        assert_eq!(player_view(&s.st, p).exile[0].underneath, Some(real));
    }
    assert!(
        seat_view(&s.st, Seat::Spectator).exile[0]
            .underneath
            .is_none()
    );
}

#[test]
fn cr_607_2a_source_can_leave_while_the_activation_is_on_the_stack() {
    let mut sc = setup(CACHE);
    sc.card(A, Library, "Test Plum Potion");
    sc.card(A, Hand, "Test Casket Recall");
    let mut s = Script::new(sc.build());
    let card = hide(&mut s, "Test Plum Potion");
    s.activate(NAME)
        .cast("Test Casket Recall")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    play(&mut s, card);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn cr_607_3_each_card_from_a_copied_trigger_can_be_played() {
    let mut sc = setup(CACHE);
    sc.card(A, Battlefield, "Test Doubling Charm");
    sc.library(A, "Test Plum Potion", 6);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Doubling Charm")
        .target_object(trigger)
        .pass_all()
        .pass_all();
    choose(&mut s, "Test Plum Potion");
    s.pass_all();
    choose(&mut s, "Test Plum Potion");
    let cards = s.st.zones.exile.clone();
    assert_eq!(cards.len(), 2);
    s.activate(NAME).pass_all();
    assert_eq!(s.options().len(), 2);
    play(&mut s, cards[1]);
    play(&mut s, cards[0]);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 48);
}

#[test]
fn cr_608_2h_total_power_is_checked_only_as_the_ability_resolves() {
    let source = CACHE
        .replace(
            "Optional$ True",
            "Optional$ True | ConditionCheckSVar$ P | ConditionSVarCompare$ GE5",
        )
        .replace(
            "Oracle:",
            "SVar:P:Count$Valid Creature.YouCtrl$CardPower\nOracle:",
        );
    let mut sc = setup(&source);
    sc.card(A, Battlefield, "Test Mighty Rat");
    sc.card(A, Hand, "Test Rat Trap");
    sc.card(A, Library, "Test Plum Potion");
    let mut s = Script::new(sc.build());
    let id = hide(&mut s, "Test Plum Potion");
    s.activate(NAME)
        .cast("Test Rat Trap")
        .target("Test Mighty Rat")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile, [id]);
}

#[test]
fn invalid_hidden_exile_and_play_combinations_fail_closed() {
    for script in [
        CACHE.replace("Hideaway:3", "Hideaway:0"),
        CACHE.replace("Hideaway:3", "Hideaway:X"),
        CACHE.replace("K:Hideaway:3", "K:Hideaway:3\nK:Hideaway:3"),
        CACHE.replace("K:Hideaway:3\n", ""),
        CACHE.replace("ExiledWith", "Remembered"),
        CACHE.replace("Amount$ All", "Amount$ 1"),
        CACHE.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        CACHE.replace("Optional$ True", "Optional$ False"),
        CACHE.replace("Controller$ You", "Controller$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

fn to_step(s: &mut Script, active: PlayerId, to: Step) {
    for _ in 0..150 {
        if s.st.turn.active == active && s.st.turn.step == to && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("step not reached");
}

#[test]
fn cr_602_2_no_attackers_allows_an_off_turn_activation_but_no_play() {
    let source = CACHE
        .replace(
            "Optional$ True",
            "Optional$ True | ConditionCheckSVar$ N | ConditionSVarCompare$ GE3",
        )
        .replace("Oracle:", "SVar:N:Count$AttackersDeclared\nOracle:");
    let mut sc = setup(&source);
    sc.card(A, Library, "Test Plum Potion");
    let mut s = Script::new(sc.build());
    let card = hide(&mut s, "Test Plum Potion");
    to_step(&mut s, B, Step::Upkeep);
    s.pass().activate(NAME).pass_all();
    assert!(s.st.object(s.find(A, Battlefield, NAME).unwrap()).tapped);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(card).face_down, Some(FaceDown::Hideaway));
}

#[test]
fn cr_305_3_no_land_play_on_an_opponents_turn() {
    let mut sc = setup(CACHE);
    sc.card(A, Library, "Island");
    let mut s = Script::new(sc.build());
    let card = hide(&mut s, "Island");
    to_step(&mut s, B, Step::Upkeep);
    s.pass().activate(NAME).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    assert!(s.options().is_empty());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.exile, [card]);
}

#[test]
fn cr_608_2h_count_the_matching_graveyard_after_an_optional_mill() {
    let source = "Name:Test Hidden Casket\nManaCost:0\nTypes:Artifact\nK:Hideaway:3\n\
        T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Try | TriggerDescription$ Text.\n\
        SVar:Try:DB$ Mill | NumCards$ 2 | Optional$ True | SubAbility$ Use\n\
        SVar:Use:DB$ Play | ConditionPresent$ Card.YouOwn | ConditionZone$ Graveyard | ConditionCompare$ GE2 | Defined$ ExiledWith | Amount$ All | Controller$ You | WithoutManaCost$ True | Optional$ True\n\
        Oracle:Hideaway 3\\nAt the beginning of combat on your turn, you may mill two cards. Then if there are two or more cards in your graveyard, you may play the exiled card without paying its mana cost.";
    for yes in [false, true] {
        let mut sc = setup(source);
        sc.card(A, Library, "Test Plum Potion");
        sc.cards(B, Graveyard, &["Island", "Island"]);
        let mut s = Script::new(sc.build());
        let card = hide(&mut s, "Test Plum Potion");
        to_step(&mut s, A, Step::BeginningOfCombat);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("mill", |_, o| {
            *o == if yes {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .keep_graveyard_order();
        if yes {
            play(&mut s, card);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 44);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.zones.exile, [card]);
        }
    }
}

#[test]
fn cr_702_75a_one_card_is_exiled_and_an_empty_library_is_safe() {
    for count in [0, 1] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[CACHE, POTION], &[]),
            361,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, NAME);
        sc.library(A, "Test Plum Potion", count);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        if count == 1 {
            choose(&mut s, "Test Plum Potion");
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.libraries[A.index()].is_empty());
        assert_eq!(s.st.zones.exile.len(), count);
    }
}
