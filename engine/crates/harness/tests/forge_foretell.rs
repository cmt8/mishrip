//! D-236. Invented Forge scripts. See docs/rules-notes/d236-foretell.md.
mod knowledge;
use card_model::{CardDefId, FaceDown};
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::objects::SpecialExile;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Snow Bird\nManaCost:6 U\nTypes:Creature Bird\nPT:2/2\nK:Flying\nK:Foretell:U\nOracle:Flying\\nForetell {U}";
const BOLT: &str = "Name:Test Snowball\nManaCost:4 R\nTypes:Instant\nK:Foretell:1 U\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.\\nForetell {1}{U}";
const FILL: &str = "Name:Test Small Snowfall\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WIN: &str = "Name:Test Avalanche\nManaCost:0\nTypes:Instant\nA:SP$ WinsGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Snow Crash\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 40 | SpellDescription$ Text.\nOracle:Text.";

fn setup(players: u8, lands: usize, extra: &[&str]) -> Scenario {
    let mut cards = vec![BIRD, BOLT, FILL, WIN, LOSS];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&cards, &[]),
        236,
    );
    for i in 0..players {
        sc.library(PlayerId(i), "Island", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &vec!["Island"; lands]);
    sc
}
fn can_foretell(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Foretell{card} if *card==id))
}
fn foretell(s: &mut Script, id: ObjectId) -> ObjectId {
    s.pick(
        "foretell",
        |_, o| matches!(o,OptionDesc::Foretell{card} if *card==id),
    )
    .pay();
    *s.st.zones.exile.last().unwrap()
}
fn alternative(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==id))
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast foretold",
        |_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==id),
    );
}
fn to_step(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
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
    panic!("never reached {step:?}");
}

#[test]
fn public_information_is_identical_for_different_foretold_printings() {
    let mut previous = None;
    for name in ["Test Snow Bird", "Test Snowball"] {
        let mut sc = setup(2, 4, &[]);
        let hand = sc.card(P0, Zone::Hand, name);
        let start = sc.build();
        let actual = start.object(hand).card;
        let mut s = Script::new(start.clone());
        let id = foretell(&mut s, hand);
        let c = engine_core::layers::chars(&s.st, id);
        assert!(c.card_types.is_empty() && c.name.is_empty() && c.abilities.is_empty());
        assert_eq!((c.power, c.toughness, c.mana_cost), (None, None, None));
        let owner = seat_view(&s.st, Seat::Player(P0));
        assert_eq!(owner.exile[0].underneath, Some(actual));
        let mut reports = vec![];
        for seat in [Seat::Player(P1), Seat::Spectator] {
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
            assert!(view.decision.is_none());
            assert_eq!(view.exile[0].underneath, None);
            assert_eq!(view.exile[0].face_down, Some(FaceDown::Foretell));
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(seen.iter().any(|e| matches!(e,Event::MovedUnseen{old:HIDDEN,new,from:Zone::Hand,to:Zone::Exile,..} if *new==id)));
            assert!(seen.iter().any(
                |e| matches!(e,Event::Identified{object,card:CardDefId::FORETOLD,..} if *object==id)
            ));
            assert!(
                !seen
                    .iter()
                    .any(|e| matches!(e,Event::Identified{card,..} if *card==actual))
            );
            reports.push((view, seen));
        }
        if let Some(before) = previous {
            assert_eq!(before, reports);
        }
        previous = Some(reports);
    }
}

