//! D-273. CR 510.1a. See docs/rules-notes/d273-combat-assignment.md.
use card_model::describe::rules_text;
use engine_core::events::DamageTarget;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALL: &str = "Name:Test Weight\nManaCost:2\nTypes:Enchantment\nS:Mode$ CombatDamageToughness | ValidCard$ Creature\nOracle:Creatures assign combat damage equal to their toughness rather than their power.";
const FOE: &str = "Name:Test Fly\nManaCost:G\nTypes:Creature Insect\nPT:1/3\nOracle:";
const TEMP: &str = "Name:Test License\nManaCost:0\nTypes:Instant\nA:SP$ Effect | ValidTgts$ Creature.withDefender | RememberObjects$ Targeted | StaticAbilities$ Permit,Force | ForgetOnMoved$ Battlefield | SpellDescription$ Text.\nSVar:Permit:Mode$ CanAttackDefender | ValidCard$ Card.IsRemembered\nSVar:Force:Mode$ CombatDamageToughness | ValidCard$ Card.IsRemembered | Secondary$ True\nOracle:Target creature with defender can attack this turn as though it didn't have defender and assigns combat damage equal to its toughness rather than its power this turn.";
fn guard(pt: &str, body: &str) -> String {
    format!("Name:Test Guard\nManaCost:2 W\nTypes:Creature Soldier\nPT:{pt}\n{body}\nOracle:Text.")
}
fn scenario(cards: &[&str]) -> Scenario {
    let mut all = vec![ALL, TEMP, FOE];
    all.extend_from_slice(cards);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 273);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        })
        .pass_all();
}
fn block(s: &mut Script, id: ObjectId) {
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id),
    );
}
fn preview(s: &Script, id: ObjectId) -> (Option<i32>, Option<u32>) {
    let v = player_view(&s.st, B);
    let o = v.battlefield.iter().find(|o| o.id == id).unwrap();
    (o.power, o.combat_damage_override)
}

#[test]
fn trample_and_the_blocker_both_assign_full_toughness() {
    let mut sc = scenario(&[&guard("0/6", "K:Trample")]);
    let rule = sc.card(B, Zone::Battlefield, "Test Weight");
    let a = sc.card(A, Zone::Battlefield, "Test Guard");
    let b = sc.card(B, Zone::Battlefield, "Test Fly");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(rule)),
        ["Creatures assign combat damage equal to their toughness rather than their power."]
    );
    assert_eq!(preview(&s, a), (Some(0), Some(6)));
    assert_eq!(preview(&s, b), (Some(1), Some(3)));
    attack(&mut s, a);
    block(&mut s, b);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::AssignCombatDamage);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Number(3));
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(B),amount:3,combat:true} if *source==a)),1);
    assert_eq!(s.st.object(a).damage_marked, 3);
    assert_eq!(preview(&s, a), (Some(0), Some(6)));
    assert!(s.find(B, Zone::Graveyard, "Test Fly").is_some());
}

#[test]
fn no_damage_overrides_toughness_without_erasing_the_first_strike_step() {
    for mute_attacker in [true, false] {
        let muted = "S:Mode$ AssignNoCombatDamage | ValidCard$ Card.Self";
        let body = if mute_attacker {
            format!("K:First Strike\n{muted}")
        } else {
            muted.into()
        };
        let mut sc = scenario(&[&guard("8/5", &body)]);
        sc.card(A, Zone::Battlefield, "Test Weight");
        let a = sc.card(
            A,
            Zone::Battlefield,
            if mute_attacker {
                "Test Guard"
            } else {
                "Test Fly"
            },
        );
        let b = sc.card(
            B,
            Zone::Battlefield,
            if mute_attacker {
                "Test Fly"
            } else {
                "Test Guard"
            },
        );
        let mut s = Script::new(sc.build());
        let muted = if mute_attacker { a } else { b };
        assert_eq!(preview(&s, muted), (Some(8), Some(0)));
        attack(&mut s, a);
        block(&mut s, b);
        s.pass_all();
        if mute_attacker {
            assert_eq!(s.st.turn.step, Step::CombatDamage);
            assert_eq!(s.st.object(a).damage_marked, 0);
            s.pass_all();
        }
        assert_eq!(s.st.object(muted).damage_marked, 3);
        assert_eq!(
            s.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==muted)),
            0
        );
    }
}

