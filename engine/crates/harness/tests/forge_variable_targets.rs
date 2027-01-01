//! D-192. CR 115.3, 115.7, 601.2b–c, 608.2b. See docs/rules-notes/d192-variable-targets.md.
use ai::{HeuristicAgent, RandomAgent};
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const UNIT: &str = "Name:Test Grove Guard\nManaCost:1\nTypes:Creature Elf\nPT:2/2\nOracle:Text.";
const TAP: &str = "Name:Test Long Frost\nManaCost:X U\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SubAbility$ Draw | SpellDescription$ Text.\n\
    SVar:Draw:DB$ Draw | NumCards$ 1\nSVar:X:Count$xPaid\nOracle:Text.";
const PULSE: &str = "Name:Test Loose Sparks\nManaCost:X\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ X | NumDmg$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";
const ANY: &str = "Name:Test Sleep Stone\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Tap | Cost$ T | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ MaxTgts | SpellDescription$ Text.\n\
    SVar:MaxTgts:Count$Valid Creature\nOracle:Text.";
const MIRROR: &str = "Name:Test Split Prism\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const RETURN: &str = "Name:Test Evacuation\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        192,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..6 {
        sc.card(A, Battlefield, "Island");
    }
    sc
}

fn invalid(s: &mut Script, r: Response) {
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, r).is_err());
    assert_eq!(s.st.state_hash(), hash);
}

#[test]
fn exact_x_is_bounded_by_legal_targets_before_payment() {
    let mut sc = scene(&[UNIT, TAP]);
    let spell = sc.card(A, Hand, "Test Long Frost");
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Test Grove Guard");
    }
    let mut s = Script::new(sc.build());
    let def = s.st.catalog.get(s.st.object(spell).card);
    assert!(
        card_model::describe::ability_text(def, &def.abilities[0]).contains("X target creatures")
    );
    s.cast("Test Long Frost");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    invalid(&mut s, Response::Number(4));
    s.x(2);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    for choices in [vec![0, 0], vec![1], vec![0, 1, 2]] {
        invalid(&mut s, Response::Pick(choices));
    }
    let view = player_view(&s.st, A);
    let r = HeuristicAgent::new(42, s.st.catalog.clone()).decide(&view, s.decision());
    assert!(s.decision().validate(&r).is_ok());
    for seed in 0..12 {
        let r = RandomAgent::new(seed).decide(&view, s.decision());
        assert!(s.decision().validate(&r).is_ok());
    }
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.respond(Response::Pick(vec![0, 2])).pay();
        assert_eq!(player_view(&game.st, B).stack[0].targets.len(), 2);
        assert_eq!(
            game.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: A,
                    amount: 3,
                    ..
                }
            )),
            1
        );
        game.pass_all();
        assert_eq!(game.st.zones.hands[0].len(), 1);
        let tapped = [A, B, C]
            .into_iter()
            .filter(|&p| {
                game.st
                    .object(game.find(p, Battlefield, "Test Grove Guard").unwrap())
                    .tapped
            })
            .count();
        assert_eq!(tapped, 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn zero_targets_still_resolves_but_losing_all_targets_fizzles() {
    for x in 0..=2 {
        let mut sc = scene(&[TAP, UNIT, RETURN]);
        sc.cards(A, Hand, &["Test Long Frost", "Test Evacuation"]);
        let mut ids = Vec::new();
        for _ in 0..x {
            ids.push(sc.card(B, Battlefield, "Test Grove Guard"));
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Long Frost").x(x);
        if x > 0 {
            s.respond(Response::Pick((0..x as usize).collect()));
        }
        s.pay();
        if x > 0 {
            s.cast("Test Evacuation").target_object(ids[0]).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(x == 1)
        );
        assert_eq!(
            s.st.zones.hands[0].len(),
            usize::from(x == 0) + usize::from(x != 1)
        );
        if x == 2 {
            assert!(s.st.object(ids[1]).tapped);
        }
    }
}

#[test]
fn up_to_x_keeps_the_announced_value_and_copy_changes_only_the_chosen_targets() {
    let mut sc = scene(&[PULSE, MIRROR]);
    sc.cards(A, Hand, &["Test Loose Sparks", "Test Split Prism"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Loose Sparks");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 6 });
    s.x(4);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    s.respond(Response::Pick(vec![1, 2])).pay();
    let id = s.st.stack[0].id;
    s.cast("Test Split Prism").target_object(id).pass_all();
    assert_eq!(s.st.stack.last().unwrap().x, 4);
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(C)
    }));
    s.target_player(A);
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 1, .. }));
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(A)
    }));
    s.target_player(B);
    assert_eq!(
        player_view(&s.st, C).stack[1].targets,
        [Target::Player(A), Target::Player(B)]
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 36);
    assert_eq!(s.st.player(B).life, 32);
    assert_eq!(s.st.player(C).life, 36);
}