#[test]
fn any_priority_on_own_turn_then_an_instant_on_the_opponents_turn() {
    let mut sc = setup(2, 4, &[]);
    let card = sc.card(P0, Zone::Hand, "Test Snowball");
    let bird = sc.card(P0, Zone::Hand, "Test Snow Bird");
    sc.card(P0, Zone::Hand, "Test Small Snowfall");
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::BeginningOfCombat);
    s.cast("Test Small Snowfall").pay();
    assert!(can_foretell(&s, card));
    assert!(!alternative(&s, card));
    let id = foretell(&mut s, card);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.who(), P0);
    assert_eq!(
        s.st.object(id).special_exile,
        Some(SpecialExile::Foretold {
            turn: s.st.turn.turn_number
        })
    );
    s.pass_all();
    assert!(!alternative(&s, id));
    to_step(&mut s, P1, Step::Upkeep);
    s.pass();
    assert!(!can_foretell(&s, bird));
    assert!(alternative(&s, id));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut view = EventView::new(&loaded.st, Seat::Player(P1));
    for g in [&mut s, &mut loaded] {
        cast(g, id);
        g.target_player(P1).pay();
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Zone::Exile);
        assert_eq!(g.st.object(spell).face_down, None);
        assert_eq!(g.st.object(spell).special_exile, None);
        assert_eq!(g.name(spell), "Test Snowball");
        g.pass_all();
        assert_eq!(g.st.player(P1).life, 38);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
        2
    );
    let seen = view.redact(&loaded.events);
    let reveal = seen
        .iter()
        .position(|e| matches!(e,Event::Revealed{cards,..} if cards==&[id]))
        .unwrap();
    let movement = seen
        .iter()
        .position(|e| matches!(e,Event::ZoneChange{old,..} if *old==id))
        .unwrap();
    assert!(reveal < movement);
}

#[test]
fn distinguish_identical_objects_and_respect_spell_timing() {
    let mut sc = setup(2, 5, &[]);
    let a = sc.card(P0, Zone::Hand, "Test Snow Bird");
    let b = sc.card(P0, Zone::Hand, "Test Snow Bird");
    let mut s = Script::new(sc.build());
    let first = foretell(&mut s, a);
    to_step(&mut s, P1, Step::Upkeep);
    s.pass();
    assert!(!alternative(&s, first));
    to_step(&mut s, P0, Step::Upkeep);
    assert!(!alternative(&s, first));
    let second = foretell(&mut s, b);
    let v = seat_view(&s.st, Seat::Spectator);
    assert_ne!(v.exile[0].special_exile, v.exile[1].special_exile);
    assert_eq!((v.exile[0].id, v.exile[1].id), (first, second));
    to_step(&mut s, P0, Step::PrecombatMain);
    assert!(alternative(&s, first) && !alternative(&s, second));
    cast(&mut s, first);
    s.pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Snow Bird").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
        1
    );
    assert_eq!(s.st.zones.exile, [second]);
}

#[test]
fn game_end_or_a_departing_owner_reveals_the_card_even_after_loading() {
    for lost in [true, false] {
        let mut sc = setup(3, 2, &[]);
        let hand = sc.card(P0, Zone::Hand, "Test Snow Bird");
        let spell = if lost {
            "Test Snow Crash"
        } else {
            "Test Avalanche"
        };
        sc.card(P0, Zone::Hand, spell);
        let mut s = Script::new(sc.build());
        let printing = s.st.object(hand).card;
        let id = foretell(&mut s, hand);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mut observer = EventView::new(&s.st, Seat::Spectator);
        s.cast(spell);
        if !lost {
            s.target_player(P0);
        }
        s.pay().pass_all();
        let seen = observer.redact(&s.events);
        assert!(seen.iter().any(
            |e| matches!(e,Event::Identified{object,card,..} if *object==id && *card==printing)
        ));
        assert!(
            seen.iter()
                .any(|e| matches!(e,Event::Revealed{player:P0,cards} if cards.contains(&id)))
        );
        if lost {
            assert!(!s.st.in_game(P0) && !s.st.is_over());
            assert!(!s.st.objects.contains_key(&id));
        } else {
            assert!(s.st.is_over());
            assert_eq!(
                seat_view(&s.st, Seat::Spectator).exile[0].underneath,
                Some(printing)
            );
        }
    }
}

