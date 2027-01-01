//! D-1711. Single mandatory targets with mana value X. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Sea Change";
const RETURN:&str="Name:Test Sea Change
ManaCost:X U
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature.cmcEQX | Origin$ Battlefield | Destination$ Hand | ChangeNum$ 1 | SubAbility$ Make | SpellDescription$ Text.
SVar:Make:DB$ Token | TokenScript$ test_fog | TokenAmount$ X | TokenOwner$ You
SVar:X:Count$xPaid
Oracle:Text.";
const TOKEN: &str = "Name:Test Fog Cat\nManaCost:no cost\nTypes:Creature Cat\nPT:2/3\nOracle:";
const ZERO: &str = "Name:Test Fledgling\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PROTECTED: &str = "Name:Test Red Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Protection from blue\nOracle:Text.";
const TWO: &str = "Name:Test Gull\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nOracle:";
const FOUR: &str = "Name:Test Tern\nManaCost:4\nTypes:Creature Bird\nPT:4/4\nOracle:";
const KILL: &str = "Name:Test Grounding\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Open Sky\nManaCost:5\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.\nOracle:You may cast spells from your hand without paying their mana costs.";
const BAN: &str = "Name:Test Forgetful Breeze\nManaCost:X U\nTypes:Instant\n\
A:SP$ Counter | ValidTgts$ Card.cmcEQX | TargetType$ Spell | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const GAIN: &str = "Name:Test Deep Breeze\nManaCost:X 1\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const ENGINE: &str = "Name:Test Cog Cruncher\nManaCost:2\nTypes:Creature Cat\nPT:1/3\n\
A:AB$ Destroy | Cost$ X X 1 | ValidTgts$ Artifact.nonCreature+cmcEQX | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const PIECE: &str = "Name:Test Spindle\nManaCost:2\nTypes:Artifact\nOracle:";
const GEAR: &str = "Name:Test Gear Bird\nManaCost:1\nTypes:Artifact Creature Bird\nPT:1/1\nOracle:";

fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                RETURN, ZERO, PROTECTED, TWO, FOUR, KILL, FREE, BAN, GAIN, ENGINE, PIECE, GEAR,
            ],
            &[("test_fog", TOKEN)],
        ),
        1711,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..n {
        sc.card(A, Battlefield, "Island");
    }
    sc
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .count()
}
#[test]
fn cr_601_2b_price_only_legal_payable_values_and_recheck_on_resolution() {
    let mut sc = scene(3);
    let spell = sc.card(A, Hand, SPELL);
    sc.card(A, Hand, "Test Grounding");
    sc.cards(
        B,
        Battlefield,
        &["Test Fledgling", "Test Red Kite", "Test Tern"],
    );
    let gull = sc.card(B, Battlefield, "Test Gull");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("mana value X"), "{text}");
    s.cast(SPELL);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    s.x(2);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(gull)
        }]
    );
    s.target_object(gull).pay();
    let mut changed = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert!(s.find(B, Hand, "Test Gull").is_some());
    assert_eq!(tokens(&s), 2);
    changed
        .cast("Test Grounding")
        .target_object(gull)
        .pay()
        .pass_all()
        .pass_all();
    assert!(changed.find(B, Graveyard, "Test Gull").is_some());
    assert_eq!(tokens(&changed), 0);
}
#[test]
fn cr_107_3b_a_free_x_spell_requires_a_zero_value_target() {
    for zero in [false, true] {
        let mut sc = scene(3);
        sc.card(A, Hand, SPELL);
        sc.card(A, Battlefield, "Test Open Sky");
        sc.card(B, Battlefield, "Test Gull");
        if zero {
            sc.card(B, Battlefield, "Test Fledgling");
        }
        let mut s = Script::new(sc.build());
        assert!(s.can_cast(SPELL));
        assert_eq!(s.can_cast_with(SPELL), zero);
        if zero {
            s.cast_with(SPELL);
            assert_eq!(s.options().len(), 1);
            s.target("Test Fledgling").pass_all();
            assert_eq!(tokens(&s), 0);
        }
    }
}
#[test]
fn cr_702_16b_a_protected_target_cannot_enable_the_spell() {
    let mut sc = scene(4);
    sc.card(A, Hand, SPELL);
    sc.cards(B, Battlefield, &["Test Red Kite", "Test Tern"]);
    assert!(!Script::new(sc.build()).can_cast(SPELL));
}
#[test]
fn cr_115_5_the_counter_cannot_supply_its_own_mana_value() {
    let mut sc = scene(7);
    sc.cards(A, Hand, &["Test Deep Breeze", "Test Forgetful Breeze"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Forgetful Breeze"));
    s.cast("Test Deep Breeze").x(2).pay();
    s.cast("Test Forgetful Breeze");
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 3 }]);
    s.x(3).target("Test Deep Breeze").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn cr_107_3a_pay_each_x_symbol_in_an_activation() {
    for n in [4, 5] {
        let mut sc = scene(n);
        sc.card(A, Battlefield, "Test Cog Cruncher");
        sc.cards(B, Battlefield, &["Test Gear Bird", "Test Spindle"]);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            n == 5
        );
        if n == 5 {
            s.activate("Test Cog Cruncher")
                .x(2)
                .target("Test Spindle")
                .pay()
                .pass_all();
            assert!(s.find(B, Graveyard, "Test Spindle").is_some());
        }
    }
}
#[test]
fn reject_unbound_optional_or_inconsistent_values() {
    for bad in [
        RETURN.replace("Count$xPaid", "Count$CardPower"),
        RETURN.replace("X U", "U"),
        RETURN.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        RETURN.replace("Creature.cmcEQX", "Creature,Artifact.cmcEQX"),
        RETURN.replace(
            "Creature.cmcEQX",
            "Creature.cmcEQX | TargetMin$ 0 | TargetMax$ 1",
        ),
        BAN.replace("Card.cmcEQX", "Card.cmcEQX | TargetMin$ 0 | TargetMax$ 1"),
        ENGINE.replace("nonCreature+", "cmcGE1+"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_601_2f_buyback_prices_include_the_only_legal_target_value() {
    let counter = BAN.replace("Types:Instant", "Types:Instant\nK:Buyback:2");
    for enough in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GAIN, &counter], &[]),
            1711,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Hand, &["Test Deep Breeze", "Test Forgetful Breeze"]);
        sc.cards(A, Battlefield, &["Island"; 8]);
        if enough {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Deep Breeze").x(2).pay();
        s.cast("Test Forgetful Breeze");
        if enough {
            s.pick("buyback", |_, o| matches!(o, OptionDesc::PayCost { .. }));
        }
        assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 3 }]);
        s.x(3).target("Test Deep Breeze").pay().pass_all();
        assert_eq!(s.find(A, Hand, "Test Forgetful Breeze").is_some(), enough);
    }
}
#[test]
fn cr_601_2f_opponents_target_tax_can_remove_an_otherwise_payable_x() {
    let toll = "Name:Test Wing Shield\nManaCost:1\nTypes:Artifact\n\
S:Mode$ RaiseCost | ValidTarget$ Bird.YouCtrl+inZoneBattlefield | Amount$ 1 | Activator$ Opponent | Type$ Spell | Description$ Text.\nOracle:Protect a target you control.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RETURN, TWO, ZERO, toll], &[("test_fog", TOKEN)]),
        1711,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc.card(A, Hand, SPELL);
    sc.cards(
        B,
        Battlefield,
        &["Test Wing Shield", "Test Fledgling", "Test Gull"],
    );
    let mut s = Script::new(sc.build());
    s.cast(SPELL);
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 0 }]);
    s.x(0).target("Test Fledgling").pay().pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).tapped)
            .count(),
        2
    );
}
