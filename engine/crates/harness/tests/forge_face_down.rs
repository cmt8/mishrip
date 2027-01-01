//! D-203. See docs/rules-notes/d203-face-down.md. Only invented scripts.
use card_model::{CardDefId, CardType, CounterKind, FaceDown, Keyword, TurnUpKind};
use engine_core::client::{EventView, Seat};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Hidden Bird\nManaCost:6 U\nTypes:Creature Bird\nPT:4/5\nK:Flying\nK:Morph:U\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Mend | TriggerDescription$ Text.\n\
 SVar:Mend:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const CAT: &str = "Name:Test Hidden Cat\nManaCost:5 G G\nTypes:Creature Cat\nPT:1/1\nK:Megamorph:1 U\nOracle:Text.";
const SPY: &str =
    "Name:Test Hidden Spy\nManaCost:4 U\nTypes:Creature Rogue\nPT:3/2\nK:Disguise:U\nOracle:Text.";
const BOUNCE: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Still Pool\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PARRY: &str = "Name:Test Parry\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn setup(other: &[&str], islands: usize) -> Scenario {
    let mut all = vec![BIRD, CAT, SPY, BOUNCE, MIRROR, PARRY];
    all.extend_from_slice(other);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 203);
    sc.turn(P, Step::PrecombatMain);
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..islands {
        sc.card(P, Battlefield, "Island");
    }
    sc
}

fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card == id),
    )
    .pay();
}

fn can_turn(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object == id))
}

fn turn(s: &mut Script, id: ObjectId) {
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object == id),
    )
    .pay();
}

fn hidden(s: &Script) -> ObjectId {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|id| s.st.object(*id).face_down.is_some())
        .unwrap()
}

#[test]
fn opponent_and_spectator_cannot_distinguish_morph_from_megamorph() {
    // CR 708.4–6. Same public objects and decisions with different cards.
    let mut observations = Vec::new();
    for name in ["Test Hidden Bird", "Test Hidden Cat"] {
        let mut sc = setup(&[], 5);
        let card = sc.card(P, Hand, name);
        let st = sc.build();
        let printed = st.object(card).card;
        let mut public = EventView::new(&st, Seat::Spectator);
        let mut opponent = EventView::new(&st, Seat::Player(Q));
        let mut s = Script::new(st);
        cast(&mut s, card);
        let spell = s.st.stack[0].id;
        let c = chars(&s.st, spell);
        assert!(c.is(CardType::Creature));
        assert!(c.name.is_empty() && c.mana_cost.is_none() && c.colors.is_empty());
        assert!(c.subtypes.is_empty() && c.abilities.is_empty() && c.keywords.is_empty());
        assert_eq!(
            (c.power, c.toughness, c.mana_value()),
            (Some(2), Some(2), 0)
        );
        let a = seat_view(&s.st, Seat::Spectator);
        assert_eq!(a.stack[0].card, CardDefId::FACE_DOWN);
        assert!(a.stack[0].underneath.is_none());
        assert_eq!(
            seat_view(&s.st, Seat::Player(P)).stack[0].underneath,
            Some(printed)
        );
        s.pass_all();
        let id = hidden(&s);
        assert_ne!(id, spell);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(P).life, 40);
        assert_eq!(chars(&s.st, id).power, Some(2));
        assert!(can_turn(&s, id));
        let b = seat_view(&s.st, Seat::Player(Q));
        let obj = b.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(obj.face_down, Some(FaceDown::Morph));
        assert!(obj.underneath.is_none() && obj.printed.is_none());
        assert_eq!(obj.card, CardDefId::FACE_DOWN);
        for seat in [Seat::Player(P), Seat::Everyone] {
            assert_eq!(
                seat_view(&s.st, seat)
                    .battlefield
                    .iter()
                    .find(|o| o.id == id)
                    .unwrap()
                    .underneath,
                Some(printed)
            );
        }
        let events = public.redact(&s.events);
        assert_eq!(opponent.redact(&s.events), events);
        assert!(events.iter().any(|e|matches!(e,Event::Identified{object,card,..} if *object==id && *card==CardDefId::FACE_DOWN)));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e,Event::Identified{card,..} if *card==printed))
        );
        observations.push((a, b, events));
    }
    assert_eq!(observations[0], observations[1]);
}