#[test]
fn any_number_has_no_six_or_byte_sized_target_ceiling() {
    let mut sc = scene(&[ANY, UNIT]);
    let source = sc.card(A, Battlefield, "Test Sleep Stone");
    let ids = (0..258)
        .map(|_| sc.card(B, Battlefield, "Test Grove Guard"))
        .collect::<Vec<_>>();
    let mut s = Script::new(sc.build());
    let def = s.st.catalog.get(s.st.object(source).card);
    assert!(
        card_model::describe::ability_text(def, &def.abilities[0])
            .contains("any number of target creatures")
    );
    s.activate("Test Sleep Stone");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 258 });
    s.respond(Response::Pick((0..258).collect())).pass_all();
    assert!(ids.iter().all(|id| s.st.object(*id).tapped));
}

#[test]
fn one_or_more_requires_a_target_but_any_number_can_choose_none() {
    for required in [false, true] {
        let card = ANY.replace(
            "TargetMin$ 0",
            if required {
                "TargetMin$ 1"
            } else {
                "TargetMin$ 0"
            },
        );
        let mut sc = scene(&[&card, UNIT]);
        sc.card(A, Battlefield, "Test Sleep Stone");
        let s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            !required
        );
        let mut sc = scene(&[&card, UNIT]);
        sc.card(A, Battlefield, "Test Sleep Stone");
        let id = sc.card(B, Battlefield, "Test Grove Guard");
        let mut s = Script::new(sc.build());
        s.activate("Test Sleep Stone");
        if required {
            invalid(&mut s, Response::Pick(vec![]));
            s.target_object(id);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.object(id).tapped, required);
    }
}

#[test]
fn reject_uncounted_mismatched_and_unhandled_target_sets() {
    for card in [
        ANY.replace("Count$Valid Creature", "Count$Valid Land"),
        ANY.replace("Count$Valid Creature", "Count$CardPower"),
        ANY.replace("Count$Valid Creature", "Count$xPaid"),
        TAP.replace("ManaCost:X U", "ManaCost:U"),
        TAP.replace("TargetMin$ X", "TargetMin$ 1"),
        TAP.replace("DB$ Draw | NumCards$ 1", "DB$ Tap | ValidTgts$ Land"),
        PULSE.replace("NumDmg$ X", "NumDmg$ X | DividedAsYouChoose$ X"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn double_each_chosen_permanents_own_counters_in_one_batch() {
    use card_model::CounterKind::PlusOne;
    let card = "Name:Test Deep Tide\nManaCost:0\nTypes:Instant\n\
        A:SP$ MultiplyCounter | ValidTgts$ Permanent | TargetMin$ 0 | TargetMax$ X | Multiplier$ 2 | SpellDescription$ Text.\n\
        SVar:X:Count$Valid Permanent\nOracle:Text.";
    let mut sc = scene(&[card, UNIT]);
    let x = sc.card(A, Battlefield, "Test Grove Guard");
    let y = sc.card(B, Battlefield, "Test Grove Guard");
    let z = sc.card(B, Battlefield, "Test Grove Guard");
    for (id, n) in [(x, 1), (y, 2), (z, 3)] {
        sc.counters(id, PlusOne, n);
    }
    sc.card(A, Hand, "Test Deep Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test Deep Tide");
    let picks = s
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, o)| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } if [x, z].contains(id) => Some(i),
            _ => None,
        })
        .collect();
    s.respond(Response::Pick(picks)).pass_all();
    for (id, n) in [(x, 2), (y, 2), (z, 6)] {
        assert_eq!(s.st.object(id).counters_of(PlusOne), n);
    }
}

