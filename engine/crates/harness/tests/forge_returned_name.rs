//! D-870. CR 201.2, 608.2h, 611.2a. Invented scripts only.
use card_model::{ContinuousEffect, PlayerRule};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LARK: &str = "Name:Test Alpine Lark\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Flight\n\
    SVar:Flight:DB$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Hand | RememberLKI$ True | SubAbility$ Pause\n\
    SVar:Pause:DB$ Effect | Duration$ UntilYourNextTurn | RememberObjects$ RememberedLKI & RememberedOwner | StaticAbilities$ Lock | SubAbility$ Clear\n\
    SVar:Lock:Mode$ CantBeCast | Caster$ Player.IsRemembered | ValidCard$ Card.nonLand+sharesNameWith RememberedLKI\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const CAT: &str =
    "Name:Test Mist Cat\nManaCost:0\nTypes:Creature Cat\nPT:3/3\nK:Flash\nOracle:Flash";
const FOX: &str =
    "Name:Test Autumn Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nK:Flash\nOracle:Flash";
const RETURN: &str = "Name:Test Departure\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![LARK, CAT, FOX, RETURN];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        870,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &["Test Mist Cat", "Test Autumn Fox"]);
    }
    sc.card(A, Hand, "Test Alpine Lark");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn alter(s: &mut Script, id: ObjectId, controller: PlayerId, effect: ContinuousEffect) {
    let card = s.st.object(id).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: id,
            card,
            controller,
            affected: vec![id],
            effects: vec![effect],
            until_end_of_turn: false,
        },
    );
}

fn until(s: &mut Script, p: PlayerId) {
    for _ in 0..160 {
        if s.kind() == ChoiceKind::Priority
            && s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("unreached upkeep");
}

#[test]
fn owner_not_controller_and_each_turn_boundary_survives_reload_and_source_departure() {
    let mut sc = scene(&[]);
    let body = sc.card(B, Battlefield, "Test Mist Cat");
    sc.card(A, Hand, "Test Departure");
    let mut s = Script::new(sc.build());
    alter(&mut s, body, C, ContinuousEffect::GainControl);
    assert_eq!(engine_core::layers::chars(&s.st, body).controller, C);
    s.cast("Test Alpine Lark")
        .pass_all()
        .target_object(body)
        .pass_all();
    assert_eq!(s.st.zones.list(Hand, B).len(), 3);
    s.cast("Test Departure")
        .target("Test Alpine Lark")
        .pass_all();
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut other] {
        let board = player_view(&g.st, C);
        assert_eq!(board.lasting[0].affected_player, Some(B));
        assert_eq!(
            board.lasting[0].spell_name.as_deref(),
            Some("Test Mist Cat")
        );
        assert!(
            board.players[B.index()]
                .rules
                .contains(&PlayerRule::CantCastNamed(Some("Test Mist Cat".into())))
        );
        assert!(g.can_cast("Test Mist Cat"));
        g.pass();
        assert_eq!(g.who(), B);
        assert!(!g.can_cast("Test Mist Cat") && g.can_cast("Test Autumn Fox"));
        g.pass();
        assert!(g.can_cast("Test Mist Cat"));
        until(g, B);
        assert!(!g.can_cast("Test Mist Cat"));
        until(g, C);
        assert!(!player_view(&g.st, C).lasting.is_empty());
        until(g, A);
        assert!(player_view(&g.st, C).lasting.is_empty());
        g.pass();
        assert!(g.can_cast("Test Mist Cat"));
    }
    assert_eq!(s.st.state_hash(), other.st.state_hash());
    assert_eq!(&s.events[mark..], other.events);
}

#[test]
fn name_is_the_last_battlefield_value_even_if_the_card_now_has_another_name() {
    let mut sc = scene(&[]);
    let body = sc.card(B, Battlefield, "Test Mist Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Alpine Lark").pass_all().target_object(body);
    alter(
        &mut s,
        body,
        B,
        ContinuousEffect::SetName("Test Autumn Fox".into()),
    );
    s.pass_all().pass();
    assert!(s.can_cast("Test Mist Cat"));
    assert!(!s.can_cast("Test Autumn Fox"));
}

