//! D-740. See docs/rules-notes/d740-exile-nonlands.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::{chars, controller_of},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FRONT: &str = "Test Dawn Herald";
const HERALD: &str = "Name:Test Dawn Herald\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
 K:Trample\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Seek | TriggerDescription$ Text.\n\
 SVar:Seek:DB$ DigUntil | Defined$ Player | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Use\n\
 SVar:Use:DB$ Play | Controller$ You | Defined$ Remembered | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ All | SubAbility$ Finish\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
 A:AB$ SetState | Cost$ 1 GP | Defined$ Self | Mode$ Transform | SorcerySpeed$ True | SpellDescription$ Text.\n\
 AlternateMode:DoubleFaced\n\
 Oracle:Trample\\nWhen Test Dawn Herald enters, each player exiles cards from the top of their library until they exile a nonland card. You may cast any number of spells from among the nonland cards exiled this way without paying their mana costs.\\n{1}{G/P}: Transform Test Dawn Herald. Activate only as a sorcery.\n\
 \nALTERNATE\n\nName:Test Night Herald\nManaCost:no cost\nColors:green,red\nTypes:Creature Fox Phyrexian\nPT:4/5\nK:Trample\nK:Indestructible\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ Poison | Defined$ TriggeredTarget | Num$ X\nSVar:X:TriggerCount$DamageAmount\n\
 Oracle:Trample, indestructible\\nWhenever Test Night Herald deals combat damage to a player, they get that many poison counters.";
