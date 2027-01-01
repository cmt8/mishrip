//! D-1437. A promised gift and an independent resolution test.
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Orchards\nManaCost:0\nTypes:Sorcery\nK:Gift\n\
SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | RememberChanged$ True | SubAbility$ Bud | SpellDescription$ Return target creature card from your graveyard to the battlefield.\n\
SVar:Bud:DB$ CopyPermanent | ConditionCheckSVar$ Offered | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLegendary | Defined$ Remembered | SetPower$ 3 | SetToughness$ 5 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Offered:Count$PromisedGift.1.0\n\
Oracle:Gift a card\\nReturn target creature card from your graveyard to the battlefield. If the gift was promised and the returned creature isn't legendary, copy it except it's 3/5.";
const HOST: &str = "Name:Test Host\nManaCost:U\nTypes:Creature Bird\nPT:2/4\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const REMOVE: &str = "Name:Test Separation\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Exile target card from a graveyard.\n\
Oracle:Exile target card from a graveyard.";

fn setup(promised: bool, legendary: bool) -> Script {
    let host = if legendary {
        HOST.replace("Types:Creature", "Types:Legendary Creature")
    } else {
        HOST.into()
    };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, &host, REMOVE], &[]),
        1437,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.cards(A, Hand, &["Test Orchards", "Test Separation"]);
    sc.card(A, Graveyard, "Test Host");
    let mut s = Script::new(sc.build());
    s.cast("Test Orchards");
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("gift", |_, o| {
        *o == if promised {
            OptionDesc::Player { player: B }
        } else {
            OptionDesc::Decline
        }
    });
    s.target("Test Host");
    s
}

#[test]
fn cr_702_174a_test_after_return_and_copy_with_own_copiable_size() {
    for (promised, legendary) in [(true, false), (false, false), (true, true)] {
        let mut s = setup(promised, legendary);
        let life = s.st.player(A).life;
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let copies = usize::from(promised && !legendary);
        assert_eq!(s.st.zones.hands[B.index()].len(), usize::from(promised));
        assert_eq!(s.st.zones.battlefield.len(), 1 + copies);
        for &id in &s.st.zones.battlefield {
            let c = chars(&s.st, id);
            assert_eq!(c.name, "Test Host");
            assert_eq!(
                (c.power, c.toughness),
                if s.st.object(id).is_token {
                    (Some(3), Some(5))
                } else {
                    (Some(2), Some(4))
                }
            );
        }
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            copies
        );
        assert_eq!(s.st.player(A).life, life);
        if matches!(s.decision().prim, Primitive::Order) {
            s.respond(Response::Order(vec![1, 0]));
        }
        for _ in 0..=copies {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, life + 1 + copies as i32);
    }
}

#[test]
fn cr_608_2h_entering_as_a_legendary_permanent_changes_the_result() {
    const MODEL: &str =
        "Name:Test Queen\nManaCost:W\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:";
    const MIMIC: &str = "Name:Test Mask\nManaCost:U\nTypes:Creature Bird\nPT:1/1\n\
    K:ETBReplacement:Copy:DBCopy:Optional\n\
    SVar:DBCopy:DB$ Clone | Choices$ Creature.Other | SpellDescription$ You may have CARDNAME enter as a copy of any creature on the battlefield.\n\
    Oracle:You may have Test Mask enter as a copy of any creature on the battlefield.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, MODEL, MIMIC], &[]),
        1437,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.card(A, Hand, "Test Orchards");
    sc.card(A, Graveyard, "Test Mask");
    let queen = sc.card(B, Battlefield, "Test Queen");
    let mut s = Script::new(sc.build());
    s.cast("Test Orchards")
        .pick("gift", |_, o| *o == OptionDesc::Player { player: B })
        .target("Test Mask")
        .pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("model", |_, o| *o == OptionDesc::Card { card: queen });
    let id = s.find(A, Battlefield, "Test Mask").unwrap();
    assert_eq!(chars(&s.st, id).name, "Test Queen");
    assert_eq!(s.st.zones.battlefield.len(), 2);
}

#[test]
fn cr_608_2b_absent_target_stops_the_gift_too() {
    let mut s = setup(true, false);
    s.cast("Test Separation")
        .target("Test Host")
        .pass_all()
        .pass_all();
    assert!(s.st.zones.hands[B.index()].is_empty());
    assert!(s.st.zones.battlefield.is_empty());
    assert!(s.find(A, Exile, "Test Host").is_some());
}

#[test]
fn other_comparisons_and_targeted_followups_are_not_folded() {
    for extra in [
        "ConditionSVarCompare$ EQ0",
        "ValidTgts$ Creature",
        "ConditionCompare$ Nonsense",
    ] {
        let bad = SPELL.replace(
            "ConditionCheckSVar$ Offered",
            &format!("ConditionCheckSVar$ Offered | {extra}"),
        );
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
