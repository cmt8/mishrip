//! D-657. CR 120.10, 608.2b–c, 701.14. See docs/rules-notes/d657-excess-damage.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response,
    mana::ManaType::{Blue, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIGHT: &str = "Name:Test Ember Duel\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Duel | SpellDescription$ Text.\n\
SVar:Duel:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl | ExcessSVar$ Excess | ExcessSVarCondition$ Creature.targetedBy+OppCtrl | SubAbility$ Fuel\n\
SVar:Fuel:DB$ Mana | Produced$ R | Amount$ Excess | SubAbility$ Store\n\
SVar:Store:DB$ Effect | StaticAbilities$ Rule\nSVar:Rule:Mode$ UnspentMana | ValidPlayer$ You | ManaType$ Red | Description$ Text.\n\
Oracle:Target creature you control fights target creature an opponent controls. You don't lose unspent red mana as steps and phases end.";
const BITE: &str = "Name:Test Forest Horn\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Creature.YouDontCtrl | ExcessSVar$ Excess | NumDmg$ X | DamageSource$ ParentTarget | SubAbility$ More\n\
SVar:More:DB$ Token | TokenScript$ c_a_treasure_sac | TokenAmount$ Excess\nSVar:X:ParentTargeted$CardPower\nOracle:Target creature you control deals damage equal to its power to target creature you don't control.";
const HOT: &str = "Name:Test Deep Burn\nManaCost:X\nTypes:Sorcery\n\
A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ X | ExcessSVar$ Excess | ExcessSVarCondition$ Card.targetedBy | SubAbility$ More | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nSVar:More:DB$ Token | TokenScript$ c_a_treasure_sac | TokenAmount$ Excess | TokenTapped$ True\nOracle:Text.";
const ANY: &str = "Name:Test Cinder\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | ExcessSVar$ Excess | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Token | TokenScript$ c_a_treasure_sac | TokenAmount$ Excess | TokenTapped$ True\nOracle:Text.";
const BOAR: &str = "Name:Test Flame Boar\nManaCost:1\nTypes:Creature Boar\nPT:5/1\nOracle:";
const SNAKE: &str = "Name:Test Fire Snake\nManaCost:1\nTypes:Creature Snake\nPT:5/1\nK:Deathtouch\nOracle:Deathtouch";
const CAT: &str = "Name:Test Dusk Cat\nManaCost:1\nTypes:Creature Cat\nPT:7/3\nOracle:";
const WALKER: &str = "Name:Test Dusk Walker\nManaCost:1\nTypes:Legendary Planeswalker Toy\nLoyalty:2\n\
A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test More Flames\nManaCost:1\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const SCREEN: &str = "Name:Test Tiny Shelter\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Lava Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "c_a_treasure_sac",
    "Name:Test Amber\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
);

const GUARD: &str = "Name:Test Tusk Guard\nManaCost:0\nTypes:Creature Boar\nPT:1/2\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | DamageTarget$ Self | ReplaceWith$ Take | Description$ Text.\n\
SVar:Take:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Self\nOracle:Text.";
const LINK: &str = "Name:Test Tusk Charm\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.EnchantedBy | DamageTarget$ ReplacedTargetController | ReplaceWith$ Link | Description$ Text.\n\
SVar:Link:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedTargetController\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                FIGHT, BITE, HOT, ANY, CHARGE, WALL, BOAR, SNAKE, CAT, WALKER, DOUBLE, SCREEN,
                KILL, GUARD, LINK,
            ],
            &[TOKEN],
        ),
        657,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Ember Duel",
            "Test Forest Horn",
            "Test Deep Burn",
            "Test Cinder",
            "Test Tiny Shelter",
            "Test Lava Crack",
        ],
    );
    sc.cards(
        A,
        Battlefield,
        &["Mountain", "Island", "Plains", "Plains", "Plains", "Plains"],
    );
    sc
}
fn amber(s: &Script, tapped: bool) -> usize {
    s.st.objects
        .values()
        .filter(|o| o.zone == Battlefield && o.is_token && o.tapped == tapped)
        .count()
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..70 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("step missed");
}