const FOX: &str = "Name:Test Dark Fox\nManaCost:8 B\nTypes:Creature Fox\nPT:2/3\nOracle:";
const GAIN: &str = "Name:Test Long Summer\nManaCost:7 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:You gain 5 life.";
const COUNTER: &str = "Name:Test Late Autumn\nManaCost:4 U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Counter target spell.";
const DUO: &str = "Name:Test Sunset\nManaCost:4 B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Modal\nOracle:You gain 1 life.\n\nALTERNATE\n\nName:Test Dawn\nManaCost:6 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7\nOracle:You gain 7 life.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HERALD, FOX, GAIN, COUNTER, DUO], &[]),
        740,
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn enter(mut sc: Scenario) -> Script {
    sc.card(A, Hand, FRONT);
    let mut s = Script::new(sc.build());
    s.cast(FRONT).pass_all().pass_all();
    let id = s.find(A, Battlefield, FRONT).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("nonland cards exiled this way"), "{text}");
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    s
}
fn choose(s: &mut Script, name: &str) {
    s.pick(
        "free cast",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
    );
}
#[test]
fn control_the_order_and_target_an_earlier_spell_before_either_resolves() {
    let mut sc = scene();
    sc.cards(
        A,
        Library,
        &["Forest", "Test Late Autumn", "Island", "Swamp"],
    );
    sc.cards(B, Library, &["Test Dark Fox", "Test Long Summer", "Plains"]);
    sc.cards(C, Library, &["Forest", "Test Dark Fox"]);
    sc.card(B, Exile, "Test Long Summer");
    let mut s = enter(sc);
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, C).decision.is_none());
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 2); // The counter has no target yet.
    for p in [A, B, C] {
        assert_eq!(s.st.zones.libraries[p.index()].len(), 1);
    }
    assert!(s.find(B, Exile, "Plains").is_some());
    let start = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, "Test Long Summer");
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.options().len(), 2);
        let spell = g.find(B, Stack, "Test Long Summer").unwrap();
        choose(g, "Test Late Autumn");
        g.target_object(spell);
        choose(g, "Test Dark Fox");
        assert_eq!(g.st.stack.len(), 3);
        assert!(g.st.stack.iter().all(|so| so.controller == A));
        g.pass_all().pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).life, 40);
        assert!(g.find(B, Graveyard, "Test Long Summer").is_some());
        assert!(g.find(B, Exile, "Test Long Summer").is_some());
        let fox = g.find(C, Battlefield, "Test Dark Fox").unwrap();
        assert_eq!(controller_of(&g.st, fox), A);
    }
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn decline_some_or_all_and_leave_exhausted_libraries_empty() {
    for first in [false, true] {
        let mut sc = scene();
        sc.cards(A, Library, &["Forest", "Forest"]);
        sc.card(B, Library, "Test Dark Fox");
        sc.card(C, Library, "Test Long Summer");
        let mut s = enter(sc);
        if first {
            choose(&mut s, "Test Long Summer");
        }
        s.respond(Response::Pick(vec![]));
        if first {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if first { 45 } else { 40 });
        assert!(s.st.zones.libraries.iter().all(Vec::is_empty));
        assert!(s.find(A, Exile, "Forest").is_some());
        assert!(s.find(B, Exile, "Test Dark Fox").is_some());
        assert_eq!(s.find(C, Exile, "Test Long Summer").is_some(), !first);
        assert!(s.st.result.is_none());
        assert!(!s.can_cast("Test Dark Fox"));
    }
}
#[test]
fn stop_even_at_an_uncastable_nonland_and_offer_a_legal_other_face() {
    let mut sc = scene();
    sc.cards(A, Library, &["Test Dark Fox", "Test Late Autumn"]);
    sc.card(B, Library, "Test Sunset");
    let mut s = enter(sc);
    assert!(s.find(A, Library, "Test Dark Fox").is_some());
    s.pick("reverse", |_, o| {
        matches!(o, OptionDesc::CastFace { face: 1, .. })
    });
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.player(A).life, 47);
    assert!(s.find(A, Exile, "Test Late Autumn").is_some());
}
#[test]
fn the_reverse_face_keeps_its_identity_and_poison_counts_combat_damage() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, FRONT);
    sc.card(A, Battlefield, "Forest");
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    let mut s = Script::new(sc.build());
    s.activate(FRONT).pay().pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.object(id).face, 1);
    assert!(chars(&s.st, id).has(Keyword::Indestructible));
    assert!(s.st.stack.is_empty());
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: C,
        }
    });
    for _ in 0..8 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.player(C).life, 36);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(C).counters_of(CounterKind::POISON), 4);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 0);
}
#[test]
fn mismatched_permissions_or_destinations_stay_blocked() {
    for bad in [
        HERALD.replace("Valid$ Card.nonLand", "Valid$ Creature"),
        HERALD.replace("Amount$ All", "Amount$ 1"),
        HERALD.replace("Optional$ True", "Optional$ False"),
        HERALD.replace("Controller$ You", "Controller$ Opponent"),
        HERALD.replace(
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        HERALD.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const FESTIVAL:&str="Name:Test Second Festival
ManaCost:0
Types:Sorcery
K:Rebound
A:SP$ DigUntil | Defined$ Opponent | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Use | SpellDescription$ Text.
SVar:Use:DB$ Play | Defined$ Remembered | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ All | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn festival_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FESTIVAL, FOX, GAIN, COUNTER], &[]),
        1511,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Second Festival");
    sc.cards(A, Library, &["Test Late Autumn", "Island", "Test Dark Fox"]);
    sc
}
#[test]
fn only_opponents_exile_and_the_controller_can_cast_their_spells_in_either_order() {
    let mut sc = festival_scene();
    sc.cards(
        B,
        Library,
        &["Island", "Test Long Summer", "Plains", "Swamp"],
    );
    sc.cards(C, Library, &["Test Dark Fox", "Mountain"]);
    let old = sc.card(B, Exile, "Test Dark Fox");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Hand, "Test Second Festival").unwrap())).join(" ");
    assert!(
        text.contains("Each opponent exiles") && text.contains("Rebound"),
        "{text}"
    );
    let before = s.st.zones.libraries[A.index()].clone();
    s.cast("Test Second Festival").pay().pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    assert_eq!(s.st.zones.libraries[A.index()], before);
    assert_eq!(s.st.zones.libraries[B.index()].len(), 1);
    assert!(s.st.zones.libraries[C.index()].is_empty());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, "Test Long Summer");
        choose(g, "Test Dark Fox");
        assert_eq!(g.st.stack.len(), 2);
        assert!(g.st.stack.iter().all(|so| so.controller == A));
        assert!(g.find(A, Exile, "Test Second Festival").is_some());
        assert_eq!(g.st.delayed.len(), 1);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 45);
        assert_eq!(
            controller_of(&g.st, g.find(C, Battlefield, "Test Dark Fox").unwrap()),
            A
        );
        assert!(g.st.still_there(old));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn rebound_uses_a_new_pool_even_if_the_first_permission_was_declined() {
    let mut sc = festival_scene();
    for p in [B, C] {
        sc.cards(
            p,
            Library,
            &["Island", "Test Long Summer", "Plains", "Test Dark Fox"],
        );
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Second Festival")
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![]));
    let rebound = s.find(A, Exile, "Test Second Festival").unwrap();
    for _ in 0..180 {
        if s.st.turn.active == A && s.st.turn.step == Step::Upkeep && !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: rebound }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.options().len(), 2);
    for o in s.options() {
        assert!(matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Long Summer"));
    }
    choose(&mut s, "Test Long Summer");
    s.respond(Response::Pick(Vec::new())).pass_all();
    assert_eq!(s.st.player(A).life, 45);
    assert!(s.st.delayed.is_empty());
    assert!(s.find(A, Graveyard, "Test Second Festival").is_some());
}
#[test]
fn only_the_confirmed_group_is_available_without_paying_mana() {
    for bad in [
        FESTIVAL.replace("Defined$ Opponent", "Defined$ You"),
        FESTIVAL.replace(
            "Defined$ Remembered",
            "Defined$ Remembered | Controller$ Opponent",
        ),
        FESTIVAL.replace("Amount$ All", "Amount$ 1"),
        FESTIVAL.replace("Card.nonLand", "Creature"),
        FESTIVAL.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
