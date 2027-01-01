//! D-2129. Command-zone abilities in the graveyard view and proposed face.
use card_model::{CounterKind, Keyword};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Wood Sprite\nManaCost:3\nTypes:Legendary Planeswalker\nLoyalty:2\n\
A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Name$ Emblem — Test Sprite | Duration$ Permanent | StaticAbilities$ Echo | SpellDescription$ Text.\n\
SVar:Echo:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Instant.YouOwn,Sorcery.YouOwn | AddKeyword$ Retrace | Description$ Text.\nOracle:Text.";
const CALL: &str = "Name:Test Wild Call\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test High Tide\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Green Bat\nManaCost:0\nTypes:Creature Bat\nPT:2/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
Name:Test Chirp\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WALKER, CALL, FLASH, OTHER], &[]),
        2129,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    let walker = sc.card(A, Battlefield, "Test Wood Sprite");
    sc.counters(walker, CounterKind::LOYALTY, 2);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn option(id: ObjectId, face: u8) -> OptionDesc {
    OptionDesc::CastRetrace {
        card: id,
        face,
        alt: None,
    }
}
fn start(s: &mut Script, id: ObjectId, face: u8) {
    s.pick("retrace", |_, o| *o == option(id, face)).pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
}
fn discard(s: &mut Script, id: ObjectId) {
    s.pick("discard a land", |_, o| *o == OptionDesc::Card { card: id })
        .pay();
}
#[test]
fn cr_114_4_grants_survive_their_creator_and_follow_zone_changes() {
    let mut sc = scene();
    let opponent = sc.card(B, Graveyard, "Test Wild Call");
    let hand = sc.card(A, Hand, "Test Wild Call");
    let call = sc.card(A, Graveyard, "Test Wild Call");
    let first = sc.card(A, Hand, "Plains");
    let second = sc.card(A, Hand, "Forest");
    sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    assert!(!s.options().contains(&option(call, 0)));
    s.activate("Test Wood Sprite");
    assert!(s.find(A, Graveyard, "Test Wood Sprite").is_some());
    s.pass_all();
    let view = engine_core::player_view(&s.st, B);
    let text = &view.players[A.index()].emblems[0].text[0];
    assert!(
        text.contains("in your graveyard") && text.contains("retrace"),
        "{text}"
    );
    for id in [hand, opponent, call] {
        assert_eq!(chars(&s.st, id).has(Keyword::Retrace), id == call);
    }
    start(&mut s, call, 0);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        discard(g, first);
        g.pass_all();
        let next = g.find(A, Graveyard, "Test Wild Call").unwrap();
        assert_ne!(call, next);
        start(g, next, 0);
        discard(g, second);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 24);
        let last = g.find(A, Graveyard, "Test Wild Call").unwrap();
        assert!(!g.options().contains(&option(last, 0)));
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert!(g.find(A, Graveyard, "Plains").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_702_81_instant_timing_and_mana_are_still_required() {
    for mana in [false, true] {
        let mut sc = scene();
        if mana {
            sc.card(A, Battlefield, "Island");
        }
        let instant = sc.card(A, Graveyard, "Test High Tide");
        let sorcery = sc.card(A, Graveyard, "Test Wild Call");
        let land = sc.card(A, Hand, "Mountain");
        sc.card(A, Hand, "Test Wild Call");
        let mut s = Script::new(sc.build());
        s.activate("Test Wood Sprite").pass_all();
        assert!(s.options().contains(&option(sorcery, 0)));
        s.cast("Test Wild Call");
        assert!(!s.options().contains(&option(sorcery, 0)));
        assert_eq!(s.options().contains(&option(instant, 0)), mana);
        if mana {
            start(&mut s, instant, 0);
            discard(&mut s, land);
            s.pass_all().pass_all();
            assert_eq!(s.st.player(A).life, 25);
            assert!(s.find(A, Graveyard, "Test High Tide").is_some());
        }
    }
}
#[test]
fn cr_601_3e_an_emblem_alone_can_grant_permission_for_the_proposed_face() {
    let mut sc = scene();
    let card = sc.card(A, Graveyard, "Test Green Bat");
    let land = sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    assert!(!s.options().contains(&option(card, 1)));
    s.activate("Test Wood Sprite").pass_all();
    assert!(!chars(&s.st, card).has(Keyword::Retrace));
    assert!(!s.options().contains(&option(card, 0)));
    start(&mut s, card, 1);
    discard(&mut s, land);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert!(s.find(A, Graveyard, "Test Green Bat").is_some());
}
#[test]
fn no_unrelated_emblem_zone_or_keyword() {
    for script in [
        WALKER.replace("Graveyard", "Hand"),
        WALKER.replace("Retrace", "Flash"),
        WALKER.replace("Instant.YouOwn,Sorcery.YouOwn", "Creature.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