#[test]
fn fight_measures_only_the_opposing_creature_and_keeps_red_until_cleanup() {
    for (dealer, expected) in [("Test Flame Boar", 2), ("Test Fire Snake", 4)] {
        let mut sc = setup();
        let a = sc.card(A, Battlefield, dealer);
        let b = sc.card(B, Battlefield, "Test Dusk Cat");
        let mut s = Script::new(sc.build());
        let card = s.find(A, Hand, "Test Ember Duel").unwrap();
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("fights")
                && text.contains("excess damage")
                && text.contains("unspent red"),
            "{text}"
        );
        s.tap("Island", Blue)
            .cast("Test Ember Duel")
            .target_object(a)
            .target_object(b)
            .pass_all();
        assert_eq!(s.st.player(A).mana_pool.total(), expected + 1);
        assert!(
            s.find(A, Graveyard, dealer).is_some()
                && s.find(B, Graveyard, "Test Dusk Cat").is_some()
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        advance(&mut s, A, Step::PostcombatMain);
        assert_eq!(s.st.player(A).mana_pool.total(), expected);
        advance(&mut s, B, Step::Upkeep);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
    }
}
#[test]
fn a_failed_fight_does_not_skip_the_independent_mana_rule() {
    let mut sc = setup();
    let a = sc.card(A, Battlefield, "Test Flame Boar");
    let b = sc.card(B, Battlefield, "Test Dusk Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Duel").target_object(a).target_object(b);
    s.cast("Test Lava Crack")
        .target_object(b)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.object(a).damage_marked, 0);
    s.tap("Mountain", Red);
    advance(&mut s, A, Step::PostcombatMain);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
#[test]
fn use_the_damage_after_prevention_and_replacement_and_subtract_only_remaining_toughness() {
    for (marked, prevent, scale, n) in [
        (0, false, false, 2),
        (1, false, false, 3),
        (0, true, false, 1),
        (0, false, true, 7),
    ] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, "Test Dusk Cat");
        sc.st.objects.get_mut(&b).unwrap().damage_marked = marked;
        if scale {
            sc.card(B, Battlefield, "Test More Flames");
        }
        let mut s = Script::new(sc.build());
        if prevent {
            s.cast("Test Tiny Shelter").target_object(b).pass_all();
        }
        s.cast("Test Deep Burn")
            .x(5)
            .target_object(b)
            .pay()
            .pass_all();
        assert_eq!(amber(&s, true), n);
        assert_eq!(amber(&s, false), 0);
    }
}
#[test]
fn a_one_way_hit_uses_the_dealers_power_and_does_not_fight_back() {
    let mut sc = setup();
    let a = sc.card(A, Battlefield, "Test Fire Snake");
    let b = sc.card(B, Battlefield, "Test Dusk Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Forest Horn")
        .target_object(a)
        .target_object(b)
        .pass_all();
    assert_eq!(amber(&s, false), 4);
    assert_eq!(s.st.object(a).damage_marked, 0);
}
#[test]
fn compare_pre_damage_loyalty_and_exclude_players() {
    for walker in [false, true] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, "Test Dusk Walker");
        sc.counters(b, CounterKind::LOYALTY, 2);
        let mut s = Script::new(sc.build());
        s.cast("Test Cinder");
        if walker {
            s.target_object(b);
        } else {
            s.target_player(B);
        }
        s.pass_all();
        assert_eq!(amber(&s, true), if walker { 3 } else { 0 });
    }
}
#[test]
fn unsupported_recipient_reward_and_damage_modifiers_block() {
    for bad in [
        FIGHT.replace("Creature.targetedBy+OppCtrl", "Card.Self"),
        FIGHT.replace("ManaType$ Red", "ManaType$ Blue"),
        BITE.replace("ParentTargeted$CardPower", "ParentTargeted$CardToughness"),
        HOT.replace("TokenAmount$ Excess", "TokenAmount$ X"),
        HOT.replace("Card.targetedBy", "Card.Other"),
        ANY.replace("NumDmg$ 5", "NumDmg$ 5 | NoPrevention$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn replacement_order_is_remembered_across_a_save_before_excess_is_calculated() {
    let mut sc = setup();
    let b = sc.card(B, Battlefield, "Test Dusk Cat");
    sc.card(B, Battlefield, "Test More Flames");
    let mut s = Script::new(sc.build());
    s.cast("Test Tiny Shelter").target_object(b).pass_all();
    s.cast("Test Cinder").target_object(b).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    assert_eq!(s.decision().options.len(), 2);
    let saved = save_json(&s.st);
    let mut counts = Vec::new();
    for i in 0..2 {
        let mut replay = Script::new(load_json(&saved).unwrap());
        replay.respond(Response::Pick(vec![i]));
        counts.push(amber(&replay, true));
    }
    counts.sort();
    // Prevent one then double, or double before preventing one.
    assert_eq!(counts, [5, 6]);
}
#[test]
fn count_a_redirected_hit_only_when_the_instruction_allows_a_different_recipient() {
    for original_only in [true, false] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, "Test Dusk Cat");
        sc.card(B, Battlefield, "Test Tusk Guard");
        let link = sc.card(B, Battlefield, "Test Tusk Charm");
        sc.attach(link, b);
        let mut s = Script::new(sc.build());
        if original_only {
            s.cast("Test Deep Burn")
                .x(5)
                .target_object(b)
                .pay()
                .pass_all();
        } else {
            s.cast("Test Cinder").target_object(b).pass_all();
        }
        assert!(s.find(B, Graveyard, "Test Tusk Guard").is_some());
        assert_eq!(s.st.object(b).damage_marked, 0);
        assert_eq!(amber(&s, true), if original_only { 0 } else { 3 });
    }
}

