//! D-918. See docs/rules-notes/d918-unpreventable-damage.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAW: &str = "Name:Test Harsh Land\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const PUNCH: &str = "Name:Test Tail Lash\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ROOT: &str = "Name:Test Dune Root\nManaCost:0\nTypes:Creature Plant\nPT:2/8\nOracle:";
const BEAR: &str = "Name:Test Dune Bear\nManaCost:R\nTypes:Creature Bear\nPT:3/8\nOracle:";
const FOG: &str = "Name:Test Dune Fog\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature | Prevent$ True | Description$ Text.\nOracle:Text.";
const SHELL: &str = "Name:Test Dune Shell\nManaCost:0\nTypes:Instant\n\
 A:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BLAST: &str = "Name:Test Dune Blast\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Dune Scale\nManaCost:0\nTypes:Creature Beast\nPT:0/8\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | PreventionEffect$ True | AlwaysReplace$ True | ReplaceWith$ Grow | Description$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ N\nSVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
const DOUBLE: &str = "Name:Test Fire Drum\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![PUNCH, SHELL, BLAST, BEAR];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        918,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}

fn combat(s: &mut Script) {
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            kind => panic!("{kind:?}"),
        };
    }
    panic!("combat did not end")
}

fn prevented(s: &Script) -> u32 {
    s.events
        .iter()
        .map(|e| match e {
            Event::DamagePrevented { amount, .. } => *amount,
            _ => 0,
        })
        .sum()
}

#[test]
fn combat_prohibition_checks_controller_of_attackers_and_blockers() {
    let all = LAW.replace("Description$", "IsCombat$ True | Description$");
    let yours = all.replace(
        "Description$",
        "ValidSource$ Creature.YouCtrl | Description$",
    );
    for (law, owner, on_root, on_bear) in [(&all, A, 3, 2), (&yours, A, 0, 2), (&yours, B, 3, 0)] {
        let mut sc = scene(&[law, ROOT, FOG]);
        let id = sc.card(owner, Battlefield, "Test Harsh Land");
        sc.card(B, Battlefield, "Test Dune Fog");
        let root = sc.card(A, Battlefield, "Test Dune Root");
        let bear = sc.card(B, Battlefield, "Test Dune Bear");
        sc.card(A, Hand, "Test Tail Lash");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("Combat damage")
        );
        s.cast("Test Tail Lash")
            .target_object(bear)
            .pay()
            .pass_all();
        assert_eq!(prevented(&s), 3);
        combat(&mut s);
        assert_eq!(s.st.object(root).damage_marked, on_root);
        assert_eq!(s.st.object(bear).damage_marked, on_bear);
        assert_eq!(prevented(&s), 8 - on_root - on_bear);
    }
}

#[test]
fn unpreventable_combat_still_observes_protection_when_declaring_blocks() {
    let root = ROOT.replace("Oracle:", "K:Protection from red\nOracle:Text.");
    for law in [false, true] {
        let mut sc = scene(&[LAW, &root]);
        if law {
            sc.card(B, Battlefield, "Test Harsh Land");
        }
        let id = sc.card(A, Battlefield, "Test Dune Root");
        sc.card(B, Battlefield, "Test Dune Bear");
        let mut s = Script::new(sc.build());
        for _ in 0..55 {
            match s.kind() {
                ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => break,
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                    matches!(o, OptionDesc::Attack { defender: B, .. })
                }),
                kind => panic!("{kind:?}"),
            };
        }
        assert_eq!(s.st.object(id).damage_marked, 0);
        assert_eq!(s.st.player(B).life, 38);
    }
}

#[test]
fn unpreventable_damage_still_removes_one_shield_counter_for_simultaneous_hits() {
    let root = ROOT.replace("2/8", "0/8");
    let mut sc = scene(&[LAW, &root]);
    sc.card(A, Battlefield, "Test Harsh Land");
    let id = sc.card(A, Battlefield, "Test Dune Root");
    sc.counters(id, CounterKind::SHIELD, 2);
    sc.cards(B, Battlefield, &["Test Dune Bear"; 2]);
    let mut s = Script::new(sc.build());
    combat(&mut s);
    assert_eq!(s.st.object(id).damage_marked, 6);
    assert_eq!(s.st.object(id).counters_of(CounterKind::SHIELD), 1);
    assert_eq!(prevented(&s), 0);
    assert_eq!(s.count(|e| matches!(e, Event::CounterInstead { .. })), 0);
}

