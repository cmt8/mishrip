//! D-586. See docs/rules-notes/d586-another-named-spell.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::Seat,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library, Stack},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Second Dawn";
const DAWN: &str = "Name:Test Second Dawn\nManaCost:0\nTypes:Sorcery\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self+namedTest Second Dawn | Static$ True | Execute$ Track\n\
 SVar:Track:DB$ Effect | Name$ TestDawnMarker | Duration$ Permanent\n\
 A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ EQ3 | TrueSubAbility$ Success | FalseSubAbility$ Heal | SpellDescription$ Text.\n\
 SVar:Success:DB$ WinsGame | Defined$ You\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 4 | Defined$ You | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZone | Origin$ Stack | Destination$ Library | LibraryPosition$ 2 | Defined$ Parent\n\
 SVar:Y:Count$ValidCommand Effect.YouCtrl+namedTestDawnMarker/LimitMax.2\n\
 SVar:Z:Count$ValidStack Card.wasCastFromYourHand+Self/LimitMax.1\n\
 SVar:X:SVar$Y/Plus.Z\n\
 Oracle:If this spell was cast from your hand and you've cast another spell named Test Second Dawn this game, you win the game. Otherwise, put Test Second Dawn into its owner's library third from the top and you gain 4 life.";
const COUNTER: &str = "Name:Test Dawn Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Dawn Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
const MASK: &str =
    "Name:Test Dawn Veil\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nK:Morph:1\nOracle:Text.";
fn setup(dawn: &str, n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[dawn, COUNTER, COPY, MASK], &[]),
        586,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", n);
    sc.library(B, "Forest", 12);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn first_cast_puts_the_spell_at_the_indicated_depth_before_life_gain() {
    for n in [0, 1, 2, 5] {
        let mut s = Script::new(setup(DAWN, n).build());
        let card = s.find(A, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("another spell named Test Second Dawn this game")
                && text.contains("third from the top"),
            "{text}"
        );
        let before = s.st.zones.libraries[0].clone();
        s.cast(NAME).pay().pass_all();
        assert!(!s.st.is_over());
        assert_eq!(s.st.player(A).life, 44);
        let mut after = s.st.zones.libraries[0].clone();
        let id = after.remove(n.saturating_sub(2));
        assert_eq!(after, before);
        assert_eq!(s.name(id), NAME);
        assert!(s.find(A, Graveyard, NAME).is_none());
        let placed = s
            .events
            .iter()
            .position(|e| {
                matches!(
                    e,
                    Event::ZoneChange {
                        from: Stack,
                        to: Library,
                        ..
                    }
                )
            })
            .unwrap();
        let gain = s
            .events
            .iter()
            .position(|e| matches!(e, Event::LifeChanged { .. }))
            .unwrap();
        assert!(placed < gain);
    }
}
#[test]
fn a_countered_spell_counts_after_turn_rotation_and_save_restore() {
    let mut sc = setup(DAWN, 12);
    sc.cards(A, Hand, &[NAME, "Test Dawn Hush"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    let first = s.st.stack[0].id;
    s.cast("Test Dawn Hush")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    let turn = s.st.turn.turn_number;
    for _ in 0..110 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert!(s.st.turn.turn_number > turn);
    assert!(s.st.player(A).cast_this_turn.is_empty());
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).players[0]
            .named_casts
            .get(NAME),
        Some(&1)
    );
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast(NAME).pay().pass_all();
        assert_eq!(g.st.result.as_ref().unwrap().winner, Some(A));
        assert_eq!(g.st.player(A).life, 40);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[n..], saved.events);
}
#[test]
fn a_spell_copy_is_neither_the_first_nor_the_second_cast() {
    let mut sc = setup(DAWN, 8);
    sc.card(A, Hand, "Test Dawn Echo");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Dawn Echo")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.player(A).named_casts.get(NAME), Some(&1));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 48);
    assert!(!s.st.is_over());
}
#[test]
fn only_the_resolving_spell_has_to_come_from_your_hand() {
    let flash = DAWN.replace("Types:Sorcery", "Types:Sorcery\nK:Flashback:0");
    for grave_first in [false, true] {
        let mut sc = setup(&flash, 8);
        sc.card(A, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        if grave_first {
            s.cast_with(NAME).pay().pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
            s.cast(NAME).pay().pass_all();
            assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
        } else {
            s.cast(NAME).pay().pass_all();
            s.cast_with(NAME).pay().pass_all();
            assert!(s.find(A, Exile, NAME).is_some());
            assert!(!s.st.is_over());
            assert_eq!(s.st.player(A).life, 48);
        }
    }
}
#[test]
fn face_down_casts_never_publish_the_hidden_name() {
    let mut sc = setup(DAWN, 8);
    let card = sc.card(A, Hand, "Test Dawn Veil");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.pick(
        "hidden",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card:c,..} if *c==card),
    )
    .pay();
    assert_eq!(s.st.player(A).cast_this_turn.len(), 1);
    for seat in [Seat::Player(B), Seat::Spectator] {
        assert!(seat_view(&s.st, seat).players[0].named_casts.is_empty());
    }
}
#[test]
fn reject_disconnected_markers_or_different_branch_guards() {
    for bad in [
        DAWN.replace("namedTest Second Dawn", "namedTest First Dawn"),
        DAWN.replace("TestDawnMarker/", "OtherMarker/"),
        DAWN.replace("LimitMax.2", "LimitMax.3"),
        DAWN.replace("wasCastFromYourHand", "wasCastFromGraveyard"),
        DAWN.replace("Defined$ Parent", "Defined$ Targeted"),
        DAWN.replace(
            "Duration$ Permanent",
            "Duration$ Permanent | SubAbility$ Heal",
        ),
        DAWN.replace("LifeAmount$ 4", "LifeAmount$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