#[test]
fn fixed_cost_is_independent_of_spell_prohibitions_and_targets() {
    let lock = "Name:Test Ice Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
    for lands in [1, 4] {
        let mut sc = setup(2, lands, &[lock]);
        sc.card(P1, Zone::Battlefield, "Test Ice Lock");
        let hand = sc.card(P0, Zone::Hand, "Test Snowball");
        let mut s = Script::new(sc.build());
        assert_eq!(can_foretell(&s, hand), lands >= 2);
        if lands >= 2 {
            let id = foretell(&mut s, hand);
            to_step(&mut s, P0, Step::Upkeep);
            assert!(!alternative(&s, id));
        }
    }
}

#[test]
fn mismatched_variable_or_nonmana_costs_are_rejected() {
    for change in ["0", "X", "R", "U PayLife<2>", "no cost", "U\nK:Foretell:U"] {
        assert!(
            !forge_test_blockers(&BIRD.replace("K:Foretell:U", &format!("K:Foretell:{change}")))
                .is_empty(),
            "{change}"
        );
    }
}

#[test]
fn a_zero_foretell_cost_replaces_only_the_mana_cost_of_the_spell() {
    let free = "Name:Test Seed of Winter\nManaCost:5 U\nTypes:Sorcery\nK:Foretell:0\n\
        A:SP$ GainLife | Cost$ 5 U PayLife<2> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.\\nForetell {0}";
    let mut sc = setup(2, 2, &[free]);
    let hand = sc.card(P0, Zone::Hand, "Test Seed of Winter");
    let other = sc.card(P0, Zone::Exile, "Test Seed of Winter");
    let mut s = Script::new(sc.build());
    let id = foretell(&mut s, hand);
    assert!(!alternative(&s, id));
    to_step(&mut s, P0, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    assert!(!alternative(&s, other));
    cast(&mut s, id);
    s.pay();
    assert_eq!(s.st.player(P0).life, 38);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
        1
    );
}
// D-1257. CR 702.143c. A branch on being foretold is distinct from a
// generic exile-origin test or the alternative price the spell used.
const CALL: &str = "Name:Test Alpine Call\nManaCost:U\nTypes:Sorcery\nK:Foretell:U\n\
 A:SP$ ChooseType | Type$ Creature | Defined$ You | SubAbility$ Check | SpellDescription$ Text.\n\
 SVar:Check:DB$ Branch | BranchConditionSVar$ Flag | BranchConditionSVarCompare$ GE1 | TrueSubAbility$ Every | FalseSubAbility$ Some\n\
 SVar:Some:DB$ ChangeZone | ChangeType$ Creature.ChosenType+YouOwn | Origin$ Graveyard | Destination$ Battlefield | ChangeNum$ 2 | Hidden$ True\n\
 SVar:Every:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.ChosenType+YouOwn\n\
 SVar:Flag:Count$Foretold.1.0\nOracle:Choose a creature type. Return up to two of your creature cards of the chosen type from your graveyard to the battlefield. If foretold, return all matching cards instead.\\nForetell {U}";
