//! D-943. See docs/rules-notes/d943-exiled-permanents.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield as Field, Exile, Graveyard, Library};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const SAGE: &str = "Name:Test Amber Scholar\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ Dig | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Defined$ You | DigNum$ 4 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Carry | SpellDescription$ Text.\n\
 SVar:Carry:DB$ ChangeZoneAll | ChangeType$ Artifact.IsRemembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GOLEM: &str = "Name:Test Hearth Golem\nManaCost:2\nTypes:Artifact Creature Golem\nPT:1/2\nK:etbCounter:P1P1:2\nOracle:Text.";
const BELL: &str = "Name:Test Visitor Bell\nManaCost:5\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Sun Cloth\nManaCost:1 G\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";

fn setup(kind: &str) -> Scenario {
    let card = SAGE.replace("Artifact.IsRemembered", &format!("{kind}.IsRemembered"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&card, GOLEM, BELL, CLOTH], &[]),
        943,
    );
    sc.library(B, "Forest", 8);
    sc.turn(A, Step::PrecombatMain);
    let walker = sc.card(A, Field, "Test Amber Scholar");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    sc
}

#[test]
fn cr_400_7_608_2c_exact_exile_objects_enter_together_after_source_departure() {
    let mut sc = setup("Artifact");
    let old = sc.card(A, Exile, "Test Hearth Golem");
    sc.cards(
        A,
        Library,
        &[
            "Test Hearth Golem",
            "Forest",
            "Test Hearth Golem",
            "Test Visitor Bell",
            "Test Sun Cloth",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Field, "Test Amber Scholar").unwrap())).join(" ");
    assert!(
        text.contains("put all artifact cards from among them onto the battlefield"),
        "{text}"
    );
    let life = s.st.player(A).life;
    s.activate("Test Amber Scholar");
    assert!(s.find(A, Graveyard, "Test Amber Scholar").is_some());
    s.pass_all();
    assert_eq!(s.find(A, Exile, "Test Hearth Golem"), Some(old));
    assert!(s.find(A, Library, "Test Hearth Golem").is_some());
    assert!(s.find(A, Exile, "Test Sun Cloth").is_some());
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(s.find(A, Field, "Test Visitor Bell").is_some());
    let golem = s.find(A, Field, "Test Hearth Golem").unwrap();
    assert_eq!(s.st.object(golem).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, life + 2);
}

#[test]
fn cr_110_2a_all_eligible_lands_enter_from_a_short_library_without_land_plays() {
    let mut sc = setup("Land");
    sc.cards(A, Library, &["Forest", "Plains", "Test Visitor Bell"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Amber Scholar").pass_all();
    assert!(s.find(A, Field, "Forest").is_some());
    assert!(s.find(A, Field, "Plains").is_some());
    assert!(s.find(A, Exile, "Test Visitor Bell").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::LandPlayed { .. })), 0);
}

#[test]
fn cr_303_4f_g_aura_attaches_on_entry_or_stays_in_exile() {
    for has_hosts in [true, false] {
        let mut sc = setup("Enchantment");
        let hosts = if has_hosts {
            sc.cards(B, Field, &["Test Hearth Golem"; 2])
        } else {
            Vec::new()
        };
        sc.card(A, Library, "Test Sun Cloth");
        let mut s = Script::new(sc.build());
        s.activate("Test Amber Scholar").pass_all();
        if has_hosts {
            assert_eq!(s.kind(), ChoiceKind::AuraHost);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pick(
                    "the second Golem",
                    |_, o| matches!(o,OptionDesc::Card{card} if *card==hosts[1]),
                );
                let aura = g.find(A, Field, "Test Sun Cloth").unwrap();
                assert_eq!(g.st.object(aura).attached_to, Some(hosts[1]));
            }
        } else {
            assert!(s.find(A, Exile, "Test Sun Cloth").is_some());
        }
    }
}

#[test]
fn ambiguous_links_extra_constraints_and_nonpermanent_types_stay_blocked() {
    for card in [
        SAGE.replace("Artifact.IsRemembered", "Instant.IsRemembered"),
        SAGE.replace("Artifact.IsRemembered", "Artifact"),
        SAGE.replace("Artifact.IsRemembered", "Artifact.IsRemembered+White"),
        SAGE.replace("RememberChanged$ True | ", ""),
        SAGE.replace("Origin$ Exile", "Origin$ Graveyard"),
        SAGE.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
        SAGE.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
