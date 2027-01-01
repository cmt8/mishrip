//! D-558. See docs/rules-notes/d558-targeted-amounts.md.
use card_model::{CounterKind::PlusOne, Keyword::Haste, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const RUSH:&str="Name:Test Mirror Rush
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +Y | NumDef$ +Y | KW$ Haste | SpellDescription$ Text.
SVar:Y:Targeted$CardPower
Oracle:Target creature you control gains haste and gets +X/+X until end of turn, where X is its power.";
const LIVE:&str="Name:Test Living Ink
ManaCost:1
Types:Enchantment
A:AB$ Animate | Cost$ 0 | ValidTgts$ Enchantment.nonAura+YouCtrl | Types$ Creature | Power$ M | Toughness$ M | Duration$ Permanent | SpellDescription$ Text.
SVar:M:Targeted$CardManaCost
Oracle:{0}: Target non-Aura enchantment you control becomes a creature in addition to its other types and has base power and toughness each equal to its mana value.";
const ADD: &str = "Name:Test Raise
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | SpellDescription$ Text.
Oracle:Text.";
const MOTH: &str = "Test Night Moth";
const SPELL: &str = "Test Mirror Rush";
const SOURCE: &str = "Test Living Ink";
fn setup() -> Scenario {
    let moth = "Name:Test Night Moth\nManaCost:1\nTypes:Creature Insect\nPT:2/5\nOracle:";
    let scroll = "Name:Test Inkstand\nManaCost:1 U U\nTypes:Enchantment\nOracle:";
    let aura = "Name:Test Ink Splotch\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
    let db = forge_test_catalog(&[RUSH, LIVE, ADD, moth, scroll, aura], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 558);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn measure_current_power_once_after_responses_and_before_either_bonus() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, MOTH);
    sc.counters(id, PlusOne, 1);
    sc.cards(A, Hand, &[SPELL, "Test Raise", "Test Raise"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("gains haste and gets +X/+X until end of turn, where X is its power"),
        "{text}"
    );
    s.cast(SPELL).target(MOTH).pay();
    s.cast("Test Raise")
        .target(MOTH)
        .pay()
        .pass_all()
        .pass_all();
    let c = chars(&s.st, id);
    assert!(c.keywords.contains(&Haste));
    assert_eq!((c.power, c.toughness), (Some(8), Some(10)));
    s.cast("Test Raise").target(MOTH).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(9), Some(10)));
}
#[test]
fn negative_power_gives_a_zero_bonus_but_haste_is_still_granted() {
    let shrink = ADD.replace("NumAtt$ 1", "NumAtt$ -4");
    let cat = "Name:Test Pewter Cat\nManaCost:2\nTypes:Creature Cat\nPT:2/4\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RUSH, &shrink, cat], &[]),
        558,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Pewter Cat");
    sc.cards(A, Hand, &[SPELL, "Test Raise"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Raise").target_object(id).pay().pass_all();
    s.cast(SPELL).target_object(id).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(-2), Some(4)));
    assert!(c.keywords.contains(&Haste));
}
#[test]
fn an_animation_uses_the_targets_mana_value_under_existing_counters() {
    let mut sc = setup();
    sc.card(A, Battlefield, SOURCE);
    let id = sc.card(A, Battlefield, "Test Inkstand");
    sc.counters(id, PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.activate(SOURCE).target_object(id).pay().pass_all();
    let s = Script::new(load_json(&save_json(&s.st)).unwrap());
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(5), Some(5)));
    assert!(!s.st.continuous.last().unwrap().until_end_of_turn);
}
#[test]
fn no_ambiguous_or_signed_base_measurements() {
    for bad in [
        RUSH.replace("Creature.YouCtrl", "Creature.YouCtrl | TargetMax$ 2"),
        RUSH.replace("Targeted$CardPower", "Targeted$Unrecognized"),
        LIVE.replace("CardManaCost", "CardPower")
            .replace("nonAura+", ""),
        LIVE.replace("Enchantment.nonAura+YouCtrl", "Enchantment | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_delayed_check_remembers_whether_the_same_object_attacked() {
    use engine_core::{ChoiceKind, OptionDesc, Response};
    let gamble="Name:Test Hungry Dash
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +Y | KW$ Trample | SubAbility$ AtEnd | SpellDescription$ Text.
SVar:AtEnd:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Check | RememberObjects$ Targeted
SVar:Check:DB$ Destroy | Defined$ DelayTriggerRemembered | ConditionDefined$ DelayTriggerRemembered | ConditionPresent$ Card.attackedThisTurn | ConditionCompare$ GE1
SVar:Y:Targeted$CardPower
Oracle:Target creature gains trample and gets +X/+0 until end of turn, where X is its power. At the beginning of the next end step, destroy that creature if it attacked this turn.";
    let cat = "Name:Test Swift Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
    for attacks in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[gamble, cat], &[]),
            558,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        let id = sc.card(A, Battlefield, "Test Swift Cat");
        let spell = sc.card(A, Hand, "Test Hungry Dash");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("if it attacked this turn"), "{text}");
        s.cast("Test Hungry Dash")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, id).power, Some(4));
        for _ in 0..60 {
            if s.st.turn.active == B {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers if attacks => s.pick(
                    "attack",
                    |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id),
                ),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]))
                }
                kind => panic!("{kind:?}"),
            };
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(s.find(A, Graveyard, "Test Swift Cat").is_some(), attacks);
    }
}

