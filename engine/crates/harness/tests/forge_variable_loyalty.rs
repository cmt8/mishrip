//! D-2444. CR 107.3, 306.5, 608.2b,h, 701.20e, 704.5i and 707.9b.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    layers::chars,
    player_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Reed Mage";
const WALKER: &str = "Name:Trial Reed Mage
ManaCost:X U
Types:Legendary Planeswalker Ajani
Loyalty:X
SVar:X:Count$xPaid
A:AB$ Scry | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ScryNum$ 1 | SpellDescription$ Text.
A:AB$ Dig | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | DigNum$ 1 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Land,Creature.cmcLEBound | ForceRevealToController$ True | PromptToSkipOptionalAbility$ True | AILogic$ AlwaysConfirm | OptionalAbilityPrompt$ Put this card onto the battlefield? | DestinationZone$ Battlefield | LibraryPosition2$ 0 | SpellDescription$ Text.
SVar:Bound:Count$CardCounters.LOYALTY
A:AB$ Untap | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Land.YouCtrl | TargetMin$ 0 | TargetMax$ 2 | SubAbility$ Wake | SpellDescription$ Text.
SVar:Wake:DB$ Animate | Defined$ Targeted | Power$ 4 | Toughness$ 3 | Types$ Creature,Frog | Keywords$ Flying & Haste
Oracle:Look at the top card of your library.";
const BIRD: &str = "Name:Trial Swift\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:Text.";
const LARGE: &str = "Name:Trial Tower\nManaCost:3\nTypes:Creature Wall\nPT:1/4\nOracle:Text.";
const BOUNCE: &str = "Name:Trial Escape\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

const COPY: &str = "Name:Trial Reflex\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Trial Sparks\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(walker: &str) -> Scenario {
    assert_eq!(forge_test_blockers(walker), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[walker, BIRD, LARGE, BOUNCE, COPY, PING], &[]),
        2444,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability}if *source==id&&ability.index==index));
}

#[test]
fn entry_uses_the_spells_own_x_even_after_save_and_zero_dies() {
    for x in [0, 1, 3] {
        let mut sc = setup(WALKER);
        sc.cards(A, Battlefield, &["Island"; 5]);
        let card = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        assert_eq!(s.st.card_def(card).loyalty, None);
        s.cast(NAME).x(x).pay();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            if x == 0 {
                assert!(g.find(A, Graveyard, NAME).is_some());
            } else {
                let id = g.find(A, Battlefield, NAME).unwrap();
                assert_eq!(g.st.object(id).counters_of(CounterKind::LOYALTY), x);
                activate(g, id, 1);
                assert_eq!(g.st.object(id).counters_of(CounterKind::LOYALTY), x + 1);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_copy_exception_supplies_fixed_loyalty_instead_of_the_entry_x() {
    let custom=WALKER.replace("SVar:X:Count$xPaid","SVar:X:Count$xPaid\nK:Kicker:1\nT:Mode$ ChangesZone | ValidCard$ Card.Self+kicked | Origin$ Any | Destination$ Battlefield | Execute$ Twin | TriggerDescription$ Text.\nSVar:Twin:DB$ CopyPermanent | Defined$ Self | NonLegendary$ True | SetLoyalty$ 2");
    let mut sc = setup(&custom);
    sc.cards(A, Battlefield, &["Island"; 5]);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .x(3)
        .pay()
        .pass_all()
        .pass_all();
    let tokens: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .map(|&id| s.st.object(id))
            .filter(|o| o.is_token)
            .collect();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].counters_of(CounterKind::LOYALTY), 2);
}

#[test]
fn land_and_boundary_creature_can_enter_but_a_miss_is_indistinguishable_from_declining() {
    let mut views = vec![];
    let mut streams = vec![];
    for (name, hit) in [
        ("Island", true),
        ("Trial Swift", true),
        ("Trial Tower", false),
    ] {
        let mut sc = setup(WALKER);
        let id = sc.card(A, Battlefield, NAME);
        sc.counters(id, CounterKind::LOYALTY, 2);
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        activate(&mut s, id, 2);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e, Event::LookedAt{player:A,cards}if cards==&[top]))
        );
        views.push(player_view(&s.st, B));
        if hit {
            assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
            let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
            copy.respond(Response::Pick(vec![0]));
            let moved = copy.find(A, Battlefield, name).unwrap();
            assert!(!copy.st.object(moved).tapped);
        } else {
            assert!(s.options().is_empty());
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.list(Library, A), start.zones.list(Library, A));
        assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert!(views.windows(2).all(|w| w[0] == w[1]));
    assert!(streams.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn the_ceiling_survives_a_departed_source() {
    let mut sc = setup(WALKER);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 2);
    sc.card(A, Hand, "Trial Escape");
    let top = sc.card(A, Library, "Trial Swift");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.cast("Trial Escape")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
}

#[test]
fn both_lands_animate_temporarily_even_if_one_was_already_untapped() {
    let mut sc = setup(WALKER);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 4);
    let lands = sc.cards(A, Battlefield, &["Forest", "Island"]);
    sc.tapped(lands[0]);
    let other = sc.card(B, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("flying") && text.contains("haste") && text.contains("until end of turn"),
        "{text}"
    );
    activate(&mut s, id, 3);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(other)
    }));
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    for &land in &lands {
        let c = chars(&s.st, land);
        assert!(!s.st.object(land).tapped);
        assert!(c.is(CardType::Land) && c.is(CardType::Creature) && c.has_subtype("Frog"));
        assert_eq!((c.power, c.toughness), (Some(4), Some(3)));
        assert!(c.has(Keyword::Flying) && c.has(Keyword::Haste));
    }
    for _ in 0..20 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    for &land in &lands {
        assert!(!chars(&s.st, land).is(CardType::Creature));
    }
}

#[test]
fn keep_other_loyalty_formulas_and_look_payloads_blocked() {
    for bad in [
        WALKER.replace("X U", "1 U"),
        WALKER.replace("Count$xPaid", "Count$YourLifeTotal"),
        WALKER.replace("Loyalty:X", "Loyalty:Bound"),
        WALKER.replace("CardCounters.LOYALTY", "CardCounters.P1P1"),
        WALKER.replace("DigNum$ 1", "DigNum$ 2"),
        WALKER.replace("Optional$ True", "Optional$ False"),
        WALKER.replace("LibraryPosition2$ 0", "LibraryPosition2$ -1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_nontargeted_value_is_read_on_resolution_after_damage() {
    let mut sc = setup(WALKER);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 2);
    sc.card(A, Hand, "Trial Sparks");
    sc.card(A, Library, "Trial Swift");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.cast("Trial Sparks")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 1);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(s.options().is_empty());
}
#[test]
fn a_plain_token_copy_lacks_a_casting_x() {
    let mut sc = setup(&WALKER.replace("Legendary ", ""));
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &[NAME, "Trial Reflex"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(3).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Trial Reflex").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).is_token)
    );
}
