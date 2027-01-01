//! D-1695. See docs/rules-notes/d1695-give-permanent.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::controller_of, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const SEND: &str = "Name:Test Pass Along\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Pump | ValidTgts$ Opponent | SubAbility$ HandOff | SpellDescription$ Text.\n\
    SVar:HandOff:DB$ GainControl | ValidTgts$ Permanent.YouCtrl | NewController$ ParentTarget\nOracle:Give target permanent you control to target opponent.";
const REDIRECT: &str = "Name:Test Change Allegiance\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Opponent | SubAbility$ HandOff | SpellDescription$ Text.\n\
    SVar:HandOff:DB$ GainControl | ValidTgts$ Creature | NewController$ ParentTarget\nOracle:Text.";
const FOX: &str = "Name:Test Carrier Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\n\
    A:AB$ Pump | Cost$ T | ValidTgts$ Player | SubAbility$ HandOff | SpellDescription$ Text.\n\
    SVar:HandOff:DB$ GainControl | ValidTgts$ Creature.YouCtrl,Land.YouCtrl | Defined$ Targeted | NewController$ ParentTarget\nOracle:Give target creature or land you control to target player.";
const MASK: &str = "Name:Test Quiet Fog\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
    S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Shatterpaw\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

const SEND_DRAW: &str = "Name:Test Harbor Trader\nManaCost:2\nTypes:Creature Elf\nPT:2/2\n\
A:AB$ Pump | Cost$ T | ValidTgts$ Opponent | SubAbility$ Grant | SpellDescription$ Text.\n\
SVar:Grant:DB$ GainControl | NewController$ ParentTarget | ValidTgts$ Permanent.Other+YouCtrl | RememberControlled$ True | SubAbility$ Reward\n\
SVar:Reward:DB$ Draw | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Target opponent takes another target permanent you control. If they do, draw a card.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SEND, REDIRECT, FOX, MASK, DESTROY, SEND_DRAW], &[]),
        1695,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_601_2c_separate_recipient_and_permanent_restrictions() {
    let mut sc = scene();
    let gift = sc.card(A, Battlefield, "Test Quiet Fog");
    sc.card(B, Battlefield, "Forest");
    let spell = sc.card(A, Hand, "Test Pass Along");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("gains control of target") && text.contains("you control"),
        "{text}"
    );
    s.cast("Test Pass Along");
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(B);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(gift)
        }]
    );
    s.target_object(gift).pay();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(controller_of(&game.st, gift), B);
        assert_eq!(game.st.object(gift).owner, A);
        while game.st.turn.active == A {
            game.pass_all();
        }
        assert_eq!(controller_of(&game.st, gift), B);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_608_2b_an_illegal_recipient_or_permanent_prevents_the_control_change() {
    for (mask, redirect) in [(true, false), (false, true), (true, true)] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Carrier Fox");
        sc.card(A, Hand, "Test Pass Along");
        sc.cards(B, Hand, &["Test Quiet Fog", "Test Change Allegiance"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Pass Along")
            .target_player(B)
            .target_object(fox)
            .pay()
            .pass();
        if redirect {
            s.cast("Test Change Allegiance")
                .target_player(C)
                .target_object(fox)
                .pay()
                .pass_all();
        }
        if mask {
            while s.who() != B {
                s.pass();
            }
            s.cast("Test Quiet Fog").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(controller_of(&s.st, fox), if redirect { C } else { A });
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(mask && redirect)
        );
    }
}

#[test]
fn cr_113_7a_ability_can_target_its_controller_and_outlives_its_source() {
    let mut sc = scene();
    let carrier = sc.card(A, Battlefield, "Test Carrier Fox");
    let land = sc.card(A, Battlefield, "Forest");
    let excluded = sc.card(A, Battlefield, "Test Quiet Fog");
    sc.card(A, Hand, "Test Shatterpaw");
    let mut s = Script::new(sc.build());
    s.activate("Test Carrier Fox");
    assert!(s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(C);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(excluded)
        }));
    s.target_object(land).pay();
    assert!(s.st.object(carrier).tapped);
    s.cast("Test Shatterpaw")
        .target_object(carrier)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(controller_of(&s.st, land), C);
    assert!(!s.st.still_there(carrier));
}

#[test]
fn reject_mismatched_reference_duration_and_extra_instructions() {
    for bad in [
        SEND.replace("Permanent.YouCtrl", "Opponent"),
        SEND.replace("Permanent.YouCtrl", "Permanent.YouCtrl | TargetMax$ 2"),
        SEND.replace("ParentTarget", "ParentTarget | LoseControl$ EOT"),
        SEND.replace("ParentTarget", "ParentTarget | Untap$ True"),
        SEND.replace("ParentTarget", "ParentTarget | Defined$ Self"),
        SEND.replace("Opponent", "Opponent | NumAtt$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2160. "If they do" is checked during this resolution.
#[test]
fn cr_118_12_draw_for_a_legal_transfer_even_if_the_ability_source_leaves() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Harbor Trader");
    let fox = sc.card(A, Battlefield, "Test Carrier Fox");
    sc.card(B, Battlefield, "Mountain");
    sc.card(B, Hand, "Test Shatterpaw");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(words.contains("If they do, draw a card"), "{words}");
    s.activate("Test Harbor Trader").target_player(B);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(fox)
        }]
    );
    s.target_object(fox)
        .pay()
        .pass()
        .cast("Test Shatterpaw")
        .target_object(source)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(controller_of(&game.st, fox), B);
        assert_eq!(game.st.zones.list(Hand, A).len(), 1);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}

#[test]
fn cr_608_2b_no_draw_when_the_other_player_or_permanent_is_illegal() {
    for mask in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Harbor Trader");
        let fox = sc.card(A, Battlefield, "Test Carrier Fox");
        sc.cards(B, Hand, &["Test Quiet Fog", "Test Change Allegiance"]);
        let mut s = Script::new(sc.build());
        s.activate("Test Harbor Trader")
            .target_player(B)
            .target_object(fox)
            .pay()
            .pass();
        if mask {
            s.cast("Test Quiet Fog");
        } else {
            s.cast("Test Change Allegiance")
                .target_player(C)
                .target_object(fox);
        }
        s.pay().pass_all().pass_all();
        assert_eq!(controller_of(&s.st, fox), if mask { A } else { C });
        assert!(s.st.zones.list(Hand, A).is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}

#[test]
fn require_the_control_condition_and_cleanup() {
    for bad in [
        SEND_DRAW.replace("RememberControlled$ True", "RememberControlled$ False"),
        SEND_DRAW.replace("ConditionDefined$ Remembered", "ConditionDefined$ Targeted"),
        SEND_DRAW.replace("ClearRemembered$ True", "ClearImprinted$ True"),
        SEND_DRAW.replace("ConditionPresent$ Card", "ConditionPresent$ Artifact"),
        SEND_DRAW.replace("DB$ Draw", "DB$ Mill"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
