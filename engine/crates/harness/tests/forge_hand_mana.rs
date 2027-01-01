//! D-321. Invented games. See docs/rules-notes/d321-exile-hand-mana.md.
use engine_core::mana::ManaType::{Green, Red};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WISP: &str = "Name:Test Torch Wisp\nManaCost:R\nTypes:Creature Spirit\nPT:1/1\n\
    A:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Torch Spark\nManaCost:R\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RULE: &str = "Name:Test Torch Rule\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ CantBeActivated | Activator$ Player | ValidCard$ Card | ValidSA$ Activated | Description$ Text.\nOracle:Text.";

fn setup(wisp: &str, extra: &[&str]) -> Scenario {
    let green = WISP
        .replace("Torch Wisp", "Torch Leaf")
        .replace("ManaCost:R", "ManaCost:G")
        .replace("Creature Spirit", "Creature Plant")
        .replace("Produced$ R", "Produced$ G");
    let mut cards = vec![wisp, &green];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        321,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc
}
fn ways(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::ExileForMana { source, .. } = o {
                Some(*source)
            } else {
                None
            }
        })
        .collect()
}
fn exile(s: &mut Script, id: ObjectId) {
    s.pick(
        "exile for mana",
        |_, o| matches!(o,OptionDesc::ExileForMana{source,..}if *source==id),
    );
}

#[test]
fn cr_602_2a_hidden_until_activated_then_revealed_exiled_and_resolved() {
    let mut sc = setup(WISP, &[]);
    let own = sc.card(A, Hand, "Test Torch Wisp");
    sc.card(A, Battlefield, "Test Torch Wisp");
    sc.card(A, Graveyard, "Test Torch Wisp");
    sc.card(B, Hand, "Test Torch Wisp");
    let mut s = Script::new(sc.build());
    assert_eq!(ways(&s), [own]);
    assert!(!s.can_cast("Test Torch Wisp"));
    let v = player_view(&s.st, B);
    assert!(v.players[0].hand.is_none());
    assert!(v.decision.is_none());
    assert!(v.revealed.is_empty());
    exile(&mut s, own);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(ways(&s).is_empty());
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 1);
    let v = player_view(&s.st, B);
    assert!(
        v.exile
            .iter()
            .any(|o| o.name == "Test Torch Wisp" && o.id != own)
    );
    let log: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Revealed { player, cards } if *player == A && cards == &[own] => {
                Some("revealed")
            }
            Event::ZoneChange {
                old,
                from: Hand,
                to: Exile,
                ..
            } if *old == own => Some("exiled"),
            Event::ManaAdded {
                source: Some(id),
                mana: Red,
                ..
            } if *id == own => Some("mana"),
            Event::Tapped { object, .. } if *object == own => Some("tap"),
            _ => None,
        })
        .collect();
    assert_eq!(log, ["revealed", "exiled", "mana"]);
}

#[test]
fn cr_601_2a_another_copy_can_fund_the_spell_but_the_spell_cannot() {
    let mut sc = setup(WISP, &[]);
    let first = sc.card(A, Hand, "Test Torch Wisp");
    let second = sc.card(A, Hand, "Test Torch Wisp");
    let mut s = Script::new(sc.build());
    s.pick(
        "cast the first copy",
        |_, o| matches!(o,OptionDesc::CastSpell{card} if *card==first),
    );
    assert_eq!(ways(&s), [second]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    exile(&mut s, second);
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Torch Wisp").unwrap();
    assert_eq!(s.st.object(id).spent_to_cast.amounts[Red.index()], 1);
    assert!(s.find(A, Exile, "Test Torch Wisp").is_some());
}

#[test]
fn cr_601_2g_spending_the_last_eligible_card_must_be_impossible() {
    for payment in ["Discard<1/Spirit>", "ExileFromHand<1/Card.Red+Other>"] {
        let spell = SPELL
            .replace("ManaCost:R", "ManaCost:1")
            .replace("GainLife |", &format!("GainLife | Cost$ 1 {payment} |"));
        for spare in [false, true] {
            let mut sc = setup(WISP, &[&spell]);
            let red = sc.card(A, Hand, "Test Torch Wisp");
            sc.card(A, Hand, "Test Torch Spark");
            let green = spare.then(|| sc.card(A, Hand, "Test Torch Leaf"));
            let mut s = Script::new(sc.build());
            assert_eq!(s.can_cast("Test Torch Spark"), spare);
            if let Some(green) = green {
                s.cast("Test Torch Spark");
                assert_eq!(ways(&s), [green]);
                exile(&mut s, green);
                if matches!(s.kind(), ChoiceKind::Discard | ChoiceKind::ExileFromHand) {
                    s.pick(
                        "pay one red",
                        |_, o| matches!(o,OptionDesc::Card{card} if *card==red),
                    );
                }
                s.pass_all();
                assert_eq!(s.st.player(A).life, 42);
                assert!(s.find(A, Exile, "Test Torch Leaf").is_some());
                let to = if payment.starts_with("Discard") {
                    Graveyard
                } else {
                    Exile
                };
                assert!(s.find(A, to, "Test Torch Wisp").is_some());
            }
        }
    }
}

#[test]
fn cr_602_2b_a_discard_source_cannot_exile_itself_for_its_own_cost() {
    let both=WISP.replace("Oracle:Text.","A:AB$ GainLife | Cost$ R Discard<1/CARDNAME> | ActivationZone$ Hand | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = setup(&both, &[]);
    let card = sc.card(A, Hand, "Test Torch Wisp");
    let s = Script::new(sc.build());
    assert_eq!(ways(&s), [card]);
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::ActivateAbility { .. }))
    );
}

#[test]
fn cr_602_5_obey_the_zone_and_nonmana_exception() {
    for (lock, available) in [
        (RULE.to_owned(), false),
        (
            RULE.replace("ValidCard$", "AffectedZone$ Battlefield | ValidCard$"),
            true,
        ),
        (
            RULE.replace(
                "Activated | Description",
                "Activated.!ManaAbility | Description",
            ),
            true,
        ),
    ] {
        let mut sc = setup(WISP, &[&lock, SPELL]);
        sc.card(B, Battlefield, "Test Torch Rule");
        sc.cards(A, Hand, &["Test Torch Spark", "Test Torch Wisp"]);
        let s = Script::new(sc.build());
        assert_eq!(!ways(&s).is_empty(), available);
        assert_eq!(s.can_cast("Test Torch Spark"), available);
    }
}

#[test]
fn cr_605_3_priority_mana_can_pay_the_activation_of_another_source() {
    let stone = "Name:Test Torch Stone\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ 1 T | Produced$ G G | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(WISP, &[stone]);
    let w = sc.card(A, Hand, "Test Torch Wisp");
    sc.card(A, Battlefield, "Test Torch Stone");
    let mut s = Script::new(sc.build());
    exile(&mut s, w);
    s.tap("Test Torch Stone", Green).pay();
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 2);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 0);
}

#[test]
fn decline_other_hand_costs_extra_instructions_and_unknown_mana() {
    for bad in [
        WISP.replace("1/CARDNAME", "1/Card"),
        WISP.replace("1/CARDNAME", "2/CARDNAME"),
        WISP.replace("ExileFromHand", "Discard"),
        WISP.replace("Cost$ Exile", "Cost$ 1 Exile"),
        WISP.replace("ActivationZone$ Hand", "ActivationZone$ Graveyard"),
        WISP.replace("Produced$ R", "Produced$ Any"),
        WISP.replace("Produced$ R", "Produced$ R | Amount$ 2"),
        WISP.replace("Produced$ R", "Produced$ R | SubAbility$ Damage"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
