//! D-1401. See docs/rules-notes/d1401-graveyard-exile-count.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEAL:&str="Name:Test Granite Seal
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Sweep | TriggerDescription$ Text.
SVar:Sweep:DB$ ChangeZoneAll | ValidTgts$ Player | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | RememberChanged$ True | SubAbility$ Cats
SVar:Cats:DB$ Token | TokenScript$ g_1_1_test_cat | TokenOwner$ You | TokenAmount$ X | SubAbility$ Erase
SVar:X:Remembered$Valid Artifact,Land
SVar:Erase:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const SPELL:&str="Name:Test Granite Charm
ManaCost:0
Types:Sorcery
A:SP$ Charm | Choices$ Sweep,Draw,Heal | CharmNum$ 2
SVar:Sweep:DB$ ChangeZoneAll | ValidTgts$ Player | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | RememberChanged$ True | SubAbility$ Gain | SpellDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ X | Defined$ You | SubAbility$ Erase
SVar:X:Remembered$Amount
SVar:Erase:DB$ Cleanup | ClearRemembered$ True
SVar:Draw:DB$ Draw | NumCards$ 2 | SpellDescription$ Text.
SVar:Heal:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Choose two —\\n• Text.\\n• Text.\\n• Text.";
const VAULT: &str = "Name:Test Granite Vault\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const WARD: &str = "Name:Test Granite Ward\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Granite Cat\nManaCost:no cost\nColors:green\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
fn scene(empty: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEAL, SPELL, VAULT, WARD], &[("g_1_1_test_cat", CAT)]),
        1401,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Graveyard, "Island");
    sc.card(B, Exile, "Mountain");
    if !empty {
        sc.cards(
            B,
            Graveyard,
            &[
                "Test Granite Vault",
                "Test Granite Seal",
                "Forest",
                "Test Elf",
            ],
        );
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Granite Seal",
            "Test Granite Charm",
            "Test Granite Ward",
        ],
    );
    Script::new(sc.build())
}
#[test]
fn overlapping_predicates_count_each_matching_exile_once() {
    for empty in [false, true] {
        let mut s = scene(empty);
        let card = s.find(A, Hand, "Test Granite Seal").unwrap();
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("graveyard") && text.contains("artifact") && text.contains("land"),
            "{text}"
        );
        s.cast("Test Granite Seal").pass_all().target_player(B);
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pass_all();
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.st.object(id).is_token && g.st.object(id).controller == A)
                    .count(),
                if empty { 0 } else { 3 }
            );
            assert!(g.find(A, Graveyard, "Island").is_some());
            assert_eq!(g.find(B, Exile, "Test Elf").is_some(), !empty);
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn legal_empty_graveyard_still_draws_illegal_sole_target_stops_both_modes() {
    for (empty, illegal) in [(false, false), (true, false), (false, true)] {
        let mut s = scene(empty);
        s.cast("Test Granite Charm")
            .respond(engine_core::Response::Pick(vec![0, 1]))
            .target_player(B);
        if illegal {
            s.cast("Test Granite Ward").pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if empty || illegal { 40 } else { 44 });
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            if illegal { 1 } else { 4 }
        );
        assert_eq!(s.find(B, Graveyard, "Test Elf").is_some(), illegal);
    }
}
#[test]
fn unrelated_filters_and_missing_history_stay_blocked() {
    for bad in [
        SPELL.replace("RememberChanged$ True | ", ""),
        SPELL.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