#[test]
fn the_optional_draw_sets_a_rule_only_for_the_creature_that_paid() {
    let body = "T:Mode$ AttackerUnblocked | ValidCard$ Card.Self | Execute$ Study | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Study:DB$ Draw | Defined$ You | NumCards$ 2 | SubAbility$ Silence\nSVar:Silence:DB$ Effect | StaticAbilities$ Quiet | Duration$ UntilHostLeavesPlayOrEOT\nSVar:Quiet:Mode$ AssignNoCombatDamage | ValidCard$ Card.EffectSource";
    for accept in [false, true] {
        let mut sc = scenario(&[&guard("3/4", body)]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        let mut s = Script::new(sc.build());
        attack(&mut s, a);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("choice", |_, o| matches!(o, OptionDesc::Accept) == accept);
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            if accept { 2 } else { 0 }
        );
        assert_eq!(preview(&s, a), (Some(3), accept.then_some(0)));
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(s.st.player(B).life, if accept { 40 } else { 37 });
    }
}

#[test]
fn remembered_subject_of_two_rules() {
    let mut sc = scenario(&[&guard("0/4", "K:Defender")]);
    let a = sc.card(A, Zone::Battlefield, "Test Guard");
    let b = sc.card(A, Zone::Battlefield, "Test Guard");
    let license = sc.card(A, Zone::Hand, "Test License");
    sc.card(A, Zone::Hand, "Test Guard");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(license)).join(" ");
    assert!(
        text.contains("as though") && text.contains("this turn"),
        "{text}"
    );
    s.cast("Test License").target_object(b).pay().pass_all();
    assert_eq!(preview(&s, a), (Some(0), None));
    assert_eq!(preview(&s, b), (Some(0), Some(4)));
    assert_eq!(player_view(&s.st, A).hand[0].combat_damage_override, None);
    attack(&mut s, b);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 36);
}

#[test]
fn greater_comparison_is_live_and_only_for_your_creatures() {
    let rule = ALL
        .replace(
            "ValidCard$ Creature",
            "ValidCard$ Creature.powerLTtoughness+YouCtrl",
        )
        .replace("Test Weight", "Test Balance");
    let pump = "Name:Test Surge\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +5 | SpellDescription$ Text.\nOracle:Target creature gets +5/+0 until end of turn.";
    let mut sc = scenario(&[&guard("1/4", "K:Double Strike"), &rule, pump]);
    sc.card(A, Zone::Battlefield, "Test Balance");
    sc.card(A, Zone::Hand, "Test Surge");
    let a = sc.card(A, Zone::Battlefield, "Test Guard");
    let b = sc.card(B, Zone::Battlefield, "Test Fly");
    sc.tapped(b);
    let mut s = Script::new(sc.build());
    assert_eq!(preview(&s, a), (Some(1), Some(4)));
    assert_eq!(preview(&s, b), (Some(1), None));
    attack(&mut s, a);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 36);
    s.cast("Test Surge").target_object(a).pay().pass_all();
    assert_eq!(preview(&s, a), (Some(6), None));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 30);
}

