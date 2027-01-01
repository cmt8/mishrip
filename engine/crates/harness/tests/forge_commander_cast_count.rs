//! D-1022. Read the existing command-zone tax history for all partners.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIRST: &str = "Name:Test First Sailor\nManaCost:0\nTypes:Legendary Creature Human\nPT:1/1\nK:Partner\nK:Flash\nOracle:Partner\\nFlash";
const LAST: &str = "Name:Test Last Sailor\nManaCost:0\nTypes:Legendary Creature Human\nPT:1/1\nK:Partner\nK:Flash\nOracle:Partner\\nFlash";
const COUNTER: &str = "Name:Test Storm Wall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WISH: &str = "Name:Test Safe Harbor\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DELAY:&str="Name:Test Tidal Promise
ManaCost:1
Types:Creature Bird
PT:1/1
A:AB$ DelayedTrigger | Cost$ Sac<1/CARDNAME> | Mode$ SpellCast | ThisTurn$ True | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Again | SpellDescription$ Text.
SVar:Again:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ Total | MayChooseTarget$ True
SVar:Total:Count$TotalCommanderCastFromCommandZone
Oracle:When you cast your next instant or sorcery spell this turn, copy it once for each time you cast a commander from the command zone. You may choose new targets.";
const ECHO: &str = "Name:Test Sea Foam
ManaCost:0
Types:Creature Elemental
PT:1/1
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Repeat | TriggerDescription$ Text.
SVar:Repeat:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ N
SVar:N:Count$TotalCommanderCastFromCommandZone
Oracle:Text.";
const FLAG: &str = "Name:Test Sail Banner
ManaCost:1
Types:Enchantment
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ X | AddToughness$ X | Description$ Text.
SVar:X:Count$TotalCommanderCastFromCommandZone
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIRST, LAST, COUNTER, WISH, DELAY, ECHO, FLAG], &[]),
        1022,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Tidal Promise");
    sc.card(A, Hand, "Test Safe Harbor");
    sc
}
fn copies(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedOnStack { .. }))
}

#[test]
fn each_command_cast_counts_including_a_countered_one_and_recasts_pay_separate_tax() {
    let mut sc = scene();
    sc.commander(A, Command, "Test First Sailor");
    sc.commander(A, Command, "Test Last Sailor");
    sc.cards(A, Battlefield, &["Forest", "Forest", "Test Sail Banner"]);
    sc.card(A, Hand, "Test Storm Wall");
    let mut s = Script::new(sc.build());
    let bird = s.find(A, Battlefield, "Test Tidal Promise").unwrap();
    let words = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        words.contains("for each time") && words.contains("command zone"),
        "{words}"
    );
    assert_eq!(chars(&s.st, bird).power, Some(1));
    s.cast("Test First Sailor")
        .cast("Test Storm Wall")
        .target("Test First Sailor")
        .pass_all();
    s.pick("return to command", |_, o| *o == OptionDesc::Accept);
    assert_eq!(chars(&s.st, bird).power, Some(2));
    s.cast("Test First Sailor").pay().pass_all();
    assert_eq!(chars(&s.st, bird).power, Some(3));
    s.cast("Test Last Sailor").pass_all();
    assert_eq!(chars(&s.st, bird).power, Some(4));
    s.activate("Test Tidal Promise")
        .pay()
        .pass_all()
        .cast("Test Safe Harbor")
        .pass_all();
    assert_eq!(copies(&s), 3);
    assert_eq!(s.st.stack.len(), 4);
    for _ in 0..4 {
        s.pass_all();
    }
    assert_eq!(s.st.player(A).life, 48);
}

