//! D-1046. A follow-up reuses one player target.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
use std::sync::Arc;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIND: &str = "Name:Test Rushing Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZoneAll | ValidTgts$ Player | ChangeType$ Creature.attacking | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Replace | SpellDescription$ Text.\n\
 SVar:Replace:DB$ ChangeZone | Optional$ True | Origin$ Library | Destination$ Battlefield | Tapped$ True | ChangeType$ Land.Basic | ChangeNum$ X | DefinedPlayer$ TargetedPlayer | ShuffleNonMandatory$ True | SubAbility$ Clean\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$RememberedSize\nOracle:That player may search their library.";
const OWL: &str =
    "Name:Test Silent Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Hexproof\nOracle:Text.";
const COVER: &str = "Name:Test Quick Hide\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const JOLT: &str = "Name:Test Jolt\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Opponent | NumDmg$ 1 | SubAbility$ Forget | SpellDescription$ Text.\n\
 SVar:Forget:DB$ Discard | Defined$ TargetedPlayer | Mode$ TgtChoose | NumCards$ 1 | SubAbility$ Learn\n\
 SVar:Learn:DB$ Draw | Defined$ TargetedPlayer | NumCards$ 2\nOracle:Text.";
fn scene() -> Scenario {
    let mut cat = forge_test_catalog(&[WIND, OWL, COVER, JOLT], &[]);
    let mut token = cat.get(cat.find("Test Silent Owl").unwrap()).clone();
    token.name = "Test Owl Token".into();
    token.token = true;
    Arc::make_mut(&mut cat).add(token);
    let mut sc = Scenario::new(GameConfig::constructed_1v1(), cat, 1046);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Library, "Test Silent Owl");
    sc.card(B, Hand, "Test Rushing Wind");
    sc
}
fn attack() -> (Script, [ObjectId; 3]) {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, "Test Silent Owl");
    let token = sc.card(A, Battlefield, "Test Owl Token");
    let back = sc.card(A, Battlefield, "Test Silent Owl");
    sc.card(A, Hand, "Test Quick Hide");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, "Test Rushing Wind").unwrap())).join(" ");
    assert!(
        text.contains("attacking creatures target player controls")
            && text.contains("that many basic land cards"),
        "{text}"
    );
    s.pass_all();
    for _ in 0..3 {
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        let picks = s
            .options()
            .iter()
            .position(|o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker!=back))
            .into_iter()
            .collect();
        s.respond(Response::Pick(picks));
    }
    s.pass().cast("Test Rushing Wind");
    (s, [first, token, back])
}
#[test]
fn the_target_searches_for_each_exiled_attacker_including_tokens() {
    let (mut s, [first, token, back]) = attack();
    s.target_player(A).pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    assert!(!s.st.zones.battlefield.contains(&first) && !s.st.zones.battlefield.contains(&token));
    assert!(s.st.zones.battlefield.contains(&back));
    assert!(player_view(&s.st, A).revealed.is_empty());
    let mut decline = Script::new(load_json(&save_json(&s.st)).unwrap());
    decline.pick("no search", |_, o| *o == OptionDesc::Decline);
    assert_eq!(
        decline.count(|e| matches!(e, Event::Shuffled { .. } | Event::SearchedLibrary { .. })),
        0
    );
    s.pick("search", |_, o| *o == OptionDesc::Accept);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::SearchLibrary));
    assert!(player_view(&s.st, B).revealed.is_empty() && player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 6);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    s.respond(Response::Pick(vec![0, 1]));
    let forests: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.name(*id) == "Forest")
            .collect();
    assert_eq!(forests.len(), 2);
    assert!(
        forests
            .iter()
            .all(|&id| s.st.object(id).tapped && s.st.object(id).controller == A)
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_legal_target_with_no_attackers_may_still_search_and_shuffle() {
    let (mut s, ids) = attack();
    s.target_player(B).pass_all();
    assert_eq!(s.who(), B);
    s.pick("search", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 0 });
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    assert!(ids.iter().all(|id| s.st.zones.battlefield.contains(id)));
}
#[test]
fn an_illegal_sole_target_prevents_both_instructions() {
    let (mut s, ids) = attack();
    s.target_player(A)
        .pass()
        .cast("Test Quick Hide")
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
    assert!(ids.iter().all(|id| s.st.zones.battlefield.contains(id)));
}
#[test]
fn discard_and_draw_use_the_damaged_opponent() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Jolt");
    sc.card(B, Hand, "Test Silent Owl");
    let mut s = Script::new(sc.build());
    s.cast("Test Jolt").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 19);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Discard));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.list(Hand, B).len(), 3);
    assert!(s.st.zones.list(Hand, A).is_empty());
}
#[test]
fn reject_object_missing_and_ambiguous_target_references() {
    for bad in [
        JOLT.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        JOLT.replace("ValidTgts$ Opponent", "Defined$ You"),
        JOLT.replace(
            "ValidTgts$ Opponent",
            "ValidTgts$ Player | TargetMin$ 1 | TargetMax$ 2",
        ),
        WIND.replace("TargetedPlayer", "TargetedPlayerController"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
