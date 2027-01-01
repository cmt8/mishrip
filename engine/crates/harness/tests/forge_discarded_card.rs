//! D-446. Invented scripts. See docs/rules-notes/d446-discarded-card.md.
use card_model::{AbilityDef, Trigger, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Winter Lock\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Discarded | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Execute$ Store | TriggerDescription$ Text.\n\
 SVar:Store:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Exile\n\
 Oracle:Whenever you discard a card, exile that card from your graveyard.";
const ACCESS: &str = "Name:Test Winter Lock\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Discarded | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Execute$ Store | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Store:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End\n\
 SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Whenever you discard a card, you may exile that card from your graveyard. If you do, you may play that card this turn.";
const BIRD: &str =
    "Name:Test Winter Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Cycling:0\nOracle:Text.";
const FOX: &str = "Name:Test Winter Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Cycling:0\nK:Madness:0\nOracle:Text.";
const RECOVER: &str = "Name:Test Winter Coat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const TOSS: &str = "Name:Test Winter Wind\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, BIRD, FOX, RECOVER, TOSS], &[]),
        446,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Winter Lock");
    sc
}

#[test]
fn the_trigger_uses_the_card_that_was_discarded_without_targeting() {
    for player in [A, B] {
        let mut sc = setup(WATCH);
        sc.card(A, Hand, "Test Winter Wind");
        sc.card(player, Hand, "Forest");
        let old = sc.card(player, Graveyard, "Forest");
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, "Test Winter Lock").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("exile that card from your graveyard"),
            "{text}"
        );
        s.cast("Test Winter Wind")
            .target_player(player)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(player == A));
        if player == A {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let id = s.st.stack[0].subject.unwrap();
            assert_ne!(old, id);
            assert_eq!(
                s.count(|e| matches!(e,Event::Discarded{player:A,card} if *card==id)),
                1
            );
            s.pass_all();
            assert!(s.find(A, Exile, "Forest").is_some());
        }
        assert_eq!(s.st.object(old).zone, Graveyard);
    }
}

#[test]
fn optional_exile_grants_play_only_for_the_card_it_moved() {
    for accept in [true, false] {
        let mut sc = setup(ACCESS);
        sc.card(A, Hand, "Test Winter Bird");
        let other = sc.card(A, Exile, "Test Winter Bird");
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, "Test Winter Lock").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(text.contains("play that card this turn"), "{text}");
        s.activate("Test Winter Bird").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert!(player_view(&s.st, B).decision.is_none());
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("decide", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pass_all();
            assert_eq!(g.find(A, Graveyard, "Test Winter Bird").is_none(), accept);
            assert_eq!(g.can_cast("Test Winter Bird"), accept);
            if accept {
                g.cast("Test Winter Bird").pay().pass_all();
                assert!(g.find(A, Battlefield, "Test Winter Bird").is_some());
            }
            assert_eq!(g.st.object(other).zone, Exile);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn discarding_the_same_physical_card_again_does_not_restore_the_first_link() {
    let mut sc = setup(ACCESS);
    sc.cards(A, Hand, &["Test Winter Bird", "Test Winter Coat"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Winter Bird").pay();
    let first = s.find(A, Graveyard, "Test Winter Bird").unwrap();
    s.cast("Test Winter Coat")
        .target_object(first)
        .pay()
        .pass_all();
    s.activate("Test Winter Bird")
        .pay()
        .pass_all()
        .pick("decline second", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    let new = s.find(A, Graveyard, "Test Winter Bird").unwrap();
    assert_ne!(new, first);
    s.pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("accept first", |_, o| *o == OptionDesc::Accept);
    }
    s.pass_all();
    assert_eq!(s.find(A, Graveyard, "Test Winter Bird"), Some(new));
    assert!(!s.can_cast("Test Winter Bird"));
}

#[test]
fn only_an_uncast_madness_return_can_supply_a_later_graveyard_object() {
    for (madness_first, cast) in [(true, false), (true, true), (false, false)] {
        let mut sc = setup(WATCH);
        sc.card(A, Hand, "Test Winter Fox");
        let mut s = Script::new(sc.build());
        s.activate("Test Winter Fox").pay();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        let i=s.options().iter().position(|o|matches!(o,OptionDesc::Trigger{ability,..}
            if matches!(s.st.catalog.ability(*ability),AbilityDef::Triggered{when:Trigger::Madness,..}))).unwrap();
        let top = if madness_first { i } else { 1 - i };
        s.respond(Response::Order(vec![1 - top, top])).pass_all();
        if !madness_first {
            assert!(s.find(A, Exile, "Test Winter Fox").is_some());
            s.pass_all();
        }
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
        if cast {
            s.respond(Response::Pick(vec![0])).pay().pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(
            s.find(A, Exile, "Test Winter Fox").is_some(),
            madness_first && !cast
        );
        assert_eq!(s.find(A, Battlefield, "Test Winter Fox").is_some(), cast);
        assert_eq!(
            s.find(A, Graveyard, "Test Winter Fox").is_some(),
            !madness_first
        );
    }
}

#[test]
fn only_one_discard_by_you_binds_this_graveyard_reference() {
    for bad in [
        WATCH.replace("Discarded", "DiscardedAll"),
        WATCH.replace("Discarded", "Drawn"),
        WATCH.replace("Card.YouCtrl", "Card.OppCtrl"),
        WATCH.replace("TriggeredCard", "TriggeredNewCardLKICopy"),
        WATCH.replace("Origin$ Graveyard", "Origin$ Exile"),
        WATCH.replace("Destination$ Exile", "Destination$ Hand"),
        WATCH.replace(
            "Defined$ TriggeredCard",
            "ValidTgts$ Card.YouCtrl | Defined$ TriggeredCard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
