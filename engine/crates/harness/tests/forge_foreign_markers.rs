//! D-965. See docs/rules-notes/d965-marked-exile.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEEPER: &str = "Test Coat Check";
const CAT: &str = "Test Button Cat";
const NOW: &str = "Test Loose Thread";
const LAND: &str = "Test Fabric Market";
const MARK: &str = "Name:Test Coat Check\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Discarded | ValidCard$ Card.OppOwn | TriggerZones$ Battlefield | Execute$ File | TriggerDescription$ Text.\n\
 SVar:File:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Exile | WithCountersType$ RECEIPT\n\
 S:Mode$ Continuous | Condition$ PlayerTurn | MayPlay$ True | Affected$ Card.YouDontOwn+counters_GE1_RECEIPT | AffectedZone$ Exile | MayPlayIgnoreType$ True | Description$ Text.\n\
 A:AB$ Discard | Cost$ T | Defined$ Opponent | Mode$ TgtChoose | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Text.";
const FELINE: &str = "Name:Test Button Cat\nManaCost:W C\nTypes:Creature Cat\nPT:2/2\nOracle:";
const CAST: &str = "Name:Test Loose Thread\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Fabric Market\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Fabric Day\nManaCost:R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Loose Stitch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Patch Job\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn receipt() -> CounterKind {
    CounterKind::Named(CounterName::new("receipt").unwrap())
}
fn base() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MARK, FELINE, CAST, BOTH, KILL, RETURN], &[]),
        965,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Battlefield, &[KEEPER, "Forest", "Forest"]);
    sc
}
fn discard(s: &mut Script) {
    s.activate(KEEPER).pay().pass_all();
    if s.kind() == ChoiceKind::Discard {
        assert_eq!(s.who(), B);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.st.stack.len(), 1);
}
fn castable(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id))
}

#[test]
fn cr_118_14_a_discard_can_be_cast_with_mana_of_any_type() {
    let mut sc = base();
    sc.card(B, Hand, CAT);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, KEEPER).unwrap())).join(" ");
    assert!(
        text.contains("an opponent discards")
            && text.contains("a receipt counter on it")
            && text.contains("During each of your turns")
            && text.contains("mana of any type"),
        "{text}"
    );
    discard(&mut s);
    let old = s.find(B, Graveyard, CAT).unwrap();
    s.pass_all();
    let exiled = s.find(B, Exile, CAT).unwrap();
    assert_ne!(old, exiled);
    assert_eq!(s.st.object(exiled).counters_of(receipt()), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        // Two green sources for a white and a colorless requirement.
        g.cast(CAT).pay().pass_all();
        let id = g.find(B, Battlefield, CAT).unwrap();
        assert_eq!(chars(&g.st, id).controller, A);
        assert_eq!(g.st.object(id).counters_of(receipt()), 0);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_611_3_permission_tracks_current_counters_owner_turn_and_source() {
    let mut sc = base();
    let own = sc.card(A, Exile, NOW);
    let foreign = sc.card(B, Exile, NOW);
    let unmarked = sc.card(B, Exile, NOW);
    let wrong = sc.card(B, Exile, NOW);
    sc.counters(own, receipt(), 1);
    sc.counters(foreign, receipt(), 2);
    sc.counters(wrong, CounterKind::VOID, 1);
    sc.card(A, Hand, "Test Loose Stitch");
    let mut other = base();
    let id = other.card(B, Exile, NOW);
    other.counters(id, receipt(), 1);
    other.turn(B, Step::PrecombatMain);
    let mut inactive = Script::new(other.build());
    inactive.pass();
    assert_eq!(inactive.who(), A);
    assert!(!inactive.can_cast(NOW));
    let mut s = Script::new(sc.build());
    assert!(castable(&s, foreign));
    for id in [own, unmarked, wrong] {
        assert!(!castable(&s, id));
    }
    s.cast("Test Loose Stitch").target(KEEPER);
    assert!(castable(&s, foreign));
    s.pass_all();
    assert!(s.find(A, Graveyard, KEEPER).is_some());
    assert!(!s.can_cast(NOW));
    assert_eq!(s.st.object(foreign).counters_of(receipt()), 2);
}
#[test]
fn cr_305_2_a_foreign_land_uses_the_turns_allowance_and_the_back_is_a_spell() {
    let mut sc = base();
    let id = sc.card(B, Exile, LAND);
    sc.counters(id, receipt(), 1);
    sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    let mut back = Script::new(s.st.clone());
    s.pick(
        "play the land",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
    );
    let permanent = s.find(B, Battlefield, LAND).unwrap();
    assert_eq!(chars(&s.st, permanent).controller, A);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    back.pick(
        "cast the back",
        |_, o| matches!(o,OptionDesc::CastFace{card,face:1} if *card==id),
    )
    .pay()
    .pass_all();
    assert_eq!(back.st.player(A).life, 43);
    assert!(back.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
#[test]
fn cr_400_7_the_trigger_cannot_take_a_card_after_it_left_the_graveyard() {
    let mut sc = base();
    sc.card(A, Hand, "Test Patch Job");
    sc.card(B, Hand, CAT);
    let mut s = Script::new(sc.build());
    discard(&mut s);
    s.cast("Test Patch Job").target(CAT).pass_all().pass_all();
    assert!(s.find(B, Hand, CAT).is_some());
    assert!(s.find(B, Exile, CAT).is_none());
}
#[test]
fn reject_broader_or_malformed_marker_rules() {
    for bad in [
        MARK.replace(
            "WithCountersType$ RECEIPT",
            "WithCountersType$ RECEIPT | WithCountersAmount$ X",
        ),
        MARK.replace("Defined$ TriggeredCard", "Defined$ Targeted"),
        MARK.replace("Condition$ PlayerTurn | ", ""),
        MARK.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        MARK.replace("counters_GE1_", "counters_GE2_"),
        MARK.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        MARK.replace("YouDontOwn+", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
