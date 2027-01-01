//! D-154. Invented cards and tokens. Rules in docs/rules-notes/d154-powerstone-mana.md.
use card_model::describe::rules_text;
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const C: ManaType = ManaType::Colorless;
const U: ManaType = ManaType::Blue;
const MANA: &str = "A:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ CantCastNonArtifactSpells | SpellDescription$ Text.";
const FILTER: &str = "Name:Test Sieve\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ U B | SpellDescription$ Text.\nOracle:Text.";
const ROBOT: &str = "Name:Test Robot\nManaCost:1\nTypes:Artifact Creature Robot\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Grizzly\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";

fn rock() -> String {
    format!("Name:Test Battery\nManaCost:2\nTypes:Artifact\n{MANA}\nOracle:Text.")
}

fn scenario(extra: &[&str]) -> Scenario {
    let stone = rock();
    let token = format!(
        "Name:Test Battery Token\nManaCost:no cost\nColors:colorless\nTypes:Artifact Powerstone\n{MANA}\nOracle:Text."
    );
    let mut cards = vec![stone.as_str(), FILTER, ROBOT, BEAR];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[("c_a_test_battery", &token)]),
        154,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn can_tap(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}

// CR 106.6. Apply the same test before generating the mana and while
// it's floating. Artifact creatures qualify.
#[test]
fn only_artifact_spells() {
    for floating in [false, true] {
        let mut sc = scenario(&[]);
        let id = sc.card(P0, Zone::Battlefield, "Test Battery");
        sc.cards(P0, Zone::Hand, &["Test Grizzly", "Test Robot"]);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("can't be spent to cast a nonartifact spell")
        );
        if floating {
            s.tap("Test Battery", C);
        }
        assert!(s.can_cast("Test Robot"));
        assert!(!s.can_cast("Test Grizzly"));
        s.cast("Test Robot").pay().pass_all();
        assert!(s.find(P0, Zone::Battlefield, "Test Robot").is_some());
        assert!(s.st.player(P0).restricted_mana.is_empty());
        assert!(s.st.object(id).tapped);
    }
}

