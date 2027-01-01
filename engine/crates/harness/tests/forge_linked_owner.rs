//! D-579. See docs/rules-notes/d579-linked-owner.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mist Prison";
const PRISON: &str = "Name:Test Mist Prison\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | TriggerDescription$ Text.\n\
SVar:Hide:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Permanent.nonLand+!token+YouDontCtrl+cmcLE4 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_specter | TokenOwner$ RememberedOwner | ConditionDefined$ Remembered | ConditionPresent$ Card.ExiledWithSource | TokenPower$ N | TokenToughness$ N | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Remembered$CardManaCost\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_specter",
    "Name:Test Mist Splinter\nManaCost:no cost\nTypes:Creature Specter\nColors:blue\nPT:*/*\nOracle:",
)];
const MIRROR: &str = "Name:Test Mist Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const RUNE: &str = "Name:Test Mist Rune\nManaCost:2\nTypes:Artifact\nOracle:";
const WING: &str = "Name:Test Mist Wing\nManaCost:2 G\nTypes:Creature Elf\nPT:1/3\nOracle:";
const TOWER: &str = "Name:Test Mist Tower\nManaCost:5\nTypes:Artifact\nOracle:";
const DROP: &str = "Name:Test Mist Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PRISON, MIRROR, RUNE, WING, TOWER, DROP], &TOKENS),
        579,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Mist Fall"]);
    sc.cards(A, Battlefield, &["Test Mist Mirror", "Test Mist Wing"]);
    sc.cards(B, Battlefield, &["Test Mist Tower", "Island"]);
    sc
}
fn tokens(s: &Script) -> Vec<(PlayerId, i32, i32)> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .map(|id| {
            let c = chars(&s.st, id);
            (c.controller, c.power.unwrap(), c.toughness.unwrap())
        })
        .collect()
}
#[test]
fn cr_607_2a_target_is_optional_and_cannot_be_a_land_own_permanent_or_too_large() {
    for choose in [false, true] {
        let mut sc = scene();
        let rune = sc.card(B, Battlefield, "Test Mist Rune");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        let source = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("up to one target")
                && words.contains("exiled card's owner")
                && words.contains("mana value of the exiled card"),
            "{words}"
        );
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(rune)
            }]
        );
        if choose {
            s.target_object(rune);
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        s.pass_all()
            .cast("Test Mist Fall")
            .target_object(source)
            .pay()
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.exile.len(), usize::from(choose));
            assert_eq!(tokens(g), if choose { vec![(B, 2, 2)] } else { Vec::new() });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_113_7a_removing_the_source_first_exiles_without_making_a_token() {
    let mut sc = scene();
    let rune = sc.card(B, Battlefield, "Test Mist Rune");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass_all()
        .target_object(rune)
        .cast("Test Mist Fall")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, "Test Mist Rune").is_some());
    assert!(tokens(&s).is_empty());
}
#[test]
fn cr_607_3_copied_trigger_sums_all_values_once_per_owner() {
    for second in [B, C] {
        let mut sc = scene();
        let rune = sc.card(B, Battlefield, "Test Mist Rune");
        let wing = sc.card(second, Battlefield, "Test Mist Wing");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all().target_object(rune);
        let trigger = s.st.stack.last().unwrap().id;
        s.activate("Test Mist Mirror")
            .target_object(trigger)
            .pay()
            .pass_all()
            .target_object(wing)
            .pass_all()
            .pass_all()
            .cast("Test Mist Fall")
            .target(NAME)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        let mut expected = vec![(B, 5, 5)];
        if second == C {
            expected.push((C, 5, 5));
        }
        assert_eq!(tokens(&s), expected);
    }
}
#[test]
fn changed_links_and_unrelated_recipients_stay_blocked() {
    let token = TOKENS.map(|(k, v)| (k.to_owned(), v.to_owned()));
    for bad in [
        PRISON.replace("RememberChanged$ True", "RememberChanged$ False"),
        PRISON.replace("Card.ExiledWithSource", "Card.Self"),
        PRISON.replace("RememberedOwner", "Opponent"),
        PRISON.replace("CardManaCost", "CardPower"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &token, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
