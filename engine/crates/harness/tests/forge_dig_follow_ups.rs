//! D-1060. Temporary memory, post-reveal untapping and independent tokens.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DAWN: &str = "Name:Test River Dawn\nManaCost:X G\nTypes:Sorcery\n\
A:SP$ Dig | DigNum$ X | Reveal$ True | ChangeNum$ All | ChangeValid$ Land | DestinationZone$ Battlefield | Tapped$ True | RememberChanged$ True | RestRandomOrder$ True | SubAbility$ Open | SpellDescription$ Text.\n\
SVar:Open:DB$ Untap | Defined$ Remembered | ConditionPresent$ Instant.YouOwn,Sorcery.YouOwn | ConditionZone$ Graveyard | ConditionCompare$ GE2\n\
SVar:X:Count$xPaid\nOracle:Reveal the top X cards of your library. Put all lands among them onto the battlefield tapped and the rest on the bottom in a random order. If two or more instant or sorcery cards are in your graveyard, untap those lands.";
const GIFT: &str = "Name:Test Amber Light\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.\n\
SVar:Permit:DB$ Effect | StaticAbilities$ Play | Duration$ UntilTheEndOfYourNextTurn | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Coins\n\
SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\n\
SVar:Coins:DB$ Token | TokenAmount$ 2 | TokenScript$ c_a_treasure_sac | SpellDescription$ Text.\n\
Oracle:Exile the top two cards of your library. Until the end of your next turn, you may play those cards. Create two Treasure tokens.";
const NOTE: &str = "Name:Test Snow Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TOKEN: (&str, &str) = (
    "c_a_treasure_sac",
    "Name:Test Amber\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
);
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DAWN, GIFT, NOTE], &[TOKEN]),
        1060,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(B, "Plains", 14);
    sc
}
#[test]
fn count_only_our_graveyard_and_untap_only_the_lands_that_entered() {
    for enough in [false, true] {
        let mut sc = board();
        sc.cards(A, Battlefield, &["Forest"; 5]);
        let old = sc.card(A, Battlefield, "Mountain");
        sc.tapped(old);
        sc.card(A, Graveyard, "Test Snow Note");
        sc.card(B, Graveyard, "Test River Dawn");
        if enough {
            sc.card(A, Graveyard, "Test Amber Light");
        }
        sc.card(A, Hand, "Test River Dawn");
        sc.library(A, "Forest", 5);
        let shown = sc.cards(
            A,
            Library,
            &["Island", "Test Snow Note", "Swamp", "Test Amber Light"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test River Dawn").x(4).pay().pass_all();
        for land in ["Island", "Swamp"] {
            let id = s.find(A, Battlefield, land).unwrap();
            assert_eq!(s.st.object(id).tapped, !enough);
        }
        assert!(s.st.object(old).tapped);
        let deck = s.st.zones.list(Library, A);
        assert_eq!(deck.len(), 7);
        assert!(deck[..2].contains(&shown[1]) && deck[..2].contains(&shown[3]));
    }
}
#[test]
fn the_permission_survives_cleanup_and_token_creation_even_if_the_library_is_short() {
    for n in 0..=2 {
        let mut sc = board();
        let unrelated = sc.card(A, Exile, "Test Snow Note");
        sc.library(A, "Test Snow Note", n);
        let spell = sc.card(A, Hand, "Test Amber Light");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
        assert!(
            words.contains("next turn") && words.contains("create"),
            "{words}"
        );
        s.cast("Test Amber Light").pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(s.st.zones.battlefield.len(), 2);
        assert!(
            s.st.zones
                .battlefield
                .iter()
                .all(|id| s.name(*id) == "Test Amber")
        );
        assert_eq!(s.st.zones.exile.len(), n + 1);
        for &card in &s.st.zones.exile {
            assert_eq!(
                s.has(|_, o| *o == OptionDesc::CastSpell { card }),
                card != unrelated
            );
        }
        if n > 0 {
            let card = *s.st.zones.exile.last().unwrap();
            s.pick("cast", |_, o| *o == OptionDesc::CastSpell { card });
            assert_eq!(s.st.zones.exile.len(), n);
        }
    }
}
#[test]
fn reject_reading_the_old_list_after_cleanup_or_adding_a_later_link() {
    for bad in [
        DAWN.replace("GE2", "GE2 | SubAbility$ Open"),
        DAWN.replace("RememberChanged$ True", "RememberChanged$ False"),
        GIFT.replace("TokenAmount$ 2", "TokenAmount$ Remembered$Amount"),
        GIFT.replace(
            "TokenAmount$ 2",
            "TokenAmount$ 2 | TokenOwner$ RememberedController",
        ),
        GIFT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