#[test]
fn turning_up_with_a_spell_pending_preserves_identity_effects_and_priority() {
    // CR 116.2b, 117.3c, 708.8. The Bird's printed entry trigger never fires.
    let mut sc = setup(&[], 4);
    let bird = sc.card(P, Hand, "Test Hidden Bird");
    sc.card(Q, Hand, "Test Lift");
    let mut s = Script::new(sc.build());
    cast(&mut s, bird);
    s.pass_all();
    let id = hidden(&s);
    s.pass();
    assert!(!can_turn(&s, id));
    s.cast("Test Lift").target_object(id).pay().pass();
    assert_eq!(s.who(), P);
    let mut public = EventView::new(&s.st, Seat::Spectator);
    let mark = s.events.len();
    let before = s.st.state_hash();
    let bad = s.options().len();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![bad])).is_err());
    assert_eq!(before, s.st.state_hash());
    s.pick("turn up", |_, o| {
        matches!(
            o,
            OptionDesc::TurnFaceUp {
                kind: TurnUpKind::Morph,
                ..
            }
        )
    });
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pay();
    copy.pay();
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(s.who(), P);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.name(id), "Test Hidden Bird");
    assert!(chars(&s.st, id).has(Keyword::Flying));
    assert!(s.st.object(id).summoning_sick);
    assert!(!can_turn(&s, id));
    let events = public.redact(&s.events[mark..]);
    assert!(events.iter().any(|e|matches!(e,Event::Identified{object,card,..} if *object==id && *card==s.st.object(id).card)));
    assert!(
        events
            .iter()
            .any(|e| matches!(e,Event::TurnedFaceUp{object} if *object==id))
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::ZoneChange { .. } | Event::MovedUnseen { .. }))
    );
    s.pass_all();
    assert!(s.find(P, Hand, "Test Hidden Bird").is_some());
    assert_eq!(s.st.player(P).life, 40);
}

#[test]
fn megamorph_cost_and_replaceable_counter_are_separate_from_cast_cost() {
    for n in [2, 3, 4, 5] {
        let mut sc = setup(&[], n);
        let card = sc.card(P, Hand, "Test Hidden Cat");
        let mut s = Script::new(sc.build());
        if n < 3 {
            assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFaceDown { .. })));
            continue;
        }
        cast(&mut s, card);
        s.pass_all();
        let id = hidden(&s);
        assert_eq!(can_turn(&s, id), n >= 5);
        if n == 5 {
            turn(&mut s, id);
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
            assert_eq!(chars(&s.st, id).power, Some(2));
            assert_eq!(s.name(id), "Test Hidden Cat");
        }
    }
}

#[test]
fn disguise_has_public_ward_and_a_copy_keeps_only_the_copiable_values() {
    let mut sc = setup(&[], 4);
    let card = sc.card(P, Hand, "Test Hidden Spy");
    sc.card(P, Hand, "Test Still Pool");
    sc.cards(Q, Hand, &["Test Lift"; 2]);
    let mut s = Script::new(sc.build());
    cast(&mut s, card);
    s.pass_all();
    let id = hidden(&s);
    s.cast("Test Still Pool").target_object(id).pay().pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|x| s.st.object(*x).is_token)
            .unwrap();
    assert!(s.st.object(token).face_down.is_none());
    assert!(!can_turn(&s, token));
    for o in [id, token] {
        let c = chars(&s.st, o);
        assert_eq!(c.abilities.len(), 1);
        assert_eq!(c.abilities[0].card, CardDefId::DISGUISED);
        assert!(c.name.is_empty());
        s.pass().cast("Test Lift").target_object(o).pay();
        assert_eq!(s.st.stack.len(), 2);
        let v = seat_view(&s.st, Seat::Player(Q));
        assert_eq!(v.stack.last().unwrap().card, CardDefId::DISGUISED);
        s.pass_all();
        assert!(s.st.stack.is_empty() && s.st.still_there(o));
    }
    turn(&mut s, id);
    assert!(
        chars(&s.st, id)
            .abilities
            .iter()
            .all(|a| a.card != CardDefId::DISGUISED)
    );
    assert_eq!(chars(&s.st, token).power, Some(2));
    assert_eq!(chars(&s.st, token).abilities[0].card, CardDefId::DISGUISED);
}