#[test]
fn an_own_flash_commander_in_response_changes_the_delayed_copy_count() {
    let mut sc = scene();
    sc.commander(A, Command, "Test Last Sailor");
    let mut s = Script::new(sc.build());
    s.activate("Test Tidal Promise")
        .pay()
        .pass_all()
        .cast("Test Safe Harbor");
    assert!(s.st.delayed.is_empty());
    s.cast("Test Last Sailor").pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(copies(g), 1);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn zero_eligible_casts_still_consume_the_next_spell_trigger() {
    let mut sc = scene();
    sc.commander(A, Hand, "Test First Sailor");
    sc.commander(B, Command, "Test Last Sailor");
    let mut s = Script::new(sc.build());
    s.cast("Test First Sailor")
        .pass_all()
        .pass()
        .cast("Test Last Sailor")
        .pass_all();
    s.activate("Test Tidal Promise")
        .pay()
        .pass_all()
        .cast("Test Safe Harbor")
        .pass_all()
        .pass_all();
    assert_eq!(copies(&s), 0);
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn a_self_copy_of_a_permanent_spell_resolves_once_as_a_token_and_does_not_trigger_again() {
    let mut sc = scene();
    sc.commander(A, Command, "Test First Sailor");
    sc.card(A, Hand, "Test Sea Foam");
    let mut s = Script::new(sc.build());
    s.cast("Test First Sailor")
        .pass_all()
        .cast("Test Sea Foam")
        .pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Sea Foam")
            .count(),
        2
    );
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        1
    );
}
#[test]
fn a_commanders_own_entry_counts_its_cast_and_the_tokens_have_both_types() {
    let patrol="Name:Test Patrol
ManaCost:0
Types:Legendary Creature Scout
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ March | TriggerDescription$ Text.
SVar:March:DB$ Token | TokenScript$ test_band_soldier | TokenOwner$ You | TokenAmount$ N
SVar:N:Count$TotalCommanderCastFromCommandZone
Oracle:Text.";
    let band = "Name:Test Guard\nManaCost:no cost\nColors:white\nTypes:Creature Human Soldier\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[patrol], &[("test_band_soldier", band)]),
        1022,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.commander(A, Command, "Test Patrol");
    let mut s = Script::new(sc.build());
    s.cast("Test Patrol").pass_all().pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
    let guard = chars(&s.st, s.find(A, Battlefield, "Test Guard").unwrap());
    assert!(guard.has_subtype("Human") && guard.has_subtype("Soldier"));
}
#[test]
fn a_self_copy_can_change_a_target_only_when_permitted() {
    for allow in [false, true] {
        let choice = if allow {
            " | MayChooseTarget$ True"
        } else {
            ""
        };
        let oracle = if allow {
            "You may choose new targets for each copy."
        } else {
            "Text."
        };
        let spell = format!(
            "Name:Test Oath
ManaCost:0
Types:Instant
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ N{choice}
SVar:N:Count$TotalCommanderCastFromCommandZone
A:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:{oracle}"
        );
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[FIRST, &spell], &[]),
            1022,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.commander(A, Command, "Test First Sailor");
        sc.card(A, Hand, "Test Oath");
        let mut s = Script::new(sc.build());
        s.cast("Test First Sailor")
            .pass_all()
            .cast("Test Oath")
            .target_player(A)
            .pass_all();
        if allow {
            s.target_player(B);
        }
        s.pass_all().pass_all();
        assert_eq!(copies(&s), 1);
        assert_eq!(s.st.player(B).life, if allow { 41 } else { 40 });
        assert_eq!(s.st.player(A).life, if allow { 41 } else { 42 });
    }
}
#[test]
fn reject_unrelated_counts_and_non_cast_copy_sources() {
    for bad in [
        DELAY.replace(
            "Count$TotalCommanderCastFromCommandZone",
            "Count$CardsInYourHand",
        ),
        ECHO.replace(
            "Count$TotalCommanderCastFromCommandZone",
            "Count$CommanderCastFromCommandZone",
        ),
        ECHO.replace(
            "SpellCast | ValidCard$ Card.Self",
            "ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1365. The copy and original reveal independently on resolution.
#[test]
fn an_untargeted_copy_and_the_original_each_offer_a_different_match() {
    let search="Name:Test Harbor Call
ManaCost:0
Types:Sorcery
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ N
SVar:N:Count$TotalCommanderCastFromCommandZone
A:SP$ DigUntil | Valid$ Land | FoundDestination$ Battlefield | OptionalFoundMove$ True | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True | SpellDescription$ Text.
Oracle:When you cast this spell, copy it for each prior commander cast from the command zone. Reveal until you find a land. You may put it onto the battlefield. Put the rest on the bottom in random order.";
    assert!(
        !forge_test_blockers(&search.replace("Amount$ N", "Amount$ N | MayChooseTarget$ True"))
            .is_empty()
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIRST, search], &[]),
        1365,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.commander(A, Command, "Test First Sailor");
    sc.library(B, "Forest", 4);
    sc.cards(A, Library, &["Forest", "Island", "Plains"]);
    sc.card(A, Hand, "Test Harbor Call");
    let mut s = Script::new(sc.build());
    s.cast("Test First Sailor")
        .pass_all()
        .cast("Test Harbor Call")
        .pass_all();
    assert_eq!(copies(&s), 1);
    for (land, take) in [("Plains", false), ("Island", true)] {
        s.pass_all();
        assert!(matches!(s.options(), [OptionDesc::Card{card}] if s.name(*card)==land));
        s.respond(engine_core::Response::Pick(if take {
            vec![0]
        } else {
            vec![]
        }));
    }
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert_eq!(s.name(s.st.zones.list(Library, A)[0]), "Plains");
}
