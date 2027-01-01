//! D-989. See docs/rules-notes/d989-target-player-shuffle.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TURN: &str = "Name:Test Mist Turn\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Player | SubAbility$ Restore | SpellDescription$ Text.\n\
 SVar:Restore:DB$ ChangeZone | ValidTgts$ Card | TargetMin$ 0 | TargetMax$ 2 | TargetsWithDefinedController$ ParentTarget | Origin$ Graveyard | Destination$ Library | Shuffle$ True\nOracle:Text.";
const PATH: &str = "Name:Test Mist Path\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Charm | Choices$ Hurt,Trail,Rest | CharmNum$ 2\n\
 SVar:Hurt:DB$ LoseLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\n\
 SVar:Trail:DB$ Pump | ValidTgts$ Player | SubAbility$ Restore | SpellDescription$ Text.\n\
 SVar:Restore:DB$ ChangeZone | ValidTgts$ Card | TargetsWithDefinedController$ ParentTarget | TargetMin$ 0 | TargetMax$ 2 | Origin$ Graveyard | Destination$ Library | Shuffle$ True\n\
 SVar:Rest:DB$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const FROST: &str = "Name:Test Mist Frost\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Mist Mask\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Mist Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell,Activated,Triggered | Optional$ True | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn setup(n: usize) -> (Script, Vec<ObjectId>, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TURN, PATH, FROST, MASK, SHIFT], &[]),
        989,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    let card = sc.card(A, Hand, "Test Mist Turn");
    sc.cards(
        A,
        Hand,
        &["Test Mist Path", "Test Mist Frost", "Test Mist Shift"],
    );
    sc.cards(B, Hand, &["Test Mist Mask", "Test Mist Frost"]);
    sc.card(A, Graveyard, "Forest");
    let b = sc.cards(B, Graveyard, &vec!["Forest"; n]);
    let c = sc.cards(C, Graveyard, &["Forest"; 3]);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("shuffles up to two target cards from their graveyard"),
        "{text}"
    );
    (s, b, c)
}
fn offered(s: &Script) -> Vec<Target> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target { target } => Some(*target),
            _ => None,
        })
        .collect()
}
fn shuffles(s: &Script, who: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Shuffled{player} if *player==who))
}
#[test]
fn the_selected_player_shuffles_with_or_without_cards() {
    for n in [0, 2] {
        let (mut s, b, _) = setup(n);
        s.cast("Test Mist Turn").target_player(B);
        if n != 0 {
            assert_eq!(
                offered(&s),
                b.into_iter().map(Target::Object).collect::<Vec<_>>()
            );
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(shuffles(&s, B), 1);
        assert_eq!(shuffles(&s, A), 0);
        assert_eq!(s.st.zones.list(Graveyard, B).len(), n);
    }
}
#[test]
fn partial_and_total_card_loss_still_give_one_shuffle() {
    for both in [true, false] {
        let (mut s, b, _) = setup(3);
        s.cast("Test Mist Turn")
            .target_player(B)
            .target_object(b[1]);
        assert_eq!(offered(&s), [Target::Object(b[0]), Target::Object(b[2])]);
        if both {
            s.target_object(b[0]);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.cast("Test Mist Frost")
            .target_object(b[1])
            .pass_all()
            .pass_all();
        assert_eq!(shuffles(&s, B), 1);
        assert_eq!(s.st.zones.list(Library, B).len(), 5 + usize::from(both));
        assert_eq!(s.st.object(b[2]).zone, Graveyard);
    }
}
#[test]
fn an_illegal_player_does_nothing_but_a_legal_card_keeps_the_spell_resolving() {
    for card in [true, false] {
        let (mut s, b, _) = setup(2);
        s.cast("Test Mist Turn").target_player(B);
        if card {
            s.target_object(b[0]);
        }
        s.respond(Response::Pick(vec![]))
            .pass()
            .cast("Test Mist Mask")
            .pass_all()
            .pass_all();
        assert_eq!(shuffles(&s, B), 0);
        assert_eq!(s.st.object(b[0]).zone, Graveyard);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!card)
        );
    }
}
#[test]
fn the_owner_is_local_to_the_chosen_mode() {
    let (mut s, b, _) = setup(2);
    s.cast("Test Mist Path");
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.respond(Response::Pick(vec![0, 1]))
        .target_player(C)
        .target_player(B);
    assert_eq!(offered(&s), [Target::Object(b[0]), Target::Object(b[1])]);
    s.target_object(b[0]).target_object(b[1]).pass_all();
    assert_eq!(s.st.player(C).life, 37);
    assert_eq!(shuffles(&s, B), 1);
    assert_eq!(s.st.zones.list(Library, B).len(), 7);
}
#[test]
fn retargeting_the_player_requires_enough_cards_and_cannot_mix_owners() {
    let (mut s, b, c) = setup(2);
    s.cast("Test Mist Turn")
        .target_player(B)
        .target_object(b[0])
        .target_object(b[1]);
    let spell = s.st.stack.last().unwrap().id;
    s.cast("Test Mist Shift").target_object(spell).pass_all();
    assert_eq!(offered(&s), [Target::Player(B), Target::Player(C)]);
    s.target_player(C);
    assert_eq!(
        offered(&s),
        c.iter().copied().map(Target::Object).collect::<Vec<_>>()
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(c[2]).target_object(c[0]).pass_all();
        assert_eq!(g.st.zones.list(Library, C).len(), 7);
        assert_eq!(g.st.zones.list(Graveyard, B).len(), 2);
        assert_eq!(shuffles(g, C), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn an_illegal_card_can_be_kept_when_the_legal_card_needs_the_last_slot() {
    let (mut s, b, _) = setup(2);
    let only = s.find(A, Graveyard, "Forest").unwrap();
    s.cast("Test Mist Turn")
        .target_player(B)
        .target_object(b[0])
        .target_object(b[1]);
    let spell = s.st.stack.last().unwrap().id;
    s.pass()
        .cast("Test Mist Frost")
        .target_object(b[0])
        .pass_all();
    s.cast("Test Mist Shift").target_object(spell).pass_all();
    assert!(offered(&s).contains(&Target::Player(A)));
    s.target_player(A);
    // The first target has gone. The one available replacement
    // must be used for the card that was still legal.
    assert_eq!(
        s.st.stack[0].targets[0],
        [
            Target::Player(A),
            Target::Object(b[0]),
            Target::Object(only)
        ]
    );
    s.pass_all();
    assert_eq!(shuffles(&s, A), 1);
    assert_eq!(s.st.zones.list(Library, A).len(), 6);
    assert_eq!(s.st.object(b[1]).zone, Graveyard);
}
#[test]
fn unsupported_counts_owners_and_extra_instructions_stay_blocked() {
    for bad in [
        TURN.replace("TargetMin$ 0", "TargetMin$ 1"),
        TURN.replace("ParentTarget", "TriggeredTarget"),
        TURN.replace("Card | TargetMin", "Card.YouOwn | TargetMin"),
        TURN.replace("Shuffle$ True", "Shuffle$ False"),
        TURN.replace("Pump |", "Pump | KW$ Hexproof |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