#[test]
fn reveal_the_printing_before_counter_bounce_or_game_end_even_after_loading() {
    const WIN: &str = "Name:Test Prize\nManaCost:0\nTypes:Instant\nA:SP$ WinsGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
    for end in ["Test Parry", "Test Lift", "Test Prize"] {
        let mut sc = setup(&[WIN], 3);
        let bird = sc.card(P, Hand, "Test Hidden Bird");
        sc.card(P, Hand, end);
        let mut s = Script::new(sc.build());
        let printed = s.st.object(bird).card;
        cast(&mut s, bird);
        let id = if end == "Test Parry" {
            s.st.stack[0].id
        } else {
            s.pass_all();
            hidden(&s)
        };
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mut ev = EventView::new(&s.st, Seat::Spectator);
        s.cast(end);
        if end == "Test Prize" {
            s.target_player(P);
        } else {
            s.target_object(id);
        }
        s.pay().pass_all();
        let seen = ev.redact(&s.events);
        let reveal = seen
            .iter()
            .position(
                |e| matches!(e,Event::Identified{object,card,..} if *object==id && *card==printed),
            )
            .unwrap();
        let exit = seen
            .iter()
            .position(|e| {
                matches!(e, Event::GameOver { .. })
                    || matches!(e,Event::ZoneChange{old,..}|Event::MovedUnseen{old,..} if *old==id)
            })
            .unwrap();
        assert!(reveal < exit);
        match end {
            "Test Parry" => assert!(s.find(P, Graveyard, "Test Hidden Bird").is_some()),
            "Test Lift" => assert!(s.find(P, Hand, "Test Hidden Bird").is_some()),
            _ => assert_eq!(s.st.result.unwrap().winner, Some(P)),
        }
    }
}

#[test]
fn a_copy_of_the_spell_is_a_nameless_face_up_token() {
    const TWIN: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
    let mut sc = setup(&[TWIN], 4);
    let bird = sc.card(P, Hand, "Test Hidden Bird");
    sc.card(P, Hand, "Test Twin");
    let mut s = Script::new(sc.build());
    cast(&mut s, bird);
    let spell = s.st.stack[0].id;
    s.cast("Test Twin").target_object(spell).pay().pass_all();
    let stack = seat_view(&s.st, Seat::Spectator).stack;
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[0].face_down, Some(FaceDown::Morph));
    assert!(stack[1].face_down.is_none());
    assert!(
        stack
            .iter()
            .all(|s| s.card == CardDefId::FACE_DOWN && s.name.is_empty())
    );
    s.pass_all().pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| s.st.object(*id).is_token)
            .unwrap();
    assert!(chars(&s.st, token).name.is_empty());
    assert!(can_turn(&s, hidden(&s)));
    assert!(!can_turn(&s, token));
    assert_eq!(s.st.player(P).life, 40);
}

#[test]
fn restrictions_apply_to_the_proposed_spell_and_the_face_up_permanent() {
    const SILENCE: &str = "Name:Test Silence Field\nManaCost:1\nTypes:Enchantment\n\
     S:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    const DELL: &str = "Name:Test Dell\nManaCost:no cost\nTypes:Land\nK:Morph:0\nOracle:Text.";
    const CHEAP: &str = "Name:Test Bargain\nManaCost:1\nTypes:Artifact\n\
     S:Mode$ ReduceCost | ValidCard$ Creature | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&[SILENCE, DELL, CHEAP], 5);
    sc.card(P, Battlefield, "Test Silence Field");
    sc.card(P, Battlefield, "Test Bargain");
    let bird = sc.card(P, Hand, "Test Hidden Bird");
    let land = sc.card(P, Hand, "Test Dell");
    let mut s = Script::new(sc.build());
    cast(&mut s, bird);
    s.pass_all();
    let first = hidden(&s);
    // The face-up creature would lose its morph ability.
    assert!(!can_turn(&s, first));
    assert!(s.has(|_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land)));
    cast(&mut s, land);
    s.pass_all();
    let second =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|x| *x != first && s.st.object(*x).face_down.is_some())
            .unwrap();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|x| s.st.object(**x).tapped)
            .count(),
        4
    );
    // Face up, this one would be a land and would retain its ability.
    turn(&mut s, second);
    assert!(chars(&s.st, second).is(CardType::Land));
    assert_eq!(s.st.player(P).lands_played_this_turn, 0);
}

