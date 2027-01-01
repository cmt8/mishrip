//! D-750. See docs/rules-notes/d750-miracle.md.
mod knowledge;
use card_model::{AbilityDef, AltKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Gentle Morning";
const SPELL: &str = "Name:Test Gentle Morning\nManaCost:5 W\nTypes:Sorcery\nK:Miracle:W\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You gain 3 life.\\nMiracle {W}";
const DRAW: &str = "Name:Test Gentle Sky\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TWICE: &str = "Name:Test Gentle Rain\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";
const STOP: &str = "Name:Test Gentle Night\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const DREDGE: &str =
    "Name:Test Gentle Sand\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const WATCH: &str = "Name:Test Gentle Watch\nManaCost:1\nTypes:Artifact\nT:Mode$ Drawn | ValidCard$ Card.YouOwn | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\nSVar:More:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever you draw a card, you gain 1 life.";
const TOSS: &str = "Name:Test Gentle Wind\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Toss | SpellDescription$ Text.\nSVar:Toss:DB$ Discard | NumCards$ 1 | Mode$ TgtChoose | Defined$ You\nOracle:Draw a card, then discard a card.";
fn setup(library: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SPELL, DRAW, TWICE, STOP, DREDGE, WATCH, TOSS, MIRROR],
            &[],
        ),
        750,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(A, Library, library);
    sc
}
fn reveal(s: &mut Script) -> ObjectId {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::RevealFirstDraw, A));
    let id = s.find(A, Hand, NAME).unwrap();
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.pick("reveal", |_, o| *o == OptionDesc::Card { card: id });
    id
}
fn shown(s: &Script, card: ObjectId) -> bool {
    player_view(&s.st, B).revealed.iter().any(|o| o.id == card)
}
#[test]
fn first_draw_in_an_opponents_turn_can_be_cast_while_a_sorcery_normally_cannot() {
    let mut sc = setup(&[NAME, NAME]);
    sc.turn(B, Step::Upkeep);
    sc.card(A, Hand, "Test Gentle Rain");
    let plains = sc.card(A, Battlefield, "Plains");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    s.pass().cast("Test Gentle Rain").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    let card = reveal(&mut s);
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(text.contains("Miracle {W}"), "{text}");
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.st.stack.len(), 1);
    assert!(shown(&s, card));
    // A new card entering the catalog used to make the random-game
    // oracle miss this public reveal. Exercise it without relying on a seed.
    for seat in [Seat::Spectator, Seat::Player(A), Seat::Player(B)] {
        let mut model = knowledge::Model::new(&start, seat);
        let mut client = EventView::new(&start, seat);
        for event in &s.events {
            model.check(event, &client.redact(std::slice::from_ref(event)));
        }
        model.check_view(&s.st, &engine_core::seat_view(&s.st, seat));
    }
    let public = EventView::new(&start, Seat::Spectator).redact(&s.events);
    assert!(
        public
            .iter()
            .any(|e| matches!(e,Event::Revealed{cards,..} if cards==&[card]))
    );
    let mark = s.events.len();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: false, .. }));
        assert!(shown(g, card));
        assert!(
            matches!(g.options(),[OptionDesc::CastWith{card:id,ability,..}] if *id==card
      && matches!(g.st.catalog.ability(*ability),AbilityDef::AlternativeCost(alt) if matches!(alt.kind,AltKind::Miracle{..})))
        );
        g.respond(Response::Pick(vec![0])).pay();
        assert!(g.st.object(plains).tapped);
        assert!(!shown(g, card));
        assert_eq!(g.st.stack.len(), 1);
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Hand);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.zones.list(Hand, A).len(), 1);
    }
    assert_eq!(&s.events[mark..], copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&copy.st, B));
}
#[test]
fn waiting_does_not_disclose_a_declined_or_nonmiracle_card_and_second_draw_is_ineligible() {
    let mut views = Vec::new();
    let mut streams = Vec::new();
    for top in ["Forest", NAME] {
        let mut sc = setup(&[NAME, top]);
        sc.card(A, Hand, "Test Gentle Rain");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Gentle Rain").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
        assert_eq!(s.options().len(), if top == NAME { 2 } else { 1 });
        views.push(player_view(&s.st, B));
        s.pick("hide", |_, o| *o == OptionDesc::Decline);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
        assert!(s.st.stack.is_empty() && !s.can_cast_with(NAME));
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}
#[test]
fn reveal_ends_when_countered_declined_or_unaffordable() {
    for outcome in ["counter", "decline", "unaffordable"] {
        let mut sc = setup(&[NAME]);
        sc.card(A, Hand, "Test Gentle Sky");
        sc.card(B, Hand, "Test Gentle Night");
        if outcome != "unaffordable" {
            sc.card(A, Battlefield, "Plains");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Gentle Sky").pay().pass_all();
        let id = reveal(&mut s);
        assert!(shown(&s, id));
        let ability = s.st.stack[0].id;
        if outcome == "counter" {
            s.pass()
                .cast("Test Gentle Night")
                .target_object(ability)
                .pay()
                .pass_all();
        } else {
            s.pass_all();
            if outcome == "decline" {
                s.respond(Response::Pick(vec![]));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Hand, NAME), Some(id));
        assert!(!s.can_cast_with(NAME) && !shown(&s, id));
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards==&[id]))
        );
    }
}
#[test]
fn reveal_is_visible_while_ordering_and_dredge_does_not_spend_the_first_draw() {
    let mut sc = setup(&[NAME, "Island"]);
    sc.card(A, Hand, "Test Gentle Rain");
    sc.card(A, Battlefield, "Test Gentle Watch");
    sc.card(A, Graveyard, "Test Gentle Sand");
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Rain").pay().pass_all();
    s.pick("dredge", |_, o| matches!(o, OptionDesc::Dredge { .. }));
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    let id = reveal(&mut s);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert!(shown(&s, id));
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert!(shown(&g, id));
    g.respond(Response::Order(vec![0, 1]));
    assert!(shown(&g, id));
}
#[test]
fn card_leaving_hand_before_the_trigger_reaches_the_stack_is_never_cast() {
    let mut sc = setup(&[NAME]);
    sc.cards(A, Hand, &["Test Gentle Wind", "Forest"]);
    sc.card(A, Battlefield, "Plains");
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Wind").pay().pass_all();
    let id = reveal(&mut s);
    assert!(shown(&s, id));
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id });
    assert!(!shown(&s, id));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn catalogs_without_miracle_keep_the_original_decision_sequence() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DRAW], &[]),
        750,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 9);
    sc.library(B, "Forest", 9);
    sc.card(A, Hand, "Test Gentle Sky");
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Sky").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(
        s.answered
            .iter()
            .all(|d| d.kind != ChoiceKind::RevealFirstDraw)
    );
    for cost in ["", "no cost", "X W", "W:Other"] {
        assert!(
            !forge_test_blockers(&SPELL.replace("K:Miracle:W", &format!("K:Miracle:{cost}")))
                .is_empty()
        );
    }
}
const MIRROR: &str = "Name:Test Gentle Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
#[test]
fn a_copy_offers_its_controller_the_same_cast_and_the_original_cannot_cast_it_again() {
    let mut sc = setup(&[NAME]);
    sc.card(A, Hand, "Test Gentle Sky");
    sc.card(B, Hand, "Test Gentle Mirror");
    sc.card(B, Battlefield, "Plains");
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Sky").pay().pass_all();
    let card = reveal(&mut s);
    let ability = s.st.stack[0].id;
    s.pass()
        .cast("Test Gentle Mirror")
        .target_object(ability)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), B);
    assert!(shown(&s, card));
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    s.respond(Response::Pick(vec![0])).pay();
    assert!(!shown(&s, card));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 43);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.stack.is_empty());
}
// D-1712. Miracle may change the number of X symbols in the payment.
const WAVE: &str = "Name:Test Gentle Morning
ManaCost:X X W W
Types:Sorcery
K:Miracle:X W
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Gain X life. Miracle {X}{W}";
fn offered_miracle_x(card: &str, in_grave: bool) -> Script {
    let bird = "Name:Test Gentle Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, DRAW, bird], &[]),
        1712,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Plains"; 4]);
    sc.card(A, Hand, "Test Gentle Sky");
    sc.card(A, Library, NAME);
    if in_grave {
        sc.card(A, Graveyard, "Test Gentle Bird");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Sky").pay().pass_all();
    let id = reveal(&mut s);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("Miracle {X}{W}"), "{text}");
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s
}
#[test]
fn cr_202_3_the_spell_has_both_printed_x_symbols_for_either_payment() {
    let mut s = offered_miracle_x(WAVE, false);
    let mut regular = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickNumber { min: 0, max: 3 }
    );
    s.x(3).pay();
    let so = &s.st.stack[0];
    assert_eq!(so.x, 3);
    assert_eq!(engine_core::layers::chars(&s.st, so.id).mana_value(), 8);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    regular.respond(Response::Pick(vec![]));
    assert!(!regular.can_cast_with(NAME));
    regular.cast(NAME);
    assert_eq!(
        regular.decision().prim,
        engine_core::Primitive::PickNumber { min: 0, max: 1 }
    );
    regular.x(1).pay();
    assert_eq!(
        engine_core::layers::chars(&regular.st, regular.st.stack[0].id).mana_value(),
        4
    );
    regular.pass_all();
    assert_eq!(regular.st.player(A).life, 41);
}
#[test]
fn cr_601_2b_announce_a_legal_target_count_only_when_cast() {
    let first=WAVE.replace("GainLife | LifeAmount$ X","ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ X | TargetMax$ X")
        .replace("Gain X life.","Return X target creature cards from your graveyard to the battlefield.");
    for present in [false, true] {
        let mut s = offered_miracle_x(&first, present);
        s.respond(Response::Pick(vec![0]));
        let n = u32::from(present);
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickNumber { min: 0, max: n }
        );
        s.x(n);
        if present {
            s.target("Test Gentle Bird");
        }
        s.pay().pass_all();
        assert_eq!(
            s.find(A, Battlefield, "Test Gentle Bird").is_some(),
            present
        );
    }
}
