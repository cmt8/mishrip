//! D-884. Life and mana increases for the targets actually chosen.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Cold Touch";
const SPELL: &str = "Name:Test Cold Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Cold Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Cold Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SubAbility$ Again | SpellDescription$ Text.\nSVar:Again:DB$ Tap | ValidTgts$ Creature.Blue\nOracle:Text.";
const AURA: &str = "Name:Test Cold Touch\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const FOX: &str = "Name:Test Glacier Ward\nManaCost:1 U\nTypes:Creature Fox\nPT:1/2\n\
 S:Mode$ RaiseCost | Activator$ Opponent | ValidTarget$ Card.Self | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Ember Ward\nManaCost:1 R\nTypes:Creature Rat\nPT:1/2\n\
 S:Mode$ RaiseCost | Activator$ Player.Opponent | ValidTarget$ Card.Self | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Command Shield\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.IsCommander+YouCtrl+inZoneBattlefield | Amount$ 3 | Activator$ Opponent | Type$ Spell | Description$ Text.\nOracle:Protect a target you control.";
const TRIBE: &str = "Name:Test Fox Banner\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ RaiseCost | ValidTarget$ Fox.YouCtrl+inZoneBattlefield | Amount$ 1 | Activator$ Opponent | Type$ Spell | Description$ Text.\nOracle:Protect a target you control.";
const HERO: &str = "Name:Test Happy Fox\nManaCost:U\nTypes:Legendary Creature Fox\nPT:2/1\nK:Partner\nOracle:Partner";
const CAPTAIN: &str = "Name:Test Snow Fox\nManaCost:U\nTypes:Legendary Creature Fox\nPT:1/1\nK:Partner\nOracle:Partner";
const REDUCE: &str = "Name:Test Ice Fan\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ ReduceCost | ValidTarget$ Card.Creature | Activator$ You | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Ice Stick\nManaCost:1\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[spell, FOX, RAT, WARD, TRIBE, HERO, CAPTAIN, REDUCE, WAND],
            &[],
        ),
        884,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
}

