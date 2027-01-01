//! D-1656. Immediate casts with spell-type and mana-value tests.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAGE: &str = "Name:Test Silver Cage\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Play | Cost$ T | Valid$ Artifact.YouOwn | ValidSA$ Spell.cmcLECap | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True | SpellDescription$ Text.\n\
 SVar:Cap:Count$CardCounters.CHARGE\nOracle:Text.";
const ANVIL: &str = "Name:Test Silver Anvil\nManaCost:2\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ T | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Make | SpellDescription$ Text.\n\
 SVar:Make:DB$ Play | ValidZone$ Hand | Valid$ Card.YouOwn | ValidSA$ Instant.cmcEQCap,Sorcery.cmcEQCap | WithoutManaCost$ True | Optional$ True | Amount$ 1\n\
 SVar:Cap:Count$CardCounters.CHARGE\nOracle:Text.";
const MIRROR: &str = "Name:Test Silver Mirror\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Find | TriggerDescription$ Text.\n\
 SVar:Find:DB$ Surveil | Amount$ 1 | SubAbility$ Try\n\
 SVar:Try:DB$ Play | Valid$ Card.YouOwn | ValidSA$ Instant.cmcLE2,Sorcery.cmcLE2 | ValidZone$ Graveyard | Optional$ True | WithoutManaCost$ True | Amount$ 1 | ReplaceGraveyard$ Exile\nOracle:Text.";
const MODAL: &str = "Name:Test Old Keeper\nManaCost:1\nTypes:Creature Human\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Bright Key\nManaCost:2\nTypes:Artifact\nOracle:";
const TINY: &str = "Name:Test Sharp Light\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SLOW: &str =
    "Name:Test Last Light\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const LARGE: &str =
    "Name:Test Wide Light\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const SNAP: &str = "Name:Test Rust Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";

fn scene(mirror: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[mirror, CAGE, ANVIL, MODAL, TINY, SLOW, LARGE, SNAP], &[]),
        1656,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn counters_limit_the_artifact_face_even_after_the_source_leaves() {
    let mut sc = scene(MIRROR);
    let id = sc.card(A, Battlefield, "Test Silver Cage");
    sc.counters(id, CounterKind::CHARGE, 2);
    sc.cards(
        A,
        Hand,
        &["Test Old Keeper", "Test Sharp Light", "Test Silver Mirror"],
    );
    sc.card(B, Hand, "Test Rust Snap");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("artifact spell") && text.contains("charge counter"),
        "{text}"
    );
    s.activate("Test Silver Cage")
        .pay()
        .pass()
        .cast("Test Rust Snap")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(matches!(
        s.options(),
        [OptionDesc::CastFace { face: 1, .. }]
    ));
    assert!(player_view(&s.st, B).decision.is_none());
    s.cast_face("Test Bright Key").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Bright Key").is_some());
}