const HARE: &str = "Name:Test Snow Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:1/1\nOracle:Text.";
const ECHO: &str = "Name:Test Alpine Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Alpine Call";
fn choose_kind(s: &mut Script, kind: &str) {
    s.pick(
        "creature type",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()==kind),
    );
}
fn alpine_scene() -> Scenario {
    let mut sc = setup(2, 2, &[CALL, HARE, ECHO]);
    sc.card(P0, Zone::Hand, NAME);
    sc.cards(P0, Zone::Graveyard, &["Test Snow Bird"; 3]);
    sc.card(P0, Zone::Graveyard, "Test Snow Hare");
    sc.card(P1, Zone::Graveyard, "Test Snow Bird");
    sc
}
#[test]
fn cr_702_143c_a_cast_from_hand_can_return_up_to_two_matching_cards() {
    for n in 0..=2 {
        let mut s = Script::new(alpine_scene().build());
        let text =
            card_model::describe::rules_text(s.st.card_def(s.find(P0, Zone::Hand, NAME).unwrap()))
                .join(" ");
        assert!(
            text.contains("this spell was foretold") && text.contains("of the chosen type"),
            "{text}"
        );
        s.cast(NAME).pay().pass_all();
        choose_kind(&mut s, "Bird");
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 3);
        assert!(
            s.decision()
                .validate(&Response::Pick(vec![0, 1, 2]))
                .is_err()
        );
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.zones.battlefield.len(), 2 + n);
        assert!(s.find(P1, Zone::Graveyard, "Test Snow Bird").is_some());
        assert!(s.find(P0, Zone::Graveyard, "Test Snow Hare").is_some());
    }
}
#[test]
fn cr_707_10_a_copy_makes_its_own_type_choice_but_was_never_foretold() {
    let mut sc = alpine_scene();
    sc.card(P0, Zone::Hand, "Test Alpine Echo");
    let mut s = Script::new(sc.build());
    let hand = s.find(P0, Zone::Hand, NAME).unwrap();
    let id = foretell(&mut s, hand);
    to_step(&mut s, P1, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    cast(&mut s, id);
    s.pay()
        .cast("Test Alpine Echo")
        .target(NAME)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.object(s.st.stack[0].id).arrived.cast.unwrap().foretold);
    assert!(s.st.object(s.st.stack[1].id).arrived.cast.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        choose_kind(game, "Rabbit");
        assert_eq!(game.kind(), ChoiceKind::ChooseCards);
        assert_eq!(game.options().len(), 1);
        game.respond(Response::Pick(vec![0])).pass_all();
        choose_kind(game, "Bird");
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(game.st.zones.battlefield.len(), 6);
        assert!(game.find(P1, Zone::Graveyard, "Test Snow Bird").is_some());
        assert!(game.find(P0, Zone::Graveyard, "Test Snow Bird").is_none());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn unsupported_foretold_branches_fail_closed() {
    for unsupported in [
        CALL.replace("K:Foretell:U\n", ""),
        CALL.replace("Count$Foretold.1.0", "Count$Foretold.1.0.0"),
        CALL.replace("Count$Foretold.1.0", "Count$Foretold.X.0"),
    ] {
        assert!(!forge_test_blockers(&unsupported).is_empty());
    }
}
// D-1265. Foretell from a grant in hand.
const LAMP: &str = "Name:Test North Lamp\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | AffectedZone$ Hand | Affected$ Card.nonLand+YouOwn+withoutForetell | AddKeyword$ Foretell | Description$ Text.\n\
 T:Mode$ Foretell | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
 SVar:Glow:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const END: &str = "Name:Test North Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";
const MODAL: &str = "Name:Test North Walker\nManaCost:5 U\nTypes:Creature Bird\nPT:2/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
 Name:Test North Rain\nManaCost:3 U\nTypes:Instant\n\
 A:SP$ GainLife | Cost$ 3 U PayLife<2> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:As an additional cost to cast this spell, pay 2 life.\\nYou gain 4 life.";
const SHORE: &str = "Name:Test North Form\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
 Name:Test North Bank\nManaCost:no cost\nTypes:Land Island\nOracle:";
const VARIABLE: &str = "Name:Test North Beam\nManaCost:X U\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";

#[test]
fn cr_702_143e_keep_the_granted_price_after_the_source_leaves() {
    let mut sc = setup(2, 4, &[LAMP, END, MODAL]);
    let lamp = sc.card(P0, Zone::Battlefield, "Test North Lamp");
    let card = sc.card(P0, Zone::Hand, "Test North Walker");
    let land = sc.card(P0, Zone::Hand, "Island");
    sc.card(P0, Zone::Hand, "Test North Wind");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let text = card_model::describe::rules_text(s.st.card_def(lamp)).join(" ");
    assert!(
        text.contains("hand without foretell")
            && text.contains("reduced by {2}")
            && text.contains("Whenever you foretell a card"),
        "{text}"
    );
    assert!(!can_foretell(&s, land));
    let id = foretell(&mut s, card);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!alternative(&s, id));
    for seat in [Seat::Spectator, Seat::Player(P1)] {
        let mut client = EventView::new(&start, seat);
        let mut knowledge = knowledge::Model::new(&start, seat);
        for e in &s.events {
            knowledge.check(e, &client.redact(std::slice::from_ref(e)));
        }
        let view = seat_view(&s.st, seat);
        knowledge.check_view(&s.st, &view);
        assert_eq!(view.exile[0].underneath, None);
        assert_eq!(
            view.exile[0].special_exile,
            Some(SpecialExile::ForetoldForLess { turn: 1 })
        );
        assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
    }
    s.pass_all()
        .cast("Test North Wind")
        .target("Test North Lamp")
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    assert!(!can_foretell(&s, land));
    to_step(&mut s, P1, Step::Upkeep);
    s.pass();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        let options: Vec<_> = game
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                } if *card == id => Some((*face, *ability)),
                _ => None,
            })
            .collect();
        assert_eq!(options, [(1, card_model::AbilityId::GRANTED_FORETELL)]);
        cast(game, id);
        game.pay();
        assert_eq!(game.st.stack.len(), 1);
        let spell = game.st.stack[0].id;
        assert_eq!(game.name(spell), "Test North Rain");
        assert!(game.st.object(spell).arrived.cast.unwrap().foretold);
        assert_eq!(game.st.player(P0).life, 41);
        game.pass_all();
        assert_eq!(game.st.player(P0).life, 45);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_702_143a_grants_never_stack_or_overwrite_a_printed_price() {
    let mut sc = setup(2, 2, &[LAMP, SHORE]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test North Lamp", "Test North Lamp"],
    );
    let card = sc.card(P0, Zone::Hand, "Test Snow Bird");
    let shore = sc.card(P0, Zone::Hand, "Test North Form");
    let mut s = Script::new(sc.build());
    for id in [card, shore] {
        assert_eq!(
            s.options()
                .iter()
                .filter(|o| matches!(o,OptionDesc::Foretell{card} if *card==id))
                .count(),
            1
        );
    }
    let id = foretell(&mut s, card);
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 46);
    assert!(matches!(
        s.st.object(id).special_exile,
        Some(SpecialExile::Foretold { .. })
    ));
    to_step(&mut s, P0, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    assert!(s.has(|_,o|matches!(o,OptionDesc::CastWith{card,ability,..} if *card==id && *ability!=card_model::AbilityId::GRANTED_FORETELL)));
    cast(&mut s, id);
    s.pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Snow Bird").is_some());
}

