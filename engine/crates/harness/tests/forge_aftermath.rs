//! D-410. Invented scripts, see docs/rules-notes/d410-aftermath.md.
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PAIR: &str = "Test Sip // Test Sup";
const SPLIT: &str = "Name:Test Sip\nManaCost:1\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Sup\nManaCost:2\nTypes:Sorcery\nK:Aftermath\n\
A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Aftermath\\nText.";
const STOP: &str = "Name:Test No Supper\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BEAST: &str =
    "Name:Test Supper Bear\nManaCost:4\nTypes:Creature Bear\nPT:4/4\nK:Cascade\nOracle:Cascade";
const GRANT: &str = "Name:Test Supper Gate\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.YouOwn+nonLand | AffectedZone$ Graveyard | AddKeyword$ Escape:CardManaCost ExileFromGrave<3/Card.Other/other> | Description$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Supper Echo\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Instant.YouOwn,Sorcery.YouOwn | AffectedZone$ Graveyard | AddKeyword$ Flashback | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPLIT, BEAST, STOP, GRANT, ECHO], &[]),
        410,
    );
    sc.library(B, "Forest", 10);
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc
}
fn faces(s: &Script) -> Vec<u8> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastFace { face, .. } => Some(*face),
            _ => None,
        })
        .collect()
}
#[test]
fn cr_709_3a_cast_each_half_only_from_its_own_zone() {
    let mut sc = setup();
    let card = sc.card(A, Hand, PAIR);
    sc.card(B, Graveyard, PAIR);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, card).mana_value(), 3);
    assert_eq!(faces(&s), [1]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.cast_face("Test Sip").pay().pass_all();
    assert_eq!(faces(&s), [2]);
    assert!(!s.can_cast_with("Test Sup"));
    s.cast_face("Test Sup");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        let spell = chars(&g.st, g.st.stack[0].id);
        assert_eq!(spell.mana_value(), 2);
        assert_eq!(spell.name, "Test Sup");
        g.pass_all();
        assert_eq!(g.st.player(A).life, 25);
        assert!(g.find(A, Exile, PAIR).is_some());
        assert!(g.find(B, Graveyard, PAIR).is_some());
        assert!(faces(g).is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_702_127a_exile_even_when_countered() {
    let mut sc = setup();
    sc.card(A, Graveyard, PAIR);
    sc.card(B, Hand, "Test No Supper");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Sup").pay().pass();
    let spell = s.st.stack[0].id;
    s.cast("Test No Supper").target_object(spell).pass_all();
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.find(A, Exile, PAIR).is_some());
}
#[test]
fn cr_101_2_cascade_offers_only_the_first_half() {
    let mut sc = setup();
    sc.card(A, Library, PAIR);
    sc.card(A, Hand, "Test Supper Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Supper Bear").pay().pass_all();
    assert_eq!(faces(&s), [1]);
    s.cast_face("Test Sip").pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert!(s.find(A, Graveyard, PAIR).is_some());
}
#[test]
fn cr_702_127a_escape_and_aftermath_are_independent_permissions() {
    for second in [true, false] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Supper Gate");
        sc.card(A, Graveyard, PAIR);
        sc.cards(A, Graveyard, &["Forest"; 3]);
        let mut s = Script::new(sc.build());
        assert_eq!(faces(&s), [2]);
        assert!(s.can_cast_with("Test Sip") && s.can_cast_with("Test Sup"));
        s.cast_with(if second { "Test Sup" } else { "Test Sip" })
            .pay()
            .respond(Response::Pick(vec![0, 1, 2]))
            .pass_all();
        assert_eq!(s.find(A, Exile, PAIR).is_some(), second);
        assert_eq!(s.find(A, Graveyard, PAIR).is_some(), !second);
    }
}
#[test]
fn cr_307_1_normal_sorcery_timing_still_applies() {
    let mut sc = setup();
    sc.card(A, Graveyard, PAIR);
    sc.card(A, Hand, PAIR);
    sc.turn(A, Step::Upkeep);
    let s = Script::new(sc.build());
    assert_eq!(faces(&s), [1]);
}
#[test]
fn reject_unsupported_aftermath_layouts() {
    for bad in [
        STOP.replace("Types:Instant", "Types:Instant\nK:Aftermath"),
        SPLIT.replace("K:Aftermath", "K:Aftermath\nK:Aftermath"),
        SPLIT
            .replace("K:Aftermath\n", "")
            .replace("AlternateMode:Split", "K:Aftermath\nAlternateMode:Split"),
        SPLIT.replace("K:Aftermath", "K:Aftermath:2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_616_1_granted_flashback_and_aftermath_offer_both_replacements() {
    for own in [true, false] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Supper Echo");
        sc.card(A, Graveyard, PAIR);
        let mut s = Script::new(sc.build());
        assert_eq!(faces(&s), [2]);
        s.cast_with("Test Sup").pay().pass_all();
        assert_eq!(s.kind(), engine_core::ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        s.pick("replacement", |g, o| {
            matches!(o,OptionDesc::Replacement{ability,..}
            if matches!(g.st.catalog.ability(*ability),card_model::AbilityDef::Aftermath)==own)
        });
        assert!(s.find(A, Exile, PAIR).is_some());
    }
}

#[test]
fn cr_608_2c_an_aftermath_header_can_precede_a_shuffle_but_no_exile_instruction() {
    let wave=SPLIT.replace("A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Aftermath\\nText.",
        "A:SP$ ChangeZoneAll | ChangeType$ Card | Origin$ Hand,Graveyard | Destination$ Library | Shuffle$ True | UseAllOriginZones$ True | SubAbility$ Next | SpellDescription$ Text.\n\
         SVar:Next:DB$ Draw | Defined$ Player | NumCards$ 2\n\
         Oracle:Aftermath (A reminder.)\\nEach player shuffles their hand and graveyard into their library, then draws two cards.");
    assert!(wave.contains("ChangeZoneAll"));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&wave], &[]),
        410,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Hand, "Island");
    }
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Graveyard, PAIR);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Sup").pay().pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
    assert!(s.find(A, Exile, PAIR).is_some());
    let early = wave.replace("Each player", "Exile this spell. Each player");
    assert!(!forge_test_blockers(&early).is_empty());
}