#[test]
fn exact_mana_value_uses_the_counter_just_added() {
    let mut sc = scene(MIRROR);
    let id = sc.card(A, Battlefield, "Test Silver Anvil");
    sc.counters(id, CounterKind::CHARGE, 1);
    let ids = sc.cards(
        A,
        Hand,
        &[
            "Test Sharp Light",
            "Test Last Light",
            "Test Wide Light",
            "Test Silver Cage",
        ],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Silver Anvil").pay().pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Last Light").is_some());
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn choose_from_the_whole_graveyard_after_surveil_or_mill() {
    for (surveil, accept) in [(true, true), (true, false), (false, true)] {
        let mill = MIRROR.replace("Surveil | Amount$ 1", "Mill | NumCards$ 1");
        let mut sc = scene(if surveil { MIRROR } else { &mill });
        sc.turn(A, Step::PostcombatMain);
        let mirror = sc.card(A, Battlefield, "Test Silver Mirror");
        sc.card(A, Library, "Test Last Light");
        sc.cards(
            A,
            Graveyard,
            &["Test Sharp Light", "Test Wide Light", "Test Old Keeper"],
        );
        sc.card(B, Graveyard, "Test Rust Snap");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(mirror)).join(" ");
        assert!(
            text.contains("instant or sorcery spell")
                && text.contains("your graveyard")
                && text.contains("exile it instead"),
            "{text}"
        );
        s.pass_all().pass_all();
        if surveil {
            assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 2);
        let choose = |s: &Script, o: &OptionDesc, name: &str| matches!(o,OptionDesc::Card{card} if s.name(*card)==name);
        for name in ["Test Sharp Light", "Test Last Light"] {
            assert!(s.has(|s, o| choose(s, o, name)));
        }
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
        assert_eq!(hash, s.st.state_hash());
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            if accept {
                g.pick("cast after digging", |s, o| choose(s, o, "Test Last Light"))
                    .pay()
                    .pass_all();
            } else {
                g.respond(Response::Pick(vec![]));
            }
            assert!(g.find(A, Graveyard, "Test Sharp Light").is_some());
            assert_eq!(g.find(A, Exile, "Test Last Light").is_some(), accept);
            assert_eq!(g.st.player(A).life, if accept { 44 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn reject_mixed_or_unsupported_filters_and_replacements() {
    for bad in [
        MIRROR.replace("Sorcery.cmcLE2", "Sorcery.cmcLE3"),
        MIRROR.replace("Card.YouOwn", "Card"),
        MIRROR.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Library"),
        MIRROR.replace("Optional$ True", "Optional$ False"),
        CAGE.replace("Artifact.YouOwn", "Artifact.YouOwn+Legendary"),
        CAGE.replace("Artifact.YouOwn", "Artifact.OppOwn"),
        ANVIL.replace("Instant.cmcEQCap", "Instant.cmcEQCap+Red"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn damage_limit_on_sorcery_does_not_allow_an_instant() {
    let bell = "Name:Test Silver Bell\nManaCost:1\nTypes:Artifact\n\
        A:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\n\
        T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Cast | OptionalDecider$ You | TriggerDescription$ Text.\n\
        SVar:Cast:DB$ Play | Valid$ Card.YouOwn | ValidSA$ Sorcery.cmcLELimit | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True\n\
        SVar:Limit:TriggerCount$DamageAmount\nOracle:Text.";
    let mut sc = scene(bell);
    sc.card(A, Battlefield, "Test Silver Bell");
    let ids = sc.cards(A, Hand, &["Test Sharp Light", "Test Last Light"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Silver Bell")
        .target_player(B)
        .pay()
        .pass_all()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.player(A).life, 40);
}

// D-1546. The targeted opponent's whole graveyard or the caster's own hand.
const TIDE:&str="Name:Test Silver Tide
ManaCost:0
Types:Sorcery
A:SP$ Mill | NumCards$ 1 | ValidTgts$ Opponent | SubAbility$ Borrow | SpellDescription$ Text.
SVar:Borrow:DB$ Play | ValidZone$ Graveyard | Valid$ Card.TargetedPlayerCtrl | Controller$ You | WithoutManaCost$ True | ValidSA$ Instant,Sorcery | Optional$ True | Amount$ 1 | ReplaceGraveyard$ Exile
Oracle:Text.";
const DENY: &str = "Name:Test Cold Snap\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const VIAL:&str="Name:Test Silver Vial
ManaCost:1
Types:Artifact
A:AB$ Play | Cost$ T | ValidZone$ Hand | Valid$ Card.YouOwn | ValidSA$ Instant,Sorcery | Controller$ You | WithoutManaCost$ True | Optional$ True | SpellDescription$ Text.
Oracle:Text.";
fn tide() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TIDE, DENY, TINY, SLOW, MODAL, LARGE], &[]),
        1546,
    );
    let c = PlayerId(2);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, c] {
        sc.library(p, "Island", 5);
    }
    sc.card(A, Hand, "Test Silver Tide");
    sc.card(B, Hand, "Test Cold Snap");
    sc.card(A, Graveyard, "Test Wide Light");
    sc.card(c, Graveyard, "Test Wide Light");
    sc.cards(B, Graveyard, &["Test Sharp Light", "Test Old Keeper"]);
    sc.card(B, Library, "Test Last Light");
    Script::new(sc.build())
}
#[test]
fn mill_then_choose_an_earlier_spell_a_new_spell_or_neither() {
    assert!(
        forge_test_blockers(TIDE).is_empty(),
        "{:?}",
        forge_test_blockers(TIDE)
    );
    for (name, life) in [("Test Sharp Light", 43), ("Test Last Light", 44), ("", 40)] {
        let mut s = tide();
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Silver Tide").unwrap())).join(" ");
        assert!(
            text.contains("that player's graveyard") && text.contains("exile it instead"),
            "{text}"
        );
        s.cast("Test Silver Tide").target_player(B).pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 2);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            if name.is_empty() {
                g.respond(Response::Pick(vec![]));
                assert!(g.st.zones.exile.is_empty());
            } else {
                g.pick(
                    "opponent's spell",
                    |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
                )
                .pay()
                .pass_all();
                assert!(g.find(B, Exile, name).is_some());
            }
            assert!(g.find(A, Graveyard, "Test Silver Tide").is_some());
            assert_eq!(g.st.player(A).life, life);
            assert_eq!(g.st.player(B).life, 40);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn a_countered_borrowed_spell_is_exiled_by_itself() {
    let mut s = tide();
    s.cast("Test Silver Tide").target_player(B).pass_all();
    s.pick(
        "borrow",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Sharp Light"),
    )
    .pay();
    s.pass()
        .cast("Test Cold Snap")
        .target("Test Sharp Light")
        .pass_all();
    assert!(s.find(B, Exile, "Test Sharp Light").is_some());
    assert!(s.find(B, Graveyard, "Test Cold Snap").is_some());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn spell_filter_from_hand_has_no_mana_value_ceiling_or_exile_replacement() {
    assert!(
        forge_test_blockers(VIAL).is_empty(),
        "{:?}",
        forge_test_blockers(VIAL)
    );
    let mut sc = scene(VIAL);
    sc.card(A, Battlefield, "Test Silver Vial");
    sc.cards(
        A,
        Hand,
        &["Test Old Keeper", "Test Last Light", "Test Wide Light"],
    );
    sc.card(B, Hand, "Test Sharp Light");
    let mut s = Script::new(sc.build());
    s.activate("Test Silver Vial").pass_all();
    assert_eq!(s.options().len(), 2);
    s.pick(
        "wide",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Wide Light"),
    )
    .pay()
    .pass_all();
    assert!(s.find(A, Graveyard, "Test Wide Light").is_some());
    assert_eq!(s.st.player(A).life, 45);
}
#[test]
fn reject_other_payment_zones_and_missing_links() {
    for (a, b) in [
        ("ValidTgts$ Opponent", "ValidTgts$ Player"),
        (" | ReplaceGraveyard$ Exile", ""),
        ("Card.TargetedPlayerCtrl", "Card.YouOwn"),
        ("Optional$ True", "Optional$ False"),
        ("Amount$ 1", "Amount$ 2"),
        ("Instant,Sorcery", "Instant,Creature"),
    ] {
        let bad = TIDE.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