#[test]
fn granted_foretell_is_a_spell_price_and_keeps_x() {
    for (name, def) in [("Test North Beam", VARIABLE), ("Test North Form", SHORE)] {
        let mut sc = setup(2, 3, &[LAMP, def]);
        sc.card(P0, Zone::Battlefield, "Test North Lamp");
        let card = sc.card(P0, Zone::Hand, name);
        let mut s = Script::new(sc.build());
        let id = foretell(&mut s, card);
        s.pass_all();
        to_step(&mut s, P0, Step::Upkeep);
        to_step(&mut s, P0, Step::PrecombatMain);
        assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLandFace{card,..} if *card==id)));
        cast(&mut s, id);
        if def == VARIABLE {
            s.x(2).pay();
            assert_eq!(s.st.stack[0].x, 2);
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
                1
            );
            s.pass_all();
            assert_eq!(s.st.player(P0).life, 45);
        } else {
            s.pay().pass_all();
            assert!(s.find(P0, Zone::Battlefield, name).is_some());
        }
    }
}

#[test]
fn unsupported_forecasts_stay_blocked() {
    for bad in [
        LAMP.replace("+withoutForetell", ""),
        LAMP.replace("AffectedZone$ Hand", "AffectedZone$ Exile"),
        LAMP.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        LAMP.replace(
            "Foretell | Description",
            "Foretell | AffectedDefined$ Self | Description",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}")
    }
}
#[test]
fn grant_never_converts_an_absent_price_or_colored_cost_to_free() {
    for (mana, legal) in [("no cost", false), ("2 R", false), ("2", true)] {
        let raw = format!(
            "Name:Test Northern Dust\nManaCost:{mana}\nTypes:Creature Cat\nPT:2/1\nK:Suspend:2:U\nOracle:Text."
        );
        let mut sc = setup(2, 2, &[LAMP, &raw]);
        sc.card(P0, Zone::Battlefield, "Test North Lamp");
        let card = sc.card(P0, Zone::Hand, "Test Northern Dust");
        let mut s = Script::new(sc.build());
        let id = foretell(&mut s, card);
        s.pass_all();
        to_step(&mut s, P0, Step::Upkeep);
        to_step(&mut s, P0, Step::PrecombatMain);
        assert_eq!(alternative(&s, id), legal);
        if legal {
            cast(&mut s, id);
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass_all();
            assert!(
                s.find(P0, Zone::Battlefield, "Test Northern Dust")
                    .is_some()
            );
        }
    }
}