#[test]
fn a_remembered_group_returns_as_new_objects() {
    let card = "Name:Test Small Journey\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | TargetMin$ 0 | TargetMax$ X | RememberTargets$ True | SubAbility$ Return | SpellDescription$ Text.\n\
        SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ Finish\n\
        SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
        SVar:X:Count$Valid Creature.YouCtrl\nOracle:Exile any number of target creatures you control, then return those cards to the battlefield under their owners' control.";
    let mut sc = scene(&[card, UNIT]);
    let ids = (0..3)
        .map(|_| sc.card(A, Battlefield, "Test Grove Guard"))
        .collect::<Vec<_>>();
    sc.card(A, Hand, "Test Small Journey");
    let mut s = Script::new(sc.build());
    s.cast("Test Small Journey")
        .respond(Response::Pick(vec![0, 2]))
        .pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 9);
    assert!(s.st.zones.exile.is_empty());
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(s.st.zones.battlefield.contains(id), i == 1);
    }
}

#[test]
fn several_pieces_of_equipment_attach_to_one_host_and_phase_out_together() {
    let gear = "Name:Test Harness\nManaCost:0\nTypes:Artifact Equipment\nOracle:Text.";
    let host = "Name:Test Anchor\nManaCost:0\nTypes:Creature Human\nPT:3/3\n\
        A:AB$ Attach | Cost$ 1 | ValidTgts$ Equipment | TargetMin$ 0 | TargetMax$ MaxTargets | Object$ Targeted | Defined$ Self | SpellDescription$ Text.\n\
        SVar:MaxTargets:Count$Valid Equipment\nOracle:Text.";
    let phase = "Name:Test Shroud the Shore\nManaCost:0\nTypes:Instant\n\
        A:SP$ Phases | ValidTgts$ Permanent.nonLand+YouCtrl | TargetMin$ 0 | TargetMax$ MaxTgts | SpellDescription$ Text.\n\
        SVar:MaxTgts:Count$Valid Permanent.nonLand+YouCtrl\nOracle:Any number of target nonland permanents you control phase out.";
    let mut sc = scene(&[host, gear, phase]);
    let id = sc.card(A, Battlefield, "Test Anchor");
    let g1 = sc.card(A, Battlefield, "Test Harness");
    let g2 = sc.card(A, Battlefield, "Test Harness");
    sc.card(A, Hand, "Test Shroud the Shore");
    let mut s = Script::new(sc.build());
    s.activate("Test Anchor")
        .respond(Response::Pick(vec![0, 1]))
        .pay()
        .pass_all();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order(vec![0, 1]));
    }
    for g in [g1, g2] {
        assert_eq!(s.st.object(g).attached_to, Some(id));
    }
    s.cast("Test Shroud the Shore")
        .respond(Response::Pick(vec![0, 1]))
        .pass_all();
    for object in [id, g1, g2] {
        assert!(s.st.zones.phased_out.contains(&object));
    }
}

#[test]
fn an_optional_trigger_group_uses_each_player_only_once() {
    let card = "Name:Test Echo Shore\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rise | TriggerDescription$ Text.\n\
        SVar:Rise:DB$ Mill | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ MaxTgt | NumCards$ 2\n\
        SVar:MaxTgt:PlayerCountPlayers$Amount\nOracle:Text.";
    let mut sc = scene(&[card]);
    sc.card(A, Hand, "Test Echo Shore");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Shore").pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    s.respond(Response::Pick(vec![1, 2])).pass_all();
    assert_eq!(s.st.zones.graveyards[0].len(), 0);
    for p in [B, C] {
        assert_eq!(s.st.zones.graveyards[p.index()].len(), 2);
    }
}