#[test]
fn a_banned_front_does_not_block_the_other_modal_face() {
    const MODAL: &str = "Name:Test Mist Hound\nManaCost:0\nTypes:Creature Dog\nPT:2/2\nK:Flash\n\
        AlternateMode:Modal\nOracle:Flash\n\nALTERNATE\n\nName:Test Hide\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let mut sc = scene(&[MODAL]);
    let body = sc.card(B, Battlefield, "Test Mist Hound");
    let mut s = Script::new(sc.build());
    s.cast("Test Alpine Lark")
        .pass_all()
        .target_object(body)
        .pass_all()
        .pass();
    assert!(!s.can_cast("Test Mist Hound"));
    s.cast_face("Test Hide").pass_all();
    assert!(player_view(&s.st, A).lasting[0].until_your_turn_begins);
}

#[test]
fn fused_spell_has_both_names_and_single_halves_have_only_one() {
    const PAIR: &str = "Name:Test Day\nManaCost:0\nTypes:Instant\nK:Fuse\n\
        A:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test Night\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scene(&[PAIR]);
    let body = sc.card(B, Battlefield, "Test Mist Cat");
    sc.card(B, Hand, "Test Day // Test Night");
    let mut s = Script::new(sc.build());
    alter(
        &mut s,
        body,
        B,
        ContinuousEffect::SetName("Test Night".into()),
    );
    s.cast("Test Alpine Lark")
        .pass_all()
        .target_object(body)
        .pass_all()
        .pass();
    assert!(!s.can_cast("Test Day // Test Night"));
    assert!(!s.has(
        |s, o| matches!(o,OptionDesc::CastFace{card,face} if s.face_name(*card,*face)=="Test Night")
    ));
    s.cast_face("Test Day");
}

#[test]
fn a_face_down_creature_supplies_no_name() {
    const CLOUD: &str = "Name:Test Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Manifest\nOracle:Text.";
    let mut sc = scene(&[CLOUD]);
    sc.card(B, Library, "Test Mist Cat");
    sc.card(B, Hand, "Test Cloud");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Cloud").pass_all();
    let body = s.st.zones.battlefield[0];
    assert!(engine_core::layers::chars(&s.st, body).name.is_empty());
    s.cast("Test Alpine Lark")
        .pass_all()
        .target_object(body)
        .pass_all()
        .pass();
    assert!(player_view(&s.st, C).lasting.is_empty());
    assert!(s.can_cast("Test Mist Cat"));
}

#[test]
fn an_illegal_target_skips_both_instructions() {
    let mut sc = scene(&[]);
    let body = sc.card(B, Battlefield, "Test Mist Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Alpine Lark").pass_all().target_object(body);
    alter(&mut s, body, A, ContinuousEffect::GainControl);
    s.pass_all();
    assert!(player_view(&s.st, A).lasting.is_empty());
    assert!(s.st.zones.battlefield.contains(&body));
}

#[test]
fn describes_duration_and_rejects_unpaired_lki() {
    let cat = forge_test_catalog(&[LARK], &[]);
    let text =
        card_model::describe::rules_text(cat.get(cat.find("Test Alpine Lark").unwrap())).join(" ");
    assert!(
        text.contains("owner can't cast spells with the same name")
            && text.contains("until your next turn"),
        "{text}"
    );
    for invalid in [
        LARK.replace("RememberedOwner", "RememberedController"),
        LARK.replace("UntilYourNextTurn", "EndOfTurn"),
        LARK.replace("Destination$ Hand", "Destination$ Library"),
        LARK.replace("sharesNameWith RememberedLKI", "sharesNameWith Self"),
        LARK.replace("RememberLKI$ True", "RememberLKI$ False"),
        LARK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
