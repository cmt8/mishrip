//! D-442. Invented scripts. See docs/rules-notes/d442-target-life.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::Seat,
    seat_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Thorn Fox\nManaCost:2 U\nTypes:Creature Fox\nPT:2/2\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const FROG: &str = "Name:Test Thorn Frog\nManaCost:2 R\nTypes:Creature Frog\nPT:2/2\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<4> | Description$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Thorn Bear\nManaCost:2 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const SPELL: &str = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CHAIN: &str = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SubAbility$ Again | SpellDescription$ Text.\n\
 SVar:Again:DB$ Tap | ValidTgts$ Creature.Blue\nOracle:Text.";
const CHARM: &str = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\n\
 A:SP$ Charm | Choices$ Blue,Red,Rest | CharmNum$ 2\n\
 SVar:Blue:DB$ Tap | ValidTgts$ Creature.Blue | SpellDescription$ Text.\n\
 SVar:Red:DB$ Tap | ValidTgts$ Creature.Red | SpellDescription$ Text.\n\
 SVar:Rest:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Gentle Touch\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const BONUS: &str = "Name:Test Gentle Touch\nManaCost:2 U\nTypes:Instant\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 2 | ValidTarget$ Creature.Blue\n\
 A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const VARIABLE: &str = "Name:Test Gentle Touch\nManaCost:X\nTypes:Instant\n\
 A:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const LIFE: &str = "Name:Test Gentle Touch\nManaCost:R UP\nTypes:Instant\n\
 A:SP$ Tap | Cost$ R UP PayLife<2> | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Thorn Stone\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Thorn Rod\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STILL: &str = "Name:Test Thorn Seal\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Thorn Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
const NAME: &str = "Test Gentle Touch";

fn setup(card: &str, life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, FROG, BEAR, ROCK, STILL, WAND, COPY, card], &[]),
        442,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, life);
    sc.card(A, Hand, NAME);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn targets(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn a_single_target_or_aura_needs_the_full_life_payment() {
    for spell in [SPELL, AURA] {
        for life in [2, 3, 5] {
            let mut sc = setup(spell, life);
            let fox = sc.card(B, Battlefield, "Test Thorn Fox");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(fox)).join(" ");
            assert!(text.contains("cost an additional 3 life to cast"), "{text}");
            assert_eq!(s.can_cast(NAME), life >= 3);
            if life == 5 {
                s.cast(NAME);
                assert_eq!(s.st.player(A).life, 5);
                s.target_object(fox).pay();
                assert_eq!(s.st.player(A).life, 2);
                assert_eq!(seat_view(&s.st, Seat::Spectator).players[0].life, 2);
                s.pass_all();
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
fn choosing_your_own_creature_or_using_an_ability_costs_no_life() {
    let mut sc = setup(SPELL, 9);
    let mine = sc.card(A, Battlefield, "Test Thorn Fox");
    let theirs = sc.card(B, Battlefield, "Test Thorn Fox");
    sc.card(A, Battlefield, "Test Thorn Seal");
    sc.card(A, Battlefield, "Test Thorn Rod");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(targets(&s), [mine]);
    s.target_object(mine).pay().pass_all();
    s.activate("Test Thorn Rod")
        .target_object(theirs)
        .pay()
        .pass_all();
    assert!(s.st.object(mine).tapped && s.st.object(theirs).tapped);
    assert_eq!(s.st.player(A).life, 9);
}

#[test]
fn two_target_words_can_share_one_payment_and_a_spell_copy_is_not_cast() {
    let mut sc = setup(CHAIN, 5);
    let fox = sc.card(B, Battlefield, "Test Thorn Fox");
    sc.card(C, Battlefield, "Test Thorn Frog");
    let free = sc.card(C, Battlefield, "Test Thorn Bear");
    sc.card(A, Hand, "Test Thorn Echo");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    // Spending 4 life on the Frog would leave the blue target unaffordable.
    assert_eq!(targets(&s), [fox, free]);
    s.target_object(fox);
    assert_eq!(targets(&s), [fox]);
    s.target_object(fox).pay();
    assert_eq!(s.st.player(A).life, 2);
    s.cast("Test Thorn Echo")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.st.object(fox).tapped);
    assert_eq!(s.st.player(A).life, 2);
}

#[test]
fn one_group_requires_distinct_targets_and_two_permanents_add_their_prices() {
    for life in [6, 8] {
        let mut sc = setup(PAIR, life);
        let fox = sc.card(B, Battlefield, "Test Thorn Fox");
        let frog = sc.card(C, Battlefield, "Test Thorn Frog");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), life >= 7);
        if life == 8 {
            s.cast(NAME).target_object(fox);
            assert_eq!(targets(&s), [frog]);
            s.target_object(frog).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

#[test]
fn variable_groups_bound_x_and_leave_a_complete_path_after_every_choice() {
    let mut sc = setup(VARIABLE, 5);
    let fox = sc.card(B, Battlefield, "Test Thorn Fox");
    sc.card(C, Battlefield, "Test Thorn Frog");
    let bear = sc.card(C, Battlefield, "Test Thorn Bear");
    sc.cards(A, Battlefield, &["Island"; 3]);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(hash, s.st.state_hash());
    s.x(2).target_object(fox);
    assert_eq!(targets(&s), [bear]);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        g.target_object(bear);
        assert_eq!(g.st.player(A).life, 5);
        g.pay().pass_all();
        assert_eq!(g.st.player(A).life, 2);
        assert!(g.st.object(fox).tapped && g.st.object(bear).tapped);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    assert_eq!(&s.events[mark..], restored.events);
}

#[test]
fn target_reduction_and_target_charge_must_fit_the_same_assignment() {
    for life in [2, 5] {
        let mut sc = setup(BONUS, life);
        let fox = sc.card(B, Battlefield, "Test Thorn Fox");
        sc.card(C, Battlefield, "Test Thorn Frog");
        let bear = sc.card(C, Battlefield, "Test Thorn Bear");
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), life >= 3);
        if life == 5 {
            s.cast(NAME);
            assert_eq!(targets(&s), [fox, bear]);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            s.target_object(bear);
            assert_eq!(targets(&s), [fox]);
            s.target_object(fox);
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut restored] {
                g.pay().pass_all();
                assert_eq!(g.st.player(A).life, 2);
            }
            assert_eq!(s.st.state_hash(), restored.st.state_hash());
        }
    }
}

#[test]
fn modes_must_be_payable_together() {
    let mut sc = setup(CHARM, 5);
    let fox = sc.card(B, Battlefield, "Test Thorn Fox");
    sc.card(C, Battlefield, "Test Thorn Frog");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.options().len(), 3);
    s.pick("blue", |_, o| matches!(o, OptionDesc::Mode { index: 0 }));
    assert_eq!(s.options(), [OptionDesc::Mode { index: 2 }]);
    s.respond(Response::Pick(vec![0]))
        .target_object(fox)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 3);
}