// D-2629. CR 120.10, 608.2b, 611.2c.
const CHARGE:&str = "Name:Test Ember Charge
ManaCost:0
Types:Instant
A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 4 | ExcessSVar$ Excess | SubAbility$ Strength
SVar:Strength:DB$ PumpAll | ValidCards$ Creature.YouCtrl | KW$ Trample | NumAtt$ +Excess
Oracle:Deal damage to target creature. Your creatures gain trample and get extra power equal to the excess damage.";
const WALL: &str = "Name:Test Ember Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/7\nOracle:";
const NAME: &str = "Test Ember Charge";

#[test]
fn excess_fixes_the_power_bonus_and_grants_trample_even_at_zero() {
    use card_model::Keyword::Trample;
    use engine_core::layers::chars;
    for (name, marked, bonus) in [
        ("Test Ember Wall", 0, 0),
        ("Test Dusk Cat", 0, 1),
        ("Test Dusk Cat", 2, 3),
    ] {
        let mut sc = setup();
        let friend = sc.card(A, Battlefield, "Test Flame Boar");
        let foe = sc.card(B, Battlefield, "Test Fire Snake");
        let target = sc.card(B, Battlefield, name);
        sc.st.objects.get_mut(&target).unwrap().damage_marked = marked;
        let card = sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Ember Wall");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        for word in [
            "trample",
            "+X/+0",
            "where X is the amount of excess damage dealt this way",
        ] {
            assert!(text.contains(word), "{text}");
        }
        s.cast(NAME).target_object(target).pass_all();
        let boosted = chars(&s.st, friend);
        assert_eq!(
            (boosted.power, boosted.toughness),
            (Some(5 + bonus), Some(1))
        );
        assert!(boosted.has(Trample));
        assert!(!chars(&s.st, foe).has(Trample));
        s.cast("Test Ember Wall").pass_all();
        let fresh = s.find(A, Battlefield, "Test Ember Wall").unwrap();
        assert!(!chars(&s.st, fresh).has(Trample));
        advance(&mut s, B, Step::Upkeep);
        assert_eq!(chars(&s.st, friend).power, Some(5));
        assert!(!chars(&s.st, friend).has(Trample));
    }
}

#[test]
fn trample_requires_a_legal_target_and_the_bonus_obeys_prevention_order() {
    use engine_core::layers::chars;
    let mut sc = setup();
    let friend = sc.card(A, Battlefield, "Test Flame Boar");
    let foe = sc.card(B, Battlefield, "Test Dusk Cat");
    sc.card(A, Hand, NAME);
    sc.card(B, Battlefield, "Test More Flames");
    let mut s = Script::new(sc.build());
    s.cast("Test Tiny Shelter").target_object(foe).pass_all();
    s.cast(NAME).target_object(foe);
    let mut removed = Script::new(load_json(&save_json(&s.st)).unwrap());
    removed
        .cast("Test Lava Crack")
        .target_object(foe)
        .pass_all()
        .pass_all();
    assert!(!chars(&removed.st, friend).has(card_model::Keyword::Trample));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut powers = Vec::new();
    for i in 0..2 {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.respond(Response::Pick(vec![i]));
        powers.push(chars(&g.st, friend).power.unwrap());
    }
    powers.sort();
    assert_eq!(powers, [8, 9]);
}
#[test]
fn reject_unrelated_amounts_extra_conditions_and_other_durations() {
    assert!(forge_test_blockers(CHARGE).is_empty());
    for bad in [
        CHARGE.replace("NumAtt$ +Excess", "NumAtt$ +X"),
        CHARGE.replace("NumAtt$ +Excess", "NumAtt$ +Excess | Duration$ Permanent"),
        CHARGE.replace("KW$ Trample", "ConditionCheckSVar$ Excess | KW$ Trample"),
        CHARGE.replace("ValidCards$ Creature.YouCtrl", "ValidCards$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