// CR 111.10h. The token's definition doesn't force it to enter tapped.
#[test]
fn only_the_creating_instruction_says_tapped() {
    for tapped in [false, true] {
        let modifier = if tapped { " | TokenTapped$ True" } else { "" };
        let spell = format!(
            "Name:Test Foundry\nManaCost:G\nTypes:Sorcery\nA:SP$ Token | TokenScript$ c_a_test_battery{modifier} | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scenario(&[&spell]);
        sc.card(P0, Zone::Battlefield, "Forest");
        sc.cards(
            P0,
            Zone::Hand,
            &["Test Foundry", "Test Robot", "Test Grizzly"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Foundry").pay().pass_all();
        let stone = s.find(P0, Zone::Battlefield, "Test Battery Token").unwrap();
        assert_eq!(s.st.object(stone).tapped, tapped);
        assert_eq!(can_tap(&s, stone), !tapped);
        assert_eq!(s.can_cast("Test Robot"), !tapped);
        assert!(!s.can_cast("Test Grizzly"));
    }
}

// CR 605.3a-b. Pay an activation with the restricted unit. The result
// of that ability can then pay even a nonartifact spell.
#[test]
fn spend_on_a_filter_before_or_during_casting() {
    let pair = "Name:Test Pair\nManaCost:U B\nTypes:Creature Bird\nPT:2/2\nOracle:";
    let larger = pair
        .replace("Test Pair", "Test Bigger")
        .replace("ManaCost:U B", "ManaCost:1 U B");
    for floating in [false, true] {
        let mut sc = scenario(&[pair, &larger]);
        let stone = sc.card(P0, Zone::Battlefield, "Test Battery");
        let filter = sc.card(P0, Zone::Battlefield, "Test Sieve");
        sc.cards(P0, Zone::Hand, &["Test Pair", "Test Bigger"]);
        let mut s = Script::new(sc.build());
        assert!(s.can_cast("Test Pair"));
        assert!(!s.can_cast("Test Bigger"));
        assert!(!can_tap(&s, filter));
        if !floating {
            s.cast("Test Pair");
        }
        assert!(can_tap(&s, stone));
        s.tap("Test Battery", C);
        assert!(can_tap(&s, filter));
        let mut copy = load_json(&save_json(&s.st)).unwrap();
        let index = s
            .options()
            .iter()
            .position(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==filter))
            .unwrap();
        let next = step(&mut copy, Response::Pick(vec![index])).unwrap();
        let start = s.events.len();
        s.tap("Test Sieve", U);
        assert_eq!(s.events[start..], next.truth);
        assert_eq!(s.st.state_hash(), copy.state_hash());
        assert!(s.events.iter().any(|e| matches!(e,Event::CarriedManaSpent{mana:ManaType::Colorless,on:Some(id),..} if *id==filter)));
        if floating {
            s.cast("Test Pair").pay();
        }
        s.pass_all();
        assert!(s.find(P0, Zone::Battlefield, "Test Pair").is_some());
        assert!(s.st.player(P0).restricted_mana.is_empty());
        assert_eq!(s.st.player(P0).mana_pool.total(), 0);
    }
}

// CR 106.6. A payment while resolving an ability is not the cost of
// the original spell. A restriction specifically to artifact spells
// would not cover this payment.
#[test]
fn activation_and_resolution_costs() {
    let engine = "Name:Test Dial\nManaCost:2\nTypes:Enchantment\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let tax = "Name:Test Toll\nManaCost:1\nTypes:Enchantment\nT:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Bill | TriggerDescription$ Text.\nSVar:Bill:DB$ Draw | Defined$ You | UnlessCost$ 1 | UnlessPayer$ TriggeredActivator | NumCards$ 1\nOracle:Text.";
    let mut sc = scenario(&[engine, tax]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Dial", "Test Battery", "Test Battery", "Forest"],
    );
    sc.card(P1, Zone::Battlefield, "Test Toll");
    sc.card(P0, Zone::Hand, "Test Grizzly");
    let mut s = Script::new(sc.build());
    let life = s.st.player(P0).life;
    s.activate("Test Dial").tap("Test Battery", C).pass_all();
    assert_eq!(s.st.player(P0).life, life + 2);
    s.cast("Test Grizzly")
        .tap("Forest", ManaType::Green)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 0);
    assert!(s.st.player(P0).restricted_mana.is_empty());
}

#[test]
fn incompatible_restriction_shapes_stay_blocked() {
    for (old, new) in [
        (
            "CantCastNonArtifactSpells",
            "CantCastNonArtifactSpells,Spell.Creature",
        ),
        (
            "CantCastNonArtifactSpells",
            "CantCastNonArtifactSpells | AddsNoCounter$ True",
        ),
        ("CantCastNonArtifactSpells", "CantPayGenericCosts,Spell"),
        ("Cost$ T", "Cost$ 1 T"),
        ("Produced$ C", "Produced$ U B"),
    ] {
        assert!(
            !forge_test_blockers(&rock().replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

// CR 712.8c. Only the selected spell face matters, and a blue unit
// with this restriction is still blue.
#[test]
fn front_nonartifact_and_back_artifact() {
    let modal = "Name:Test Insight\nManaCost:U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Reader\nManaCost:U\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:";
    let blue = rock()
        .replace("Test Battery", "Test Reservoir")
        .replace("Produced$ C", "Produced$ U");
    let mut sc = scenario(&[&blue, modal]);
    sc.card(P0, Zone::Battlefield, "Test Reservoir");
    sc.card(P0, Zone::Hand, "Test Insight");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Insight"));
    s.cast_face("Test Reader")
        .tap("Test Reservoir", U)
        .pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Reader").is_some());
}

// CR 106.12a. This separate mana ability makes unrestricted mana.
// One tap can fund a nonartifact spell for one, but never for two.
#[test]
fn the_extra_unit_is_not_restricted() {
    let gift = "Name:Test Resonance\nManaCost:2\nTypes:Enchantment\nT:Mode$ TapsForMana | ValidCard$ Artifact | Activator$ You | Execute$ Gift | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\nSVar:Gift:DB$ Mana | Produced$ G\nOracle:Text.";
    let two = BEAR
        .replace("Test Grizzly", "Test Cub Pair")
        .replace("ManaCost:1", "ManaCost:2");
    let mut sc = scenario(&[gift, &two]);
    sc.cards(P0, Zone::Battlefield, &["Test Battery", "Test Resonance"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Grizzly", "Test Cub Pair", "Test Robot"],
    );
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Cub Pair"));
    s.cast("Test Grizzly").tap("Test Battery", C).pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Grizzly").is_some());
    assert_eq!(s.st.player(P0).restricted_mana[0].amount, 1);
    assert!(s.can_cast("Test Robot"));
}

// The first restricted unit can pay for the mana ability. The second
// pays for an artifact spell, leaving the plain unit for another spell.
#[test]
fn a_filter_uses_the_less_flexible_unit_first() {
    let supply = rock()
        .replace("Test Battery", "Test Bank")
        .replace("Produced$ C", "Produced$ C | Amount$ 2");
    let plain = "Name:Test Wire\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
    let artifact = ROBOT
        .replace("Test Robot", "Test Gear")
        .replace("ManaCost:1", "ManaCost:C");
    let bear = BEAR
        .replace("Test Grizzly", "Test Lost Cub")
        .replace("ManaCost:1", "ManaCost:C");
    let mut sc = scenario(&[&supply, plain, &artifact, &bear]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Bank", "Test Wire", "Test Sieve"],
    );
    sc.cards(P0, Zone::Hand, &["Test Gear", "Test Lost Cub"]);
    let mut s = Script::new(sc.build());
    s.tap("Test Wire", C)
        .tap("Test Bank", C)
        .tap("Test Sieve", U);
    let p = s.st.player(P0);
    assert_eq!(p.mana_pool.amounts[C.index()], 1);
    assert_eq!(p.restricted_mana[0].amount, 1);
    assert_eq!(p.mana_pool.amounts[U.index()], 1);
    s.cast("Test Gear").pay().pass_all();
    assert!(s.st.player(P0).restricted_mana.is_empty());
    assert!(s.can_cast("Test Lost Cub"));
    s.cast("Test Lost Cub").pay().pass_all();
    assert_eq!(s.st.player(P0).mana_pool.amounts[C.index()], 0);
}

// CR 106.6. The exclusion and a positive artifact spell restriction
// differ even when the source of the mana ability is an artifact.
#[test]
fn ordinary_artifact_spell_restriction_does_not_feed_a_filter() {
    let strict = rock()
        .replace("Test Battery", "Test Narrow")
        .replace("CantCastNonArtifactSpells", "Spell.Artifact");
    let mut sc = scenario(&[&strict]);
    sc.cards(P0, Zone::Battlefield, &["Test Narrow", "Test Sieve"]);
    sc.cards(P0, Zone::Hand, &["Test Robot", "Test Grizzly"]);
    let mut s = Script::new(sc.build());
    s.tap("Test Narrow", C);
    assert!(s.can_cast("Test Robot"));
    assert!(!s.can_cast("Test Grizzly"));
    assert!(!s.has(
        |s, o| matches!(o,OptionDesc::TapForMana{source,..} if s.name(*source)=="Test Sieve")
    ));
}

// CR 106.4 and 106.6. The mana is still restricted if its source
// disappears during the same phase.
#[test]
fn the_mana_outlasts_its_source() {
    let remove = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[remove]);
    let id = sc.card(P0, Zone::Battlefield, "Test Battery");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Robot", "Test Grizzly", "Test Crack"],
    );
    let mut s = Script::new(sc.build());
    s.tap("Test Battery", C)
        .cast("Test Crack")
        .target_object(id)
        .pass_all();
    assert!(!s.st.objects.contains_key(&id));
    assert!(!s.can_cast("Test Grizzly"));
    s.cast("Test Robot").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Robot").is_some());
}