#[test]
fn phyrexian_mana_additional_cost_and_mana_ability_share_a_life_budget() {
    for (life, island, can_cast) in [
        (5, true, false),
        (7, false, false),
        (7, true, true),
        (9, false, true),
    ] {
        let mut sc = setup(LIFE, life);
        let fox = sc.card(B, Battlefield, "Test Thorn Fox");
        sc.card(A, Battlefield, "Test Thorn Stone");
        if island {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), can_cast);
        if can_cast {
            s.cast(NAME);
            assert_eq!(targets(&s), [fox]);
            s.target_object(fox).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
            assert!(
                s.events
                    .iter()
                    .any(|e| matches!(e, Event::TargetsChosen { .. }))
            );
        }
    }
}

#[test]
fn unsupported_tax_scopes_stay_blocked() {
    for bad in [
        FOX.replace("Type$ Spell", "Type$ Ability"),
        FOX.replace("Card.Self", "Creature"),
        FOX.replace("Player.Opponent", "You"),
        FOX.replace("PayLife<3>", "PayLife<X>"),
        FOX.replace("PayLife<3>", "PayLife<0>"),
        FOX.replace("PayLife<3>", "PayLife<3> 1"),
        FOX.replace("Type$ Spell", "Type$ Spell | Amount$ 2"),
        FOX.replace("Type$ Spell", "Type$ Spell | EffectZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn the_ability_can_be_removed_and_an_entrant_supplies_its_own_power() {
    let taxed = "Name:Test Thorn Anchor\nManaCost:3 U\nTypes:Creature Fish\nPT:5/4\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<2> | Description$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ Hit | TriggerDescription$ Text.\n\
 SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Power\nSVar:Power:TriggeredCard$CardPower\nOracle:Text.";
    let little =
        "Name:Test Thorn Minnow\nManaCost:0\nTypes:Creature Fish\nPT:1/1\nK:Flash\nOracle:Flash";
    let mute = "Name:Test Thorn Fog\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    for muted in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[taxed, little, mute, SPELL], &[]),
            442,
        );
        sc.turn(B, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.life(A, 1);
        let source = sc.card(B, Battlefield, "Test Thorn Anchor");
        sc.card(B, Hand, "Test Thorn Minnow");
        sc.card(A, Hand, NAME);
        if muted {
            sc.card(B, Battlefield, "Test Thorn Fog");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("that creature's power"), "{text}");
        s.pass();
        assert_eq!(s.can_cast(NAME), muted);
        if muted {
            s.cast(NAME).target_object(source).pay().pass_all();
            assert!(s.st.object(source).tapped);
        } else {
            s.pass().cast("Test Thorn Minnow").pay().pass_all();
            s.target_player(B).pass_all();
            assert_eq!(s.st.player(B).life, 39);
        }
    }
}

#[test]
fn entwine_is_offered_only_when_both_targets_are_affordable() {
    let text = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nK:Entwine:1\n\
 A:SP$ Charm | Choices$ Red,Blue\n\
 SVar:Red:DB$ Tap | ValidTgts$ Creature.Red | SpellDescription$ Text.\n\
 SVar:Blue:DB$ Tap | ValidTgts$ Creature.Blue | SpellDescription$ Text.\nOracle:Text.";
    for life in [5, 8] {
        let mut sc = setup(text, life);
        let fox = sc.card(B, Battlefield, "Test Thorn Fox");
        let frog = sc.card(C, Battlefield, "Test Thorn Frog");
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if life == 8 {
            s.pick("both", |_, o| matches!(o, OptionDesc::PayCost { .. }))
                .target_object(frog);
        } else {
            assert_eq!(s.kind(), ChoiceKind::ChooseModes);
            s.pick("blue", |_, o| matches!(o, OptionDesc::Mode { index: 1 }));
        }
        s.target_object(fox).pay().pass_all();
        assert_eq!(s.st.player(A).life, if life == 8 { 1 } else { 2 });
    }
}

#[test]
fn the_promised_gift_branch_can_supply_an_affordable_target() {
    let gift = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nK:Gift\n\
 SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card\n\
 A:SP$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Hand | TargetMin$ M | TargetMax$ M | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | ValidTgts$ Permanent.nonLand+OppCtrl | Origin$ Battlefield | Destination$ Hand | TargetMin$ N | TargetMax$ N\n\
 SVar:M:Count$PromisedGift.0.1\nSVar:N:Count$PromisedGift.1.0\nOracle:Text.";
    let mut sc = setup(gift, 2);
    sc.card(B, Battlefield, "Test Thorn Fox");
    let rod = sc.card(B, Battlefield, "Test Thorn Rod");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(!s.options().contains(&OptionDesc::Decline));
    s.pick("promise", |_, o| {
        matches!(o, OptionDesc::Player { player: C })
    });
    assert_eq!(targets(&s), [rod]);
    s.target_object(rod).pay().pass_all();
    assert!(s.find(B, Hand, "Test Thorn Rod").is_some());
    assert_eq!(s.st.player(A).life, 2);
}

#[test]
fn distinct_instances_on_one_permanent_each_increase_the_cost() {
    let double=FOX.replace("Test Thorn Fox","Test Gentle Touch")
        .replace("Oracle:Text.","S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Opponent | Type$ Spell | Cost$ PayLife<2> | Description$ Text.\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&double, &SPELL.replace(NAME, "Test Cool Breeze")], &[]),
        442,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Cool Breeze");
    sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Cool Breeze").target(NAME).pay().pass_all();
    assert_eq!(s.st.player(A).life, 35);
}

#[test]
fn spree_subsets_yield_only_when_both_the_targets_and_mode_costs_are_payable() {
    let card = "Name:Test Gentle Touch\nManaCost:0\nTypes:Instant\nK:Spree\n\
        A:SP$ Charm | Choices$ Blue,Red | MinCharmNum$ 1 | CharmNum$ 2\n\
        SVar:Blue:DB$ Tap | ModeCost$ 1 | ValidTgts$ Creature.Blue | SpellDescription$ Text.\n\
        SVar:Red:DB$ Tap | ModeCost$ 1 | ValidTgts$ Creature.Red | SpellDescription$ Text.\nOracle:Text.";
    for (life, lands, singles, both) in [
        (2, 2, 0, false),
        (5, 0, 0, false),
        (5, 2, 2, false),
        (8, 1, 2, false),
        (8, 2, 2, true),
    ] {
        let mut sc = setup(card, life);
        let fox = sc.card(B, Battlefield, "Test Thorn Fox");
        let frog = sc.card(C, Battlefield, "Test Thorn Frog");
        for _ in 0..lands {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), singles > 0, "{life} life, {lands} lands");
        if singles == 0 {
            continue;
        }
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::ChooseModes);
        assert_eq!(s.options().len(), singles + usize::from(both));
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::Spree{modes,..} if modes.as_slice()==[0,1])),
            both
        );
        s.pick("affordable subset", |_,o|matches!(o, OptionDesc::Spree {modes,..} if modes.as_slice()==if both {&[0,1][..]} else {&[0][..]}));
        s.target_object(fox);
        if both {
            s.target_object(frog);
        }
        s.pay().pass_all();
        assert_eq!(s.st.player(A).life, life - if both { 7 } else { 3 });
        assert!(s.st.object(fox).tapped);
        assert_eq!(s.st.object(frog).tapped, both);
    }
}