// D-2549. CR 406.3, 702.143f, 708.9. Test a mixed batch.
// Older replay logs have extra information in engine truth only.
#[test]
fn unrelated_face_down_exile_stays_private_during_the_final_reveal() {
    use engine_core::DecisionVersion::{V1, V2, V3};
    for version in [V1, V2, V3] {
        for lost in [false, true] {
            let mut sc = setup(3, 2, &[]);
            sc.st.config.decision_version = version;
            let mut hidden = Vec::new();
            for how in [FaceDown::Exiled, FaceDown::Hideaway] {
                let id = sc.card(P0, Zone::Exile, "Island");
                sc.st.objects.get_mut(&id).unwrap().face_down = Some(how);
                hidden.push(id);
            }
            let hand = sc.card(P0, Zone::Hand, "Test Snow Bird");
            let spell = if lost {
                "Test Snow Crash"
            } else {
                "Test Avalanche"
            };
            sc.card(P0, Zone::Hand, spell);
            let mut s = Script::new(sc.build());
            let public = foretell(&mut s, hand);
            let st = load_json(&save_json(&s.st)).unwrap();
            let mut s = Script::new(st.clone());
            s.cast(spell);
            if !lost {
                s.target_player(P0);
            }
            s.pay().pass_all();
            assert_eq!(s.st.is_over(), !lost);
            assert_eq!(s.st.in_game(P0), !lost);
            let revealed = |events: &[Event]| {
                events
                    .iter()
                    .flat_map(|e| match e {
                        Event::Revealed { cards, .. } => cards.as_slice(),
                        _ => &[],
                    })
                    .copied()
                    .collect::<Vec<_>>()
            };
            let truth = revealed(&s.events);
            assert!(truth.contains(&public));
            for &id in &hidden {
                assert_eq!(truth.contains(&id), version != V3);
            }
            for seat in [Seat::Spectator, Seat::Player(P0), Seat::Player(P1)] {
                let mut observer = EventView::new(&st, seat);
                let events = observer.redact(&s.events);
                assert_eq!(revealed(&events), [public]);
                assert!(
                    events
                        .iter()
                        .any(|e| matches!(e,Event::Identified{object,..} if *object==public))
                );
                assert!(
                    !events.iter().any(
                        |e| matches!(e,Event::Identified{object,..} if hidden.contains(object))
                    )
                );
                let view = seat_view(&s.st, seat);
                for o in &view.exile {
                    if hidden.contains(&o.id) {
                        assert!(o.underneath.is_none());
                    }
                    if o.id == public {
                        assert!(o.underneath.is_some());
                    }
                }
                knowledge::Model::new(&s.st, seat).check_view(&s.st, &view);
            }
        }
    }
}