#[test]
fn vigilant_enchanted_creature_only() {
    let aura = "Name:Test Post\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ CombatDamageToughness | ValidCard$ Creature.EnchantedBy+withVigilance\nOracle:Enchant creature\\nEnchanted creature assigns combat damage equal to its toughness rather than its power as long as it has vigilance.";
    for vigilant in [false, true] {
        let mut sc = scenario(&[&guard("1/5", "K:Vigilance"), aura]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        let b = sc.card(A, Zone::Battlefield, "Test Fly");
        let post = sc.card(B, Zone::Battlefield, "Test Post");
        sc.attach(post, if vigilant { a } else { b });
        let s = Script::new(sc.build());
        assert_eq!(preview(&s, a), (Some(1), vigilant.then_some(5)));
        assert_eq!(preview(&s, b), (Some(1), None));
    }
}

#[test]
fn unsupported_qualifiers_are_never_silently_dropped() {
    for bad in [
        "",
        " | ValidCard$ Creature.powerGTtoughness",
        " | ValidCard$ Card.IsRemembered",
        " | ValidCard$ Creature.EquippedBy+powerLTtoughness",
        " | ValidCard$ Card.Self | EffectZone$ Command",
        " | ValidCard$ Card.Self | Secondary$ Maybe",
    ] {
        let script = guard("2/3", &format!("S:Mode$ CombatDamageToughness{bad}"));
        assert!(!forge_test_blockers(&script).is_empty(), "{bad}");
    }
    assert!(
        !forge_test_blockers(
            &TEMP.replace("Card.IsRemembered | Secondary", "Card.Self | Secondary")
        )
        .is_empty()
    );
    assert!(
        !forge_test_blockers(&guard(
            "2/3",
            "S:Mode$ AssignNoCombatDamage | ValidCard$ Card.Self | Condition$ Metalcraft"
        ))
        .is_empty()
    );
}

fn exchange(action: &str) -> String {
    format!(
        "T:Mode$ AttackerUnblocked | ValidCard$ Card.Self | Execute$ Use | OptionalDecider$ You | TriggerDescription$ You may take this action. If you do, this creature assigns no combat damage this turn.\nSVar:Use:DB$ {action} | SubAbility$ Silence\nSVar:Silence:DB$ Effect | StaticAbilities$ Quiet | Duration$ UntilHostLeavesPlayOrEOT\nSVar:Quiet:Mode$ AssignNoCombatDamage | ValidCard$ Card.EffectSource"
    )
}

#[test]
fn exchanged_noncombat_damage_uses_power_and_acceptance_not_damage_events() {
    let body = format!(
        "{}\nSVar:X:Count$CardPower",
        exchange("DealDamage | ValidTgts$ Creature | NumDmg$ X")
    );
    for (power, shield) in [(2, false), (2, true), (0, false)] {
        let mut sc = scenario(&[&guard(&format!("{power}/7"), &body)]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        sc.card(A, Zone::Battlefield, "Test Weight");
        let b = sc.card(B, Zone::Battlefield, "Test Fly");
        sc.tapped(b);
        if shield {
            sc.counters(b, card_model::CounterKind::SHIELD, 1);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(a)).join(" ");
        assert!(
            text.contains("you may have this creature deal damage equal to its power"),
            "{text}"
        );
        attack(&mut s, a);
        s.target_object(b).pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("pay", |_, o| *o == OptionDesc::Accept);
        assert_eq!(preview(&s, a), (Some(power), Some(0)));
        assert_eq!(
            s.st.object(b).damage_marked,
            if shield { 0 } else { power as u32 }
        );
        assert_eq!(
            s.st.object(b).counters_of(card_model::CounterKind::SHIELD),
            0
        );
        s.pass_all();
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn an_impossible_destruction_cost_is_not_offered() {
    let body = exchange("Destroy | ValidTgts$ Artifact");
    let metal =
        "Name:Test Ore\nManaCost:2\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
    for indestructible in [true, false] {
        let mut sc = scenario(&[
            &guard("2/3", &body),
            &metal.replace(
                "K:Indestructible",
                if indestructible {
                    "K:Indestructible"
                } else {
                    ""
                },
            ),
        ]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        let b = sc.card(B, Zone::Battlefield, "Test Ore");
        let mut s = Script::new(sc.build());
        attack(&mut s, a);
        s.target_object(b).pass_all();
        assert_eq!(s.kind() == ChoiceKind::MayAbility, !indestructible);
        if !indestructible {
            s.pick("pay", |_, o| *o == OptionDesc::Accept);
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, if indestructible { 38 } else { 40 });
        assert_eq!(
            s.find(B, Zone::Graveyard, "Test Ore").is_some(),
            !indestructible
        );
    }
}

#[test]
fn an_ambiguous_damage_source_in_a_delayed_exchange_stays_blocked() {
    let delayed = "Name:Test Standoff\nManaCost:2\nTypes:Sorcery\nA:SP$ Effect | Triggers$ Option | SpellDescription$ Text.\nSVar:Option:Mode$ AttackerUnblocked | ValidCard$ Creature.YouCtrl | Execute$ Strike | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Strike:DB$ DealDamage | ValidTgts$ Creature | NumDmg$ X | SubAbility$ Binding\nSVar:X:TriggeredAttacker$CardPower\nSVar:Binding:DB$ Effect | RememberObjects$ TriggeredAttackerLKICopy | StaticAbilities$ Quiet | ForgetOnMoved$ Battlefield\nSVar:Quiet:Mode$ AssignNoCombatDamage | ValidCard$ Card.IsRemembered\nOracle:Text.";
    let gaps = forge_test_blockers(delayed);
    assert!(
        gaps.iter().any(|g| g.contains("payment by another object")),
        "{gaps:?}"
    );
}

// D-675. CR 609.4 applies only to this creature's assignment. An
// opposing Aura never gives its controller the attacking player's choice.
const ROUTE: &str = "Name:Test Route\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ Creature.EnchantedBy | Optional$ True | Description$ Text.\n\
Oracle:Enchant creature\\nEnchanted creature's controller may have it assign its combat damage as though it weren't blocked.";
const THROUGH: &str = "S:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ Card.Self | Optional$ True | Description$ Text.";

#[test]
fn assignment_can_bypass_a_blocker_but_the_blocker_still_assigns_normally() {
    for accept in [true, false] {
        let mut sc = scenario(&[&guard("2/4", "K:Vigilance"), ROUTE]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        let b = sc.card(B, Zone::Battlefield, "Test Fly");
        let aura = sc.card(B, Zone::Battlefield, "Test Route");
        sc.attach(aura, a);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(aura))
                .join(" ")
                .contains("Enchanted creature's controller may")
        );
        attack(&mut s, a);
        block(&mut s, b);
        s.pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::AssignAsUnblocked {
                attacker: a,
                has_destination: true
            }
        );
        assert_eq!(s.who(), A);
        let mut saved = load_json(&save_json(&s.st)).unwrap();
        let before = s.events.len();
        let answer = Response::Pick(vec![usize::from(!accept)]);
        let step = engine_core::step(&mut saved, answer.clone()).unwrap();
        s.respond(answer);
        assert_eq!(step.truth, s.events[before..]);
        assert_eq!(saved.state_hash(), s.st.state_hash());
        assert_eq!(s.st.player(B).life, if accept { 38 } else { 40 });
        assert_eq!(s.st.object(a).damage_marked, 1);
        assert_eq!(s.st.object(b).damage_marked, if accept { 0 } else { 2 });
        let attack = &s.st.combat.as_ref().unwrap().attackers[0];
        assert!(attack.blocked);
        assert_eq!(attack.blockers, [b]);
    }
}

#[test]
fn two_strikes_get_two_choices_even_after_the_only_blocker_dies() {
    let mut sc = scenario(&[&guard("3/4", &format!("K:Double Strike\n{THROUGH}"))]);
    let a = sc.card(A, Zone::Battlefield, "Test Guard");
    let b = sc.card(B, Zone::Battlefield, "Test Fly");
    let mut s = Script::new(sc.build());
    attack(&mut s, a);
    block(&mut s, b);
    s.pass_all()
        .pick("hit blocker", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(B, Zone::Graveyard, "Test Fly").is_some());
    s.pass_all()
        .pick("hit defender", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.object(a).damage_marked, 0);
}

#[test]
fn each_assignment_uses_current_source_and_subtype_conditions() {
    for (filter, source_attacks, human, granted) in [
        ("Creature.YouCtrl+nonHuman", false, false, true),
        ("Creature.YouCtrl+nonHuman", false, true, false),
        (
            "Creature.YouCtrl | IsPresent$ Card.Self+attacking",
            false,
            false,
            false,
        ),
        (
            "Creature.YouCtrl | IsPresent$ Card.Self+attacking",
            true,
            false,
            true,
        ),
    ] {
        let giver = format!(
            "Name:Test Guide\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nS:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ {filter} | Optional$ True | Description$ Text.\nOracle:Text."
        );
        let mut body = guard("2/5", "K:Vigilance");
        if human {
            body = body.replace("Creature Soldier", "Creature Human Soldier");
        }
        let mut sc = scenario(&[&giver, &body]);
        let a = sc.card(A, Zone::Battlefield, "Test Guard");
        let guide = sc.card(A, Zone::Battlefield, "Test Guide");
        let b = sc.card(B, Zone::Battlefield, "Test Fly");
        let mut s = Script::new(sc.build());
        s.pass_all().pick("first attacker", |_, o| {
            *o == OptionDesc::Attack {
                attacker: a,
                defender: B,
            }
        });
        if source_attacks {
            s.pick("second attacker", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: guide,
                    defender: B,
                }
            });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        block(&mut s, b);
        s.pass_all();
        if granted {
            assert_eq!(
                s.kind(),
                ChoiceKind::AssignAsUnblocked {
                    attacker: a,
                    has_destination: true
                }
            );
            s.pick("through", |_, o| *o == OptionDesc::Accept);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
        assert_eq!(
            s.st.player(B).life,
            40 - i32::from(granted) * 2 - i32::from(source_attacks)
        );
        assert_eq!(s.st.object(a).damage_marked, 1);
    }
}

#[test]
fn mandatory_or_conditional_as_unblocked_is_not_the_same_permission() {
    for changed in [
        THROUGH.replace("Optional$ True", "Optional$ False"),
        THROUGH.replace("Card.Self", "Creature.YouCtrl+Human"),
        format!("{THROUGH} | IsPresent$ Card.Self+untapped"),
        format!("{THROUGH} | ValidPlayer$ You"),
    ] {
        assert!(
            !forge_test_blockers(&guard("3/3", &changed)).is_empty(),
            "{changed}"
        );
    }
}
