//! D-782. A grant can end while the delayed action is still pending.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bright Double";
const SPELL: &str = "Name:Test Bright Double\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl,Artifact.YouCtrl | AddTypes$ Artifact | PumpKeywords$ Haste | AtEOT$ Sacrifice | SpellDescription$ Text.\n\
Oracle:Make an artifact token copy of your creature or artifact. It gains haste until end of turn. Sacrifice it at the beginning of the next end step.";
const FOX: &str = "Name:Test Snow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const COPY: &str = "Name:Test Still Image\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn ids(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&i| s.st.object(i).is_token)
        .collect()
}
fn advance(s: &mut Script, step: Step) {
    for _ in 0..60 {
        if s.st.turn.active == B && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(Vec::new()));
            }
            other => panic!("unexpected decision {other:?}"),
        }
    }
    panic!("did not reach {step:?}");
}
#[test]
fn haste_wears_off_before_the_next_end_step_even_when_the_script_omits_duration() {
    for indicated in [false, true] {
        let spell = if indicated {
            SPELL
                .replace(
                    "PumpKeywords$ Haste",
                    "PumpKeywords$ Haste | PumpDuration$ EOT",
                )
                .replace("It gains haste until end of turn.", "Text.")
        } else {
            SPELL.to_owned()
        };
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&spell, FOX, COPY], &[]),
            782,
        );
        sc.turn(A, Step::End);
        for player in [A, B] {
            sc.library(player, "Forest", 8);
        }
        sc.card(A, Battlefield, "Test Snow Fox");
        sc.cards(A, Hand, &[NAME, "Test Still Image"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("That token gains haste until end of turn")
                && text.contains("next end step"),
            "{text}"
        );
        s.cast(NAME).target("Test Snow Fox").pass_all();
        let first = ids(&s)[0];
        assert!(chars(&s.st, first).has(Keyword::Haste));
        assert_eq!(s.st.delayed.len(), 1);
        s.cast("Test Still Image").target_object(first).pass_all();
        let other = ids(&s).into_iter().find(|&i| i != first).unwrap();
        assert!(chars(&s.st, other).is(CardType::Artifact));
        assert!(!chars(&s.st, other).has(Keyword::Haste));
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        advance(&mut s, Step::Upkeep);
        assert!(!chars(&s.st, first).has(Keyword::Haste));
        assert_eq!(s.st.delayed.len(), 1);
        advance(&mut s, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(ids(&s), [other]);
    }
}
#[test]
fn reject_unknown_durations_and_a_duration_without_a_grant() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("AtEOT$ Sacrifice", "PumpDuration$ UntilYourNextTurn"),
        SPELL.replace("PumpKeywords$ Haste", "PumpDuration$ EOT"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1124. Multiple copies share the grant and one delayed action.
const GROUP: &str = "Name:Test Quick Echoes\nManaCost:X X\nTypes:Instant\n\
 A:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl | NumCopies$ X | PumpKeywords$ Haste | AtEOT$ Sacrifice | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Copy target creature you control X times. Those tokens gain haste until end of turn. Sacrifice them at the beginning of the next end step.";
const DOUBLE: &str = "Name:Test Reflected Frost\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const END: &str = "Name:Test Final Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn group(spell: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FOX, COPY, DOUBLE, END], &[]),
        1124,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Battlefield, "Test Reflected Frost");
    let fox = sc.card(A, Battlefield, "Test Snow Fox");
    sc.cards(
        A,
        Hand,
        &["Test Quick Echoes", "Test Still Image", "Test Final Frost"],
    );
    (Script::new(sc.build()), fox)
}
#[test]
fn a_group_grant_covers_all_new_tokens_only_until_cleanup() {
    for fixed in [false, true] {
        let n = if fixed {
            GROUP
                .replace("X X", "0")
                .replace("NumCopies$ X", "NumCopies$ 2")
                .replace("SVar:X:Count$xPaid\n", "")
                .replace("X times", "twice")
        } else {
            GROUP.into()
        };
        let (mut s, fox) = group(&n);
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Quick Echoes").unwrap())).join(" ");
        assert!(
            text.contains("Those tokens gain haste until end of turn")
                && text.contains("next end step"),
            "{text}"
        );
        s.cast("Test Quick Echoes");
        if !fixed {
            s.x(2);
        }
        s.target_object(fox);
        if !fixed {
            s.pay();
        }
        s.pass_all();
        let group = ids(&s);
        assert_eq!(group.len(), 4);
        assert_eq!(s.st.delayed.len(), 1);
        assert!(group.iter().all(|&id| chars(&s.st, id).has(Keyword::Haste)));
        s.cast("Test Still Image")
            .target_object(group[0])
            .pass_all();
        let others: Vec<_> = ids(&s)
            .into_iter()
            .filter(|id| !group.contains(id))
            .collect();
        assert_eq!(others.len(), 2);
        assert!(
            others
                .iter()
                .all(|&id| !chars(&s.st, id).has(Keyword::Haste))
        );
        advance(&mut s, Step::Upkeep);
        assert!(
            group
                .iter()
                .all(|&id| !chars(&s.st, id).has(Keyword::Haste))
        );
        advance(&mut s, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(ids(&s), others);
    }
}
#[test]
fn zero_copies_still_require_the_target_and_an_illegal_target_stops_the_spell() {
    for x in [0, 1] {
        let (mut s, fox) = group(GROUP);
        s.cast("Test Quick Echoes").x(x);
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        s.target_object(fox);
        if x != 0 {
            s.pay()
                .cast("Test Final Frost")
                .target_object(fox)
                .pass_all();
        }
        s.pass_all();
        assert!(ids(&s).is_empty());
        if x != 0 {
            assert!(s.st.delayed.is_empty());
        }
    }
}
#[test]
fn plural_omitted_duration_requires_a_matching_grant() {
    assert!(forge_test_blockers(GROUP).is_empty());
    for bad in [
        GROUP.replace("PumpKeywords$ Haste", "PumpKeywords$ Flying"),
        GROUP.replace("Those tokens gain", "It gains"),
        GROUP.replace("NumCopies$ X", "NumCopies$ 1"),
        GROUP.replace(
            "PumpKeywords$ Haste",
            "PumpKeywords$ Haste | PumpDuration$ UntilYourNextTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