#[test]
fn the_current_controller_can_inspect_and_turn_up_a_stolen_permanent() {
    const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[TAKE], 4);
    let card = sc.card(P, Hand, "Test Hidden Bird");
    sc.card(Q, Hand, "Test Borrow");
    sc.card(Q, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    cast(&mut s, card);
    s.pass_all();
    let id = hidden(&s);
    s.pass()
        .cast("Test Borrow")
        .target_object(id)
        .pay()
        .pass_all();
    let printed = s.st.object(id).card;
    for (seat, expected) in [
        (Seat::Player(P), None),
        (Seat::Player(Q), Some(printed)),
        (Seat::Spectator, None),
    ] {
        let v = seat_view(&s.st, seat);
        assert_eq!(
            v.battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .underneath,
            expected
        );
    }
    assert_eq!(s.who(), P);
    assert!(!can_turn(&s, id));
    s.pass();
    turn(&mut s, id);
    assert_eq!(chars(&s.st, id).controller, Q);
    assert_eq!(s.st.object(id).owner, P);
}

#[test]
fn unsupported_shapes_stay_blocked_and_morph_mana_counts_for_identity() {
    let catalog = forge_test_catalog(&[CAT], &[]);
    let def = catalog.get(catalog.find("Test Hidden Cat").unwrap());
    assert!(card_model::color_identity(def).contains(&card_model::Color::Blue));
    assert!(
        card_model::describe::rules_text(def)
            .iter()
            .any(|r| r == "Megamorph {1}{U}")
    );
    for k in [
        "Morph:",
        "Morph:X U",
        "Morph:PayLife<2>",
        "Morph:U:Extra",
        "Megamorph:no cost",
        "Disguise:U\nK:Morph:G",
    ] {
        let text = BIRD.replace("Morph:U", k);
        assert!(!forge_test_blockers(&text).is_empty(), "{k}");
    }
}

#[test]
fn face_up_cast_keeps_its_printed_entry_trigger_and_is_never_concealed() {
    let mut sc = setup(&[], 7);
    sc.card(P, Hand, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Hidden Bird").pay().pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 45);
    let id = s.find(P, Battlefield, "Test Hidden Bird").unwrap();
    assert!(!can_turn(&s, id));
    assert!(!s.events.iter().any(|e| matches!(e, Event::FaceDown { .. })));
}

#[test]
fn morph_can_cast_a_land_as_a_creature_from_another_zone() {
    const DELL: &str = "Name:Test Dell\nManaCost:no cost\nTypes:Land\nK:Morph:1\nOracle:Text.";
    const PERMISSION: &str = "Name:Test Oracle\nManaCost:2\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ Player | Description$ Text.\n\
        S:Mode$ Continuous | Affected$ Creature.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&[DELL, PERMISSION], 4);
    sc.card(P, Battlefield, "Test Oracle");
    let card = sc.card(P, Library, "Test Dell");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLand{card:c} if *c==card)));
    cast(&mut s, card);
    s.pass_all();
    let id = hidden(&s);
    turn(&mut s, id);
    assert_eq!(s.name(id), "Test Dell");
    assert_eq!(s.st.player(P).lands_played_this_turn, 0);
}

#[test]
fn the_megamorph_counter_is_an_effect_and_can_be_doubled() {
    const DOUBLE: &str = "Name:Test Double\nManaCost:1\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
        SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let mut sc = setup(&[DOUBLE], 5);
    sc.card(P, Battlefield, "Test Double");
    let card = sc.card(P, Hand, "Test Hidden Cat");
    let mut s = Script::new(sc.build());
    cast(&mut s, card);
    s.pass_all();
    let id = hidden(&s);
    turn(&mut s, id);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(chars(&s.st, id).power, Some(3));
}

#[test]
fn private_inspection_while_phased_out_and_public_identification_on_turning_up() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = setup(&[], 4);
    let card = sc.card(P, Hand, "Test Hidden Bird");
    let st = sc.build();
    let mut events = EventView::new(&st, Seat::Spectator);
    let mut narrator =
        harness::text::Narrator::new(st.catalog.clone(), &seat_view(&st, Seat::Spectator));
    let mut s = Script::new(st);
    cast(&mut s, card);
    s.pass_all();
    let id = hidden(&s);
    let log = narrator.lines(&events.redact(&s.events)).join("\n");
    assert!(!log.contains("Test Hidden Bird"));
    let mut phased = s.st.clone();
    execute(&mut phased, GameAction::PhaseOut { objects: vec![id] });
    let printed = s.st.object(id).card;
    for (seat, expected) in [
        (Seat::Player(P), Some(printed)),
        (Seat::Player(Q), None),
        (Seat::Spectator, None),
    ] {
        let v = seat_view(&phased, seat);
        assert_eq!(v.phased_out[0].underneath, expected);
    }
    let mark = s.events.len();
    turn(&mut s, id);
    let log = narrator.lines(&events.redact(&s.events[mark..])).join("\n");
    assert!(log.contains("Test Hidden Bird"), "{log}");
}

