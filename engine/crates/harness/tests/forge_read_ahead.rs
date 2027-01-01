//! D-1550. Invented Read ahead Sagas.
//! See docs/rules-notes/d1550-read-ahead.md and 715-sagas.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGA: &str = "Name:Test Skipping Stones\nManaCost:0\nTypes:Enchantment Saga\n\
    K:Read ahead\nK:Chapter:4:One,Two,Three,Four\n\
    SVar:One:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
    SVar:Two:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
    SVar:Three:DB$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\n\
    SVar:Four:DB$ GainLife | LifeAmount$ 8 | SpellDescription$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Add Pages\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ LORE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Another Edition\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ample Ink\nManaCost:1\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn scene(saga: &str, double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[saga, MORE, COPY, DOUBLE], &[]),
        1550,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    if double {
        sc.card(A, Battlefield, "Test Ample Ink");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Skipping Stones",
            "Test Add Pages",
            "Test Another Edition",
        ],
    );
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, "Test Skipping Stones").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Read ahead") && !text.contains("enters with a lore counter on it"),
        "{text}"
    );
    s.cast("Test Skipping Stones").pass_all();
    s
}
fn choose(s: &mut Script, n: u8) {
    assert!(
        matches!(s.kind(), ChoiceKind::AsEnters { .. }),
        "{:?}",
        s.decision()
    );
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(
        s.options(),
        [1, 2, 3, 4].map(|value| OptionDesc::ChosenNumber { value })
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![4])).is_err());
    assert_eq!(s.st.state_hash(), before);
    s.pick("chapter", |_, o| {
        *o == OptionDesc::ChosenNumber { value: n.into() }
    });
}

#[test]
fn each_starting_number_triggers_one_chapter_then_checks_for_sacrifice() {
    let redundant = SAGA.replace("K:Read ahead", "K:Read ahead\nK:Read ahead");
    for n in 1..=4 {
        let mut s = scene(if n == 2 { &redundant } else { SAGA }, false);
        choose(&mut s, n);
        let source = s.find(A, Battlefield, "Test Skipping Stones").unwrap();
        assert_eq!(
            s.st.object(source).counters_of(CounterKind::LORE),
            u32::from(n)
        );
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + (1 << (n - 1)));
        assert_eq!(
            s.find(A, Graveyard, "Test Skipping Stones").is_some(),
            n == 4
        );
    }
}

#[test]
fn replacement_can_change_the_chapter_or_skip_every_chapter() {
    for n in 1..=3 {
        let mut s = scene(SAGA, true);
        choose(&mut s, n);
        assert_eq!(s.st.stack.len(), usize::from(n < 3));
        if n < 3 {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, [42, 48, 40][usize::from(n - 1)]);
        assert_eq!(
            s.find(A, Graveyard, "Test Skipping Stones").is_some(),
            n >= 2
        );
    }
}