// D-636. CR 608.2b, 701.24d. Shuffling is one instruction for the whole group.
const GATHER: &str = "Name:Test Gather Memories\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Library | TargetMin$ 0 | TargetMax$ Count | ValidTgts$ Creature.YouCtrl | Shuffle$ True | SpellDescription$ Text.\n\
    SVar:Count:Count$ValidGraveyard Creature.YouOwn\nOracle:Text.";
const FORGET: &str = "Name:Test Forget\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn only_your_creature_cards_move_and_the_group_shuffles_once() {
    let mut sc = scene(&[UNIT, GATHER]);
    let spell = sc.card(A, Hand, "Test Gather Memories");
    sc.card(B, Graveyard, "Test Grove Guard");
    sc.card(A, Graveyard, "Island");
    for _ in 0..3 {
        sc.card(A, Graveyard, "Test Grove Guard");
    }
    let mut s = Script::new(sc.build());
    let def = s.st.catalog.get(s.st.object(spell).card);
    let text = card_model::describe::ability_text(def, &def.abilities[0]);
    assert!(
        text.to_lowercase().contains(
            "shuffle any number of target creature cards from your graveyard into your library"
        ),
        "{text}"
    );
    s.cast("Test Gather Memories");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    invalid(&mut s, Response::Pick(vec![0, 0]));
    s.respond(Response::Pick(vec![2, 0])).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(
        s.st.objects
            .values()
            .filter(|o| o.owner == A && o.zone == Library)
            .count(),
        14
    );
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(s.find(B, Graveyard, "Test Grove Guard").is_some());
    assert!(s.find(A, Graveyard, "Test Grove Guard").is_some());
}

#[test]
fn zero_targets_still_shuffle_after_exiling_the_source() {
    let stone = GATHER
        .replace("Sorcery", "Artifact")
        .replace("SP$ ChangeZone", "AB$ ChangeZone | Cost$ Exile<1/CARDNAME>")
        .replace("Creature.", "Card.");
    let mut sc = scene(&[&stone]);
    sc.card(A, Battlefield, "Test Gather Memories");
    sc.card(A, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    s.activate("Test Gather Memories")
        .respond(Response::Pick(vec![]));
    assert!(s.find(A, Exile, "Test Gather Memories").is_some());
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(s.find(A, Graveyard, "Island").is_some());
}

#[test]
fn shuffle_only_if_the_targeted_spell_resolves() {
    for partial in [true, false] {
        let mut sc = scene(&[UNIT, GATHER, FORGET]);
        sc.card(A, Hand, "Test Gather Memories");
        sc.card(A, Hand, "Test Forget");
        let first = sc.card(A, Graveyard, "Test Grove Guard");
        if partial {
            sc.card(A, Graveyard, "Test Grove Guard");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Gather Memories")
            .respond(Response::Pick(if partial { vec![0, 1] } else { vec![0] }));
        s.cast("Test Forget")
            .target_object(first)
            .pass_all()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(partial)
        );
        assert!(s.find(A, Exile, "Test Grove Guard").is_some());
        assert_eq!(s.find(A, Library, "Test Grove Guard").is_some(), partial);
    }
}

#[test]
fn reject_mismatched_graveyard_count_and_other_destinations() {
    for card in [
        GATHER.replace("Creature.YouOwn", "Card.YouOwn"),
        GATHER.replace("YouCtrl", "OppCtrl"),
        GATHER.replace("Shuffle$ True", "Shuffle$ False"),
        GATHER.replace("Library", "Hand"),
        GATHER.replace("Shuffle$ True", "Shuffle$ True | LibraryPosition$ 1"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