#[test]
fn a_shared_shield_only_spends_capacity_on_preventable_sources() {
    let root = ROOT.replace("2/8", "0/8");
    let cat = "Name:Test Dune Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\n\
    S:Mode$ CantPreventDamage | ValidSource$ Card.Self | Description$ Text.\nOracle:Text.";
    for blockers in [
        ["Test Dune Bear", "Test Dune Cat"],
        ["Test Dune Cat", "Test Dune Bear"],
    ] {
        let mut sc = scene(&[&root, cat]);
        let id = sc.card(A, Battlefield, "Test Dune Root");
        sc.cards(B, Battlefield, &blockers);
        sc.card(A, Hand, "Test Dune Shell");
        let mut s = Script::new(sc.build());
        s.cast("Test Dune Shell").target_object(id).pay().pass_all();
        combat(&mut s);
        assert_eq!(s.st.object(id).damage_marked, 2);
        assert_eq!(prevented(&s), 2);
    }
}

#[test]
fn finite_prevention_survives_until_the_static_ability_is_gone() {
    let mut sc = scene(&[LAW]);
    let id = sc.card(B, Battlefield, "Test Harsh Land");
    sc.cards(
        A,
        Hand,
        &[
            "Test Dune Shell",
            "Test Tail Lash",
            "Test Dune Blast",
            "Test Tail Lash",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Dune Shell").target_player(B).pay().pass_all();
    s.cast("Test Tail Lash").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.shields[0].remaining, 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Dune Blast").target_object(id).pay().pass_all();
    s.cast("Test Tail Lash").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(prevented(&s), 2);
}

#[test]
fn independent_action_sees_damage_at_its_position_in_the_replacement_order() {
    let mut sc = scene(&[LAW, GROW, DOUBLE]);
    sc.card(A, Battlefield, "Test Harsh Land");
    let id = sc.card(B, Battlefield, "Test Dune Scale");
    let other = sc.card(A, Battlefield, "Test Fire Drum");
    sc.card(A, Hand, "Test Tail Lash");
    let mut s = Script::new(sc.build());
    s.cast("Test Tail Lash").target_object(id).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    for (chosen, expected) in [(id, 3), (other, 6)] {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        game.pick(
            "first",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==chosen),
        );
        assert_eq!(
            game.st.object(id).counters_of(CounterKind::PlusOne),
            expected
        );
        assert_eq!(game.st.object(id).damage_marked, 6);
        assert_eq!(prevented(&game), 0);
    }
}

#[test]
fn no_prevented_damage_means_no_bonus_for_each_point_prevented() {
    let grow = GROW.replace("AlwaysReplace$ True | ", "");
    for law in [true, false] {
        let mut sc = scene(&[LAW, &grow]);
        if law {
            sc.card(B, Battlefield, "Test Harsh Land");
        }
        let id = sc.card(B, Battlefield, "Test Dune Scale");
        sc.card(A, Hand, "Test Tail Lash");
        let mut s = Script::new(sc.build());
        s.cast("Test Tail Lash").target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).damage_marked, if law { 3 } else { 0 });
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if law { 0 } else { 3 }
        );
    }
}

#[test]
fn unsupported_scopes_do_not_become_global() {
    for part in [
        "ValidSource$ Card.YouCtrl",
        "IsCombat$ False",
        "ValidTarget$ Opponent",
        "EffectZone$ Stack",
        "CheckSVar$ X",
    ] {
        let card = LAW.replace("Description$", &format!("{part} | Description$"));
        assert!(!forge_test_blockers(&card).is_empty(), "{part}");
    }
    assert!(!forge_test_blockers(&LAW.replace("Types:Enchantment", "Types:Instant")).is_empty());
}

#[test]
fn protection_cannot_prevent_unpreventable_damage_from_the_attacker() {
    let root = ROOT.replace("Oracle:", "K:Protection from red\nOracle:Text.");
    for law in [false, true] {
        let mut sc = scene(&[LAW, &root]);
        if law {
            sc.card(B, Battlefield, "Test Harsh Land");
        }
        let id = sc.card(B, Battlefield, "Test Dune Root");
        sc.card(A, Battlefield, "Test Dune Bear");
        let mut s = Script::new(sc.build());
        combat(&mut s);
        assert_eq!(s.st.object(id).damage_marked, if law { 3 } else { 0 });
        assert_eq!(prevented(&s), if law { 0 } else { 3 });
    }
}