// D-205. CR 603.10. See docs/rules-notes/d205-turn-up-triggers.md.
#[test]
fn newly_visible_trigger_targets_after_turning_up_and_survives_removal() {
    const HUNTER: &str = "Name:Test Hunter\nManaCost:4 R\nTypes:Creature Warrior\nPT:3/3\nK:Disguise:1\n\
        T:Mode$ TurnFaceUp | ValidCard$ Card.Self | Execute$ Hit | TriggerDescription$ Text.\n\
        SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
    let mut sc = setup(&[HUNTER], 4);
    let hunter = sc.card(P, Hand, "Test Hunter");
    sc.card(Q, Hand, "Test Lift");
    let mut s = Script::new(sc.build());
    cast(&mut s, hunter);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    let id = hidden(&s);
    turn(&mut s, id);
    s.target_player(Q);
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Lift")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.find(P, Hand, "Test Hunter").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(Q).life, 38);
    assert!(s.st.stack.is_empty());
}

#[test]
fn trigger_conditions_see_megamorphs_counter_and_self_overlaps_once() {
    const MOTH: &str = "Name:Test Moth\nManaCost:4 U\nTypes:Creature Insect\nPT:1/1\nK:Megamorph:0\n\
        T:Mode$ TurnFaceUp | ValidCard$ Card.Self,Permanent | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.\n\
        SVar:Mend:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    const GATE: &str = "Name:Test Gatekeeper\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ TurnFaceUp | ValidCard$ Creature.YouCtrl+counters_GE1_P1P1 | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.\n\
        SVar:Mend:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = setup(&[MOTH, GATE], 6);
    sc.card(P, Battlefield, "Test Gatekeeper");
    let moth = sc.card(P, Hand, "Test Moth");
    let bird = sc.card(P, Hand, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    cast(&mut s, moth);
    s.pass_all();
    let id = hidden(&s);
    turn(&mut s, id);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Order(vec![1, 0]))
            .pass_all()
            .pass_all();
        assert_eq!(game.st.player(P).life, 45);
        assert!(game.st.stack.is_empty());
        cast(game, bird);
        game.pass_all();
        assert_eq!(game.st.player(P).life, 45);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn watchers_match_the_new_types_and_follow_the_turned_permanent() {
    const SAGE: &str = "Name:Test Sage\nManaCost:4\nTypes:Creature Wizard\nPT:1/3\n\
        T:Mode$ TurnFaceUp | ValidCard$ Bird.YouCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ PutCounter | Defined$ TriggeredCardLKICopy | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
    let mut sc = setup(&[SAGE], 4);
    let sage = sc.card(P, Battlefield, "Test Sage");
    sc.card(Q, Battlefield, "Test Sage");
    let bird = sc.card(P, Hand, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    cast(&mut s, bird);
    s.pass_all();
    let id = hidden(&s);
    turn(&mut s, id);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, P);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.object(sage).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(chars(&s.st, id).power, Some(5));
}

#[test]
fn never_drop_an_unimplemented_face_up_parameter_or_filter() {
    for field in [
        "ValidCard$ Card.Self | ValidCause$ Spell",
        "ValidCard$ Creature.MadeUp",
        "ValidCard$ Card.Self | TriggerZones$ Graveyard",
        "ValidCard$ Card.Self | MadeUp$ Yes",
    ] {
        let card = format!(
            "Name:Test Limited\nManaCost:3\nTypes:Creature Wizard\nPT:2/2\nK:Morph:U\n\
          T:Mode$ TurnFaceUp | {field} | Execute$ Mend | TriggerDescription$ Text.\n\
          SVar:Mend:DB$ GainLife | LifeAmount$ 1\nOracle:Text."
        );
        assert!(!forge_test_blockers(&card).is_empty(), "{field}");
    }
}
