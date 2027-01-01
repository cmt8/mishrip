//! D-575. See docs/rules-notes/d575-copy-host.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wild Loom";
const LOOM: &str = "Name:Test Wild Loom\nManaCost:0\nTypes:Enchantment Creature Spider\nPT:2/2\nK:Bestow:0\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Weave | TriggerDescription$ Text.\n\
SVar:Weave:DB$ CopyPermanent | ConditionPresent$ Card.Self+AttachedTo Creature.YouCtrl | ConditionCompare$ GE1 | UnlessCost$ 1 G | UnlessPayer$ You | UnlessSwitched$ True | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Thread | Defined$ Enchanted\n\
SVar:Thread:DB$ Token | TokenScript$ test_moth | TokenOwner$ You\nOracle:If you didn't create a token this way, create a 1/1 green Insect creature token.";
const MOTHS: &str =
    "Name:Test Moth\nManaCost:no cost\nColors:green\nTypes:Creature Insect\nPT:1/1\nOracle:";
const RIDER: &str = "Name:Test Last Rider\nManaCost:0\nTypes:Creature Elf\nPT:3/3\nOracle:";
const DROP: &str = "Name:Test Felling\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const DOUBLE: &str = "Name:Test Fecund Woods\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Change | Description$ Text.\nSVar:Change:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOM, RIDER, DROP, DOUBLE], &[("test_moth", MOTHS)]),
        575,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Felling", "Forest"]);
    sc
}
fn land(s: &mut Script) {
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn cr_707_2_pay_to_copy_the_host_without_bonuses_or_decline_for_a_moth() {
    for pay in [false, true] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, "Test Last Rider");
        sc.counters(host, CounterKind::PlusOne, 2);
        sc.cards(A, Battlefield, &["Forest", "Test Fecund Woods"]);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).target_object(host).pay().pass_all();
        let source = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("pay {1}{G}") && words.contains("If you didn't create a token this way"),
            "{words}"
        );
        assert_eq!(chars(&s.st, host).power, Some(6));
        land(&mut s);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if pay {
                g.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
                    .pay();
            } else {
                g.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            }
            let made = tokens(g);
            assert_eq!(made.len(), 2);
            for token in made {
                let c = chars(&g.st, token);
                assert_eq!(c.power, Some(if pay { 3 } else { 1 }));
                assert!(c.has_subtype(if pay { "Elf" } else { "Insect" }));
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2_unattached_wrong_controller_departed_or_unaffordable_still_creates_one() {
    for route in 0..4 {
        let mut sc = scene();
        let host = sc.card(
            if route == 1 { B } else { A },
            Battlefield,
            "Test Last Rider",
        );
        if route != 3 {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        if route == 0 {
            s.cast(NAME);
        } else {
            s.cast_with(NAME).target_object(host);
        }
        s.pay().pass_all();
        land(&mut s);
        if route == 2 {
            s.cast("Test Felling").target_object(host).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority, "route {route}");
        let made = tokens(&s);
        assert_eq!(made.len(), 1);
        assert!(chars(&s.st, made[0]).has_subtype("Insect"));
    }
}
#[test]
fn reject_changed_payer_condition_fallback_or_text() {
    for bad in [
        LOOM.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        LOOM.replace("AttachedTo Creature.YouCtrl", "AttachedTo Creature"),
        LOOM.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        LOOM.replace("didn't create a token", "didn't pay"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_614_6_a_paid_copy_replaced_with_no_tokens_still_creates_a_moth() {
    let loss = DOUBLE
        .replace("Creature.YouCtrl", "Creature.Elf+YouCtrl")
        .replace("Type$ Amount", "Type$ Amount | Amount$ Minus.1");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOM, RIDER, &loss], &[("test_moth", MOTHS)]),
        575,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Forest"]);
    sc.cards(A, Battlefield, &["Forest", "Test Fecund Woods"]);
    let host = sc.card(A, Battlefield, "Test Last Rider");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(host).pay().pass_all();
    land(&mut s);
    s.pass_all()
        .pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
    let made = tokens(&s);
    assert_eq!(made.len(), 1);
    assert!(chars(&s.st, made[0]).has_subtype("Insect"));
}