#[test]
fn neither_static_nor_temporary_effects_prevent_or_trigger_on_unpreventable_damage() {
    let ward = "Name:Test Dune Ward\nManaCost:0\nTypes:Enchantment\n\
     R:Event$ DamageDone | ActiveZones$ Battlefield | PreventionEffect$ True | ValidTarget$ You | ReplaceWith$ Stop | Description$ Text.\n\
     SVar:Stop:DB$ ReplaceDamage | Amount$ 1\n\
     T:Mode$ DamagePreventedOnce | ValidTarget$ You | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
     SVar:Gift:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ X\nSVar:X:TriggerCount$DamageAmount\nOracle:Text.";
    let spell = "Name:Test Soft Ground\nManaCost:0\nTypes:Instant\n\
     A:SP$ Effect | ReplacementEffects$ Dim | SpellDescription$ Text.\n\
     SVar:Dim:Event$ DamageDone | ActiveZones$ Command | ValidTarget$ You | Prevent$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[LAW, ward, spell]);
    sc.card(A, Battlefield, "Test Harsh Land");
    sc.card(A, Battlefield, "Test Dune Ward");
    sc.cards(A, Hand, &["Test Soft Ground", "Test Tail Lash"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Soft Ground").pay().pass_all();
    s.cast("Test Tail Lash").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 37);
    assert!(s.st.stack.is_empty());
    assert_eq!(prevented(&s), 0);
}

// D-1466. CR 611.2a, 615.12, 616.1.
const STORM: &str = r#"Name:Test Ash Storm
ManaCost:0
Types:Instant
A:SP$ Effect | ReplacementEffects$ Scale | StaticAbilities$ Open | SpellDescription$ Text.
SVar:Open:Mode$ CantPreventDamage | Description$ Text.
SVar:Scale:Event$ DamageDone | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Permanent.OppCtrl,Opponent | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Thrice
Oracle:Damage can't be prevented this turn. If a source you control would deal damage this turn to an opponent or a permanent an opponent controls, it deals triple that damage instead."#;
const STRIKE: &str = r#"Name:Test Ash Spark
ManaCost:0
Types:Instant
A:SP$ Effect | StaticAbilities$ Open | SubAbility$ Hit | SpellDescription$ Text.
SVar:Open:Mode$ CantPreventDamage | Description$ Text.
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | NoPrevention$ True
Oracle:Damage can't be prevented this turn. This spell deals 3 damage to any target."#;

#[test]
fn a_response_precedes_the_prohibition_and_scaling_is_separate() {
    let mut sc = scene(&[STORM]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Ash Storm",
            "Test Dune Shell",
            "Test Tail Lash",
            "Test Dune Shell",
            "Test Tail Lash",
            "Test Tail Lash",
        ],
    );
    sc.cards(B, Hand, &["Test Dune Shell", "Test Tail Lash"]);
    let mut s = Script::new(sc.build());
    let storm = s.find(A, Hand, "Test Ash Storm").unwrap();
    let text = rules_text(s.st.card_def(storm)).join(" ");
    assert!(
        text.to_lowercase().contains("damage can't be prevented"),
        "{text}"
    );
    s.cast("Test Dune Shell").target_player(B).pay().pass_all();
    s.cast("Test Ash Storm").pay();
    s.cast("Test Tail Lash").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(prevented(&s), 2);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Ash Storm").is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Dune Shell").target_player(B).pay().pass_all();
    s.cast("Test Tail Lash").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 30);
    assert_eq!(s.st.shields[0].remaining, 2);
    s.cast("Test Tail Lash").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 37);
    s.pass();
    assert_eq!(s.who(), B);
    s.cast("Test Dune Shell").target_player(A).pay().pass_all();
    s.pass();
    s.cast("Test Tail Lash").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 34);
    assert_eq!(prevented(&s), 2);
}
#[test]
fn own_followup_is_unpreventable_and_the_prohibition_expires_at_cleanup() {
    let mut sc = scene(&[STRIKE]);
    sc.cards(A, Hand, &["Test Dune Shell", "Test Ash Spark"]);
    sc.cards(B, Hand, &["Test Dune Shell", "Test Tail Lash"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dune Shell").target_player(B).pay().pass_all();
    s.cast("Test Ash Spark").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(prevented(&s), 0);
    for _ in 0..70 {
        if s.st.turn.active == B
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            _ => s.respond(engine_core::Response::Pick(vec![])),
        };
    }
    assert_eq!(s.st.turn.active, B);
    s.cast("Test Dune Shell").target_player(A).pay().pass_all();
    s.cast("Test Tail Lash").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(prevented(&s), 2);
}
#[test]
fn only_a_matching_global_instruction_authorizes_the_followup_marker() {
    for bad in [
        STORM.replace(
            "Mode$ CantPreventDamage",
            "Mode$ CantPreventDamage | Affected$ Creature.IsRemembered",
        ),
        STORM.replace(
            "Mode$ CantPreventDamage",
            "Mode$ CantPreventDamage | ValidSource$ Card.Self",
        ),
        STORM.replace(
            "StaticAbilities$ Open",
            "StaticAbilities$ Open | Duration$ Permanent",
        ),
        PUNCH.replace("NumDmg$ 3", "NumDmg$ 3 | NoPrevention$ True"),
        STRIKE.replace("NoPrevention$ True", "NoPrevention$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1701. See docs/rules-notes/d1701-damage-counter-shield.md.
const WARD: &str = "Name:Test River Ward\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Guard | TriggerDescription$ Text.\n\
    SVar:Guard:DB$ Effect | ValidTgts$ Creature.YouCtrl | ReplacementEffects$ Enlarge | ExileOnMoved$ Battlefield | RememberObjects$ Targeted\n\
    SVar:Enlarge:Event$ DamageDone | ActiveZones$ Command | ValidTarget$ Card.IsRemembered | PreventionEffect$ True | AlwaysReplace$ True | ReplaceWith$ Grow\n\
    SVar:Grow:DB$ PutCounter | Defined$ ReplacedTarget | CounterType$ P1P1 | CounterNum$ Size\n\
    SVar:Size:ReplaceCount$DamageAmount\nOracle:When this enchantment enters, protect target creature you control this turn.";
#[test]
fn cr_615_12_independent_counter_action_survives_removal_but_not_cleanup() {
    for unpreventable in [false, true] {
        let mut sc = scene(&[WARD, LAW, ROOT]);
        let id = sc.card(A, Battlefield, "Test Dune Root");
        let other = sc.card(B, Battlefield, "Test Dune Bear");
        if unpreventable {
            sc.card(B, Battlefield, "Test Harsh Land");
        }
        sc.cards(
            A,
            Hand,
            &[
                "Test River Ward",
                "Test Tail Lash",
                "Test Dune Blast",
                "Test Tail Lash",
                "Test Tail Lash",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test River Ward").pay().pass_all();
        let ward = s.find(A, Battlefield, "Test River Ward").unwrap();
        let text = rules_text(s.st.card_def(ward)).join(" ");
        assert!(
            text.contains("target creature you control")
                && text.contains("that many +1/+1 counters"),
            "{text}"
        );
        assert_eq!(s.options().len(), 1);
        s.target_object(id)
            .cast("Test Dune Blast")
            .target_object(ward)
            .pay()
            .pass_all()
            .pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast("Test Tail Lash")
            .target_object(other)
            .pay()
            .pass_all();
        assert_eq!(s.st.object(other).damage_marked, 3);
        s.cast("Test Tail Lash").target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(
            s.st.object(id).damage_marked,
            if unpreventable { 3 } else { 0 }
        );
        assert_eq!(prevented(&s), if unpreventable { 0 } else { 3 });
        for _ in 0..40 {
            if s.st.turn.active == B && s.who() == A {
                break;
            }
            if s.kind() == ChoiceKind::DeclareAttackers {
                s.respond(engine_core::Response::Pick(Vec::new()));
            } else {
                s.pass();
            }
        }
        assert_eq!(s.st.turn.active, B);
        s.cast("Test Tail Lash").target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(s.st.object(id).damage_marked, 3);
    }
}

#[test]
fn plain_prevention_cannot_silently_turn_into_an_unconditional_additional_action() {
    let bare = WARD.replace(
        "PreventionEffect$ True | AlwaysReplace$ True",
        "Prevent$ True",
    );
    assert!(
        forge_test_blockers(&bare)
            .iter()
            .any(|s| s.contains("ReplaceWith"))
    );
    for bad in [
        WARD.replace("ReplacedTarget", "Targeted"),
        WARD.replace("ReplaceCount$DamageAmount", "Count$YourLifeTotal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