#[test]
fn auras_and_separate_target_words_charge_once_for_the_same_permanent() {
    for spell in [SPELL, AURA, TWO] {
        for lands in [1, 2] {
            let mut sc = scene(spell, lands);
            let fox = sc.card(B, Battlefield, "Test Glacier Ward");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(fox)).join(" ");
            assert!(text.contains("cost {2} more to cast"), "{text}");
            assert_eq!(s.can_cast(NAME), lands == 2);
            if lands == 2 {
                s.cast(NAME).target_object(fox);
                if spell == TWO {
                    s.target_object(fox);
                }
                s.pay().pass_all();
                assert_eq!(s.count(|e| matches!(e, Event::SpellCast { tax: 0, .. })), 1);
                if spell == AURA {
                    assert!(s.find(A, Battlefield, NAME).is_some());
                } else {
                    assert!(s.st.object(fox).tapped);
                }
            }
        }
    }
}
#[test]
fn life_and_mana_must_be_payable_for_the_same_selection() {
    for (life, lands) in [(2, 0), (2, 2), (4, 0), (4, 2)] {
        let mut sc = scene(SPELL, lands);
        sc.life(A, life);
        let fox = sc.card(B, Battlefield, "Test Glacier Ward");
        let rat = sc.card(C, Battlefield, "Test Ember Ward");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), life >= 3 || lands >= 2);
        if !s.can_cast(NAME) {
            continue;
        }
        s.cast(NAME);
        assert_eq!(offered(&s, fox), lands >= 2);
        assert_eq!(offered(&s, rat), life >= 3);
        for id in [fox, rat] {
            if !offered(&s, id) {
                continue;
            }
            let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
            g.target_object(id).pay().pass_all();
            assert!(g.st.object(id).tapped);
            assert_eq!(g.st.player(A).life, if id == rat { life - 3 } else { life });
        }
    }
}
#[test]
fn partner_commanders_share_one_increase_but_distinct_abilities_stack() {
    for lands in [3, 4, 5] {
        let mut sc = scene(PAIR, lands);
        let first = sc.commander(B, Battlefield, "Test Happy Fox");
        let second = sc.commander(B, Battlefield, "Test Snow Fox");
        let ward = sc.card(B, Battlefield, "Test Command Shield");
        sc.cards(B, Battlefield, &["Test Fox Banner"; 2]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(ward)).join(" ");
        assert!(
            text.contains("one or more commanders you control"),
            "{text}"
        );
        assert_eq!(s.can_cast(NAME), lands >= 5);
        if lands >= 5 {
            s.cast(NAME)
                .target_object(second)
                .target_object(first)
                .pay()
                .pass_all();
            assert!(s.st.object(first).tapped && s.st.object(second).tapped);
        }
    }
}
#[test]
fn a_different_controllers_protected_group_would_require_another_payment() {
    let mut sc = scene(PAIR, 3);
    let first = sc.commander(B, Battlefield, "Test Happy Fox");
    let second = sc.commander(B, Battlefield, "Test Snow Fox");
    let other = sc.commander(C, Battlefield, "Test Happy Fox");
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Command Shield");
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(offered(&s, first) && offered(&s, second));
    assert!(!offered(&s, other));
    s.target_object(first);
    assert!(offered(&s, second));
    assert!(!offered(&s, first) && !offered(&s, other));
}
#[test]
fn apply_increases_before_discounts_and_exempt_abilities_and_friendly_spells() {
    let mut sc = scene(SPELL, 0);
    sc.card(A, Battlefield, "Test Ice Fan");
    let fox = sc.card(B, Battlefield, "Test Glacier Ward");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(fox).pass_all();
    assert!(s.st.object(fox).tapped);
    let mut sc = scene(SPELL, 0);
    let own = sc.card(A, Battlefield, "Test Glacier Ward");
    let other = sc.card(B, Battlefield, "Test Glacier Ward");
    sc.card(A, Battlefield, "Test Ice Stick");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(!offered(&s, other));
    s.target_object(own)
        .pass_all()
        .activate("Test Ice Stick")
        .target_object(other)
        .pay()
        .pass_all();
    assert!(s.st.object(own).tapped && s.st.object(other).tapped);
}
#[test]
fn reject_unknown_amount_filters_and_additional_costs() {
    for (old, new) in [
        ("Amount$ 2", "Amount$ 0"),
        ("Amount$ 2", "Amount$ X"),
        ("Amount$ 2", "Amount$ 2 | Cost$ PayLife<1>"),
        ("Activator$ Opponent", "Activator$ You"),
        ("Card.Self", "Card.YouOwn"),
        ("Card.Self", "Card.IsCommander+YouCtrl"),
        ("Type$ Spell", "Type$ Spell | EffectZone$ All"),
    ] {
        assert!(
            !forge_test_blockers(&FOX.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}

// D-2202. CR 601.2f. A single tax can cover both a player and
// a permanent, even when the two targets come from separate words.
#[test]
fn an_entry_word_can_protect_you_and_your_permanents_with_a_single_charge() {
    let ward = "Name:Test Border Post
ManaCost:0
Types:Enchantment
K:ETBReplacement:Other:Route
SVar:Route:DB$ GenericChoice | Choices$ Dusk,Dawn | Defined$ You | SetChosenMode$ True | ShowChoice$ ExceptSelf
SVar:Dusk:DB$ Pump | SpellDescription$ Dusk
SVar:Dawn:DB$ Pump | SpellDescription$ Dawn
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeDusk | AddStaticAbility$ Protect | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeDawn | AddTrigger$ Read | Description$ Text.
SVar:Protect:Mode$ RaiseCost | ValidTarget$ You,Card.YouCtrl+inZoneBattlefield | Activator$ Opponent | Type$ Spell | Amount$ 2 | Secondary$ True | Description$ Text.
SVar:Read:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Study | Secondary$ True | TriggerDescription$ Text.
SVar:Study:DB$ Draw | NumCards$ 1
Oracle:Protect you and a target permanent you control.";
    let spell = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SubAbility$ Chill\n\
    SVar:Chill:DB$ Tap | ValidTgts$ Permanent\nOracle:Text.";
    for (word, lands, protected) in [("Dawn", 0, false), ("Dusk", 1, true), ("Dusk", 2, false)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[ward, spell, HERO, WAND], &[]),
            2202,
        );
        sc.turn(B, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
        }
        sc.card(B, Hand, "Test Border Post");
        sc.card(A, Hand, "Test Cold Wind");
        sc.cards(A, Battlefield, &vec!["Forest"; lands]);
        let beast = sc.card(B, Battlefield, "Test Happy Fox");
        let land = sc.card(B, Battlefield, "Island");
        let other = sc.card(C, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Border Post").pass_all().pick(
            "word",
            |_, o| matches!(o, OptionDesc::Word(w) if w.word().text()==word),
        );
        let post = s.find(B, Battlefield, "Test Border Post").unwrap();
        let text = rules_text(s.st.card_def(post)).join(" ");
        assert!(
            text.contains("target you or a permanent you control"),
            "{text}"
        );
        s.pass().pass().cast("Test Cold Wind");
        assert_eq!(
            s.options().contains(&OptionDesc::Target {
                target: Target::Player(B)
            }),
            !protected
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        replay.target_player(C);
        assert!(offered(&replay, other));
        for id in [land, beast, post] {
            assert_eq!(offered(&replay, id), !protected);
        }
        if !protected {
            s.target_player(B).target_object(land).pay().pass_all();
            assert_eq!(s.st.player(B).life, 39);
            assert!(s.st.object(land).tapped);
        }
    }
    for bad in [
        ward.replace("You,Card.", "Opponent,Card."),
        ward.replace("+inZoneBattlefield", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
