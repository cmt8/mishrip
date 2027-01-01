//! D-974. A private choice and a public graveyard.
//! See docs/rules-notes/d974-private-graveyard.md.
mod knowledge;
use card_model::{CardDefId, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    mana::ManaType::Green,
    player_view, seat_view, step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Lake Ferret";
const HUNTER: &str = "Name:Test Lake Ferret\nManaCost:2\nTypes:Creature Ferret\nPT:2/1\n\
 T:Mode$ DamageDone | CombatDamage$ True | ValidTarget$ Player | ValidSource$ Card.Self | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 3 | ChangeValid$ Card | DestinationZone$ Exile | DestinationZone2$ Graveyard | SkipReorder$ True | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Borrow | ForgetOnMoved$ Exile | Duration$ Permanent | RememberObjects$ Remembered | SubAbility$ Forget\n\
 SVar:Borrow:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered+nonLand | MayPlayIgnoreType$ True | MayPlay$ True | Description$ Text.\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FEE: &str = "Name:Test Lake Shift\nManaCost:C W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const COST: &str = "Test Lake Shift";
const REMOVE: &str = "Name:Test Lake Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Lake Dust\nManaCost:0\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this artifact would go to a graveyard from anywhere, exile it instead.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HUNTER, FEE, REMOVE, ASH], &[]),
        974,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Hand, "Test Lake Storm");
    sc
}

fn hit(s: &mut Script) {
    for _ in 0..40 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority if s.st.stack.is_empty() => s.pass(),
            ChoiceKind::Priority => return,
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("no combat trigger");
}

fn pick(s: &mut Script, id: ObjectId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick("exile one", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn private_choice_then_owner_orders_the_remainder_and_caster_pays() {
    let mut sc = scene();
    let id = sc.card(B, Library, COST);
    sc.cards(B, Library, &["Mountain", "Island"]);
    let initial = sc.build();
    let expected = initial.object(id).card;
    let mut s = Script::new(initial.clone());
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("rest into their graveyard")
            && text.contains("cast that card")
            && text.contains("mana of any type"),
        "{text}"
    );
    hit(&mut s);
    s.cast("Test Lake Storm")
        .target_object(source)
        .pay()
        .pass_all();
    s.pass_all();
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    for other in [B, C] {
        assert!(player_view(&s.st, other).revealed.is_empty());
    }
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.st = load_json(&save_json(&s.st)).unwrap();
    pick(&mut s, id);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, B));
    assert_eq!(s.options().len(), 2);
    // CR 406.3. The caster can still see the exiled card while its
    // owner orders the rest. The owner cannot look underneath.
    assert_eq!(player_view(&s.st, A).exile[0].underneath, Some(expected));
    assert_eq!(player_view(&s.st, B).exile[0].underneath, None);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.st.zones.list(Graveyard, B).len(), 2);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let mut redactor = EventView::new(&initial, seat);
        let mut known = knowledge::Model::new(&initial, seat);
        for event in &s.events {
            let sent = redactor.redact(std::slice::from_ref(event));
            known.check(event, &sent);
        }
        let view = seat_view(&s.st, seat);
        known.check_view(&s.st, &view);
        assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
        assert_eq!(
            view.exile[0].underneath,
            (seat == Seat::Player(A)).then_some(expected)
        );
    }
    let card = s.st.zones.exile[0];
    s.pick("cast the hidden result", |_, o| {
        *o == OptionDesc::CastSpell { card }
    })
    .tap("Forest", Green)
    .tap("Forest", Green)
    .pay();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::ManaPaid{mana,..}if mana==&[Green,Green]))
    );
    s.pass_all();
    assert!(s.find(B, Graveyard, COST).is_some());
}

#[test]
fn a_replacement_exiling_another_card_grants_no_permission() {
    let mut sc = scene();
    let chosen = sc.card(B, Library, "Mountain");
    sc.cards(B, Library, &["Test Lake Dust", "Island"]);
    let mut s = Script::new(sc.build());
    hit(&mut s);
    s.pass_all();
    pick(&mut s, chosen);
    if s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(B, Graveyard, "Island").is_some());
    assert!(!s.can_cast("Test Lake Dust"));
    assert!(s.find(B, Exile, "Test Lake Dust").is_some());
    for _ in 0..25 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    assert!(!s.can_cast("Test Lake Dust"));
}

#[test]
fn empty_and_short_libraries_use_only_the_available_cards() {
    for n in 0..=2 {
        let mut sc = scene();
        sc.library(B, "Mountain", n);
        let mut s = Script::new(sc.build());
        hit(&mut s);
        s.pass_all();
        if s.kind() == ChoiceKind::ChooseCards {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.zones.exile.len(), usize::from(n > 0));
        assert_eq!(s.st.zones.list(Graveyard, B).len(), n.saturating_sub(1));
    }
}

#[test]
fn reject_incomplete_hidden_permissions_and_unknown_piles() {
    for (old, new) in [
        ("WithMayLook$ True", "WithMayLook$ False"),
        ("SkipReorder$ True", "SkipReorder$ False"),
        ("ChangeValid$ Card", "ChangeValid$ Instant"),
        ("DestinationZone2$ Graveyard", "DestinationZone2$ Hand"),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Stack"),
        (
            "Affected$ Card.IsRemembered+nonLand",
            "Affected$ Creature.IsRemembered",
        ),
    ] {
        assert!(
            !forge_test_blockers(&HUNTER.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