#[test]
fn a_different_recipient_reads_the_destroyed_targets_mana_value() {
    let source = "Name:Test Ink Collector
ManaCost:1
Types:Creature Artificer
PT:2/2
A:AB$ Destroy | Cost$ 0 | ValidTgts$ Artifact | SubAbility$ Grow | SpellDescription$ Text.
SVar:Grow:DB$ Pump | Defined$ Self | NumAtt$ +Value
SVar:Value:Targeted$CardManaCost
Oracle:Text.";
    let relic = "Name:Test Ink Reliquary\nManaCost:4\nTypes:Artifact\nOracle:";
    let vanish = "Name:Test Ink Withdrawal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    for response in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[source, relic, vanish], &[]),
            564,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        let actor = sc.card(A, Battlefield, "Test Ink Collector");
        let target = sc.card(B, Battlefield, "Test Ink Reliquary");
        sc.card(A, Hand, "Test Ink Withdrawal");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(actor)).join(" ");
        assert!(
            text.contains("where X is that artifact's mana value"),
            "{text}"
        );
        s.activate("Test Ink Collector").target_object(target).pay();
        if response {
            s.cast("Test Ink Withdrawal")
                .target_object(target)
                .pay()
                .pass_all();
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert!(
            s.find(
                B,
                if response { Hand } else { Graveyard },
                "Test Ink Reliquary"
            )
            .is_some()
        );
        let c = chars(&s.st, actor);
        assert_eq!(
            (c.power, c.toughness),
            (Some(if response { 2 } else { 6 }), Some(2))
        );
    }
}
#[test]
fn the_unblockable_land_calls_itself_a_land() {
    let gate = "Name:Test Ink Gate\nManaCost:no cost\nTypes:Land Cave\nS:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | Description$ Text.\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.\nOracle:This land can't be blocked.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[gate], &[]),
        564,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, "Test Ink Gate");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("This land can't be blocked."), "{text}");
}

// D-2216. Use the target's actual colors at destruction.
#[test]
fn cr_608_2h_count_colors_of_a_destroyed_or_indestructible_target() {
    let effect = "Name:Test Harvest Ink
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature,Planeswalker | SubAbility$ Gift
SVar:Gift:DB$ GainLife | LifeAmount$ N
SVar:N:Targeted$CardNumColors
Oracle:Text.";
    let paint = "Name:Test Moss Paint\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Colors$ Green\nOracle:Target creature becomes green in addition to its other colors until end of turn.";
    let out = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature\nOracle:Text.";
    for (cost, response, protected, n) in [
        ("2", None, false, 0),
        ("U U R", None, false, 2),
        ("U R", Some("Test Moss Paint"), false, 3),
        ("U R", None, true, 2),
        ("U R", Some("Test Erase"), false, 0),
    ] {
        let kw = if protected { "K:Indestructible\n" } else { "" };
        let moth = format!(
            "Name:Test Blue Moth\nManaCost:{cost}\nTypes:Creature Insect\nPT:1/3\n{kw}Oracle:"
        );
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[effect, paint, out, &moth], &[]),
            2216,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        let victim = sc.card(B, Battlefield, "Test Blue Moth");
        let spell = sc.card(A, Hand, "Test Harvest Ink");
        if let Some(name) = response {
            sc.card(A, Hand, name);
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(words.contains("the number of its colors"), "{words}");
        s.cast("Test Harvest Ink").target_object(victim).pay();
        if let Some(name) = response {
            s.cast(name).target_object(victim).pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40 + n);
            assert_eq!(
                g.find(B, Battlefield, "Test Blue Moth").is_some(),
                protected
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    for bad in [
        effect.replace("CardNumColors", "CardColorIdentity"),
        effect.replace("Creature,Planeswalker", "Creature | TargetMax$ 2"),
        effect.replace("Creature,Planeswalker", "Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