#[test]
fn only_the_entry_turn_requires_an_exact_lore_total() {
    for later in [false, true] {
        let mut s = scene(SAGA, false);
        choose(&mut s, 1);
        s.pass_all();
        if later {
            for _ in 0..32 {
                if s.st.turn.active == B {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.turn.active, B);
            s.pass();
        }
        s.cast("Test Add Pages")
            .target("Test Skipping Stones")
            .pass_all();
        if later {
            if s.kind() == ChoiceKind::OrderTriggers {
                s.respond(Response::Order(vec![1, 0]));
            }
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if later { 47 } else { 45 });
    }
}
#[test]
fn a_token_copy_gets_a_fresh_choice() {
    let mut s = scene(SAGA, false);
    choose(&mut s, 1);
    s.pass_all()
        .cast("Test Another Edition")
        .target("Test Skipping Stones")
        .pass_all();
    choose(&mut s, 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
    let token =
        s.st.zones
            .battlefield
            .iter()
            .find(|id| s.st.object(**id).is_token)
            .unwrap();
    assert_eq!(s.st.object(*token).counters_of(CounterKind::LORE), 3);
}
#[test]
fn require_exact_keyword_and_a_saga_with_numbered_chapters() {
    for bad in [
        SAGA.replace("K:Read ahead", "K:Read ahead:2"),
        SAGA.replace("Chapter:4", "Chapter:5"),
        SAGA.replace("Types:Enchantment Saga", "Types:Enchantment"),
        "Name:Test Empty Saga\nManaCost:1\nTypes:Enchantment Saga\nK:Read ahead\nOracle:Text."
            .into(),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2560. Printed and granted read ahead use the same choice.
const GUIDE: &str = "Name:Test Archivist\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
    S:Mode$ Continuous | Affected$ Saga.YouCtrl | AddKeyword$ Read ahead | Description$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Retire\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn grant_scene(printed: bool, guides: &[PlayerId], double: bool) -> Script {
    let saga = if printed {
        SAGA.to_owned()
    } else {
        SAGA.replace("K:Read ahead\n", "")
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&saga, MORE, COPY, DOUBLE, GUIDE, LEAVE], &[]),
        2560,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    if double {
        sc.card(A, Battlefield, "Test Ample Ink");
    }
    for &player in guides {
        let id = sc.card(player, Battlefield, "Test Archivist");
        assert_eq!(
            rules_text(sc.st.card_def(id)).join(" "),
            "Sagas you control have read ahead."
        );
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Skipping Stones",
            "Test Add Pages",
            "Test Another Edition",
            "Test Retire",
            "Test Archivist",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Skipping Stones").pass_all();
    s
}

#[test]
fn grants_choose_once_and_preserve_other_counter_replacements() {
    for (printed, double) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut s = grant_scene(printed, &[A, A], double);
        choose(&mut s, if double { 1 } else { 2 });
        let saga = s.find(A, Battlefield, "Test Skipping Stones").unwrap();
        assert_eq!(s.st.object(saga).counters_of(CounterKind::LORE), 2);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
    let mut s = grant_scene(false, &[B], false);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn the_grant_is_live_on_later_lore_placements_and_a_fresh_copy() {
    for starts_in_play in [true, false] {
        let mut s = grant_scene(false, if starts_in_play { &[A] } else { &[] }, false);
        if starts_in_play {
            choose(&mut s, 1);
        }
        s.pass_all();
        if starts_in_play {
            s.cast("Test Retire").target("Test Archivist").pass_all();
        } else {
            s.cast("Test Archivist").pass_all();
        }
        s.cast("Test Add Pages")
            .target("Test Skipping Stones")
            .pass_all();
        if starts_in_play {
            if s.kind() == ChoiceKind::OrderTriggers {
                s.respond(Response::Order(vec![1, 0]));
            }
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if starts_in_play { 47 } else { 45 });
        s.cast("Test Another Edition")
            .target("Test Skipping Stones")
            .pass_all();
        if !starts_in_play {
            choose(&mut s, 3);
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if starts_in_play { 48 } else { 49 });
    }
}

#[test]
fn an_unhandled_scope_or_condition_on_read_ahead_stays_blocked() {
    for changed in [
        GUIDE.replace("Saga.YouCtrl", "Saga.OppCtrl"),
        GUIDE.replace("Saga.YouCtrl", "Enchantment.YouCtrl"),
        GUIDE.replace("AddKeyword$", "Condition$ Metalcraft | AddKeyword$"),
        GUIDE.replace("Read ahead", "Read ahead:2"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}

#[test]
fn a_grant_arriving_in_the_same_batch_only_affects_chapter_detection() {
    let grant = GUIDE.replace("Types:Creature Human\nPT:1/2", "Types:Enchantment");
    let saga = SAGA.replace("K:Read ahead\n", "");
    let rise = "Name:Test Shelving\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Enchantment.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    for first in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&saga, &grant, DOUBLE, rise], &[]),
            2560,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        sc.card(A, Battlefield, "Test Ample Ink");
        sc.card(A, Hand, "Test Shelving");
        let mut pair = ["Test Skipping Stones", "Test Archivist"];
        if first {
            pair.reverse();
        }
        sc.cards(A, Graveyard, &pair);
        let mut s = Script::new(sc.build());
        s.cast("Test Shelving").pass_all();
        let saga = s
            .find(A, Battlefield, "Test Skipping Stones")
            .expect("no chapter choice");
        assert_eq!(s.st.object(saga).counters_of(CounterKind::LORE), 2);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
}
