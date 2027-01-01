//! D-130 — CR 118, 601.2h, 602.2b, 701.13a. See docs/rules-notes/d130-exile-costs.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const ELF: &str = "Name:Test Archive Elf\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:Text.";
const GOLEM: &str =
    "Name:Test Archive Golem\nManaCost:2\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:Text.";
const STONE: &str = "Name:Test Archive Stone\nManaCost:1\nTypes:Artifact\nOracle:Text.";

fn scenario(defs: &[&str]) -> Scenario {
    let mut cards = vec![ELF, GOLEM, STONE];
    cards.extend(defs);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        13,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn candidates(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Card { card } => *card,
            _ => panic!("unexpected {o:?}"),
        })
        .collect()
}
fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility {source,..} if *source==id))
}

const STUDY: &str = "Name:Test Archive Study\nManaCost:G\nTypes:Sorcery\n\
    A:SP$ Draw | Cost$ G ExileFromGrave<2/Artifact;Creature/artifact or creature cards> | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";

// CR 118.3, 601.2c, 601.2g–i. The two alternatives overlap. Each qualifying
// card is offered once, from the caster's graveyard only, and moved before cast.
#[test]
fn graveyard_cost_is_selected_after_targets_and_before_cast() {
    let make = || {
        let mut sc = scenario(&[STUDY]);
        sc.card(P, Battlefield, "Forest");
        sc.cards(P, Graveyard, &["Test Archive Golem", "Forest"]);
        sc.card(Q, Graveyard, "Test Archive Elf");
        sc.card(P, Hand, "Test Archive Study");
        sc
    };
    assert!(!Script::new(make().build()).can_cast("Test Archive Study"));
    let mut sc = make();
    sc.cards(P, Graveyard, &["Test Archive Elf", "Test Archive Stone"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Study").target_player(Q).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(
        candidates(&s)
            .iter()
            .map(|id| s.name(*id))
            .collect::<Vec<_>>(),
        [
            "Test Archive Golem",
            "Test Archive Elf",
            "Test Archive Stone"
        ]
    );
    let hash = s.st.state_hash();
    for invalid in [vec![0], vec![1, 1], vec![0, 3]] {
        assert!(engine_core::step(&mut s.st, Response::Pick(invalid)).is_err());
        assert_eq!(s.st.state_hash(), hash);
    }
    let mut restored = load_json(&save_json(&s.st)).unwrap();
    let pick = Response::Pick(vec![0, 2]);
    let replay = engine_core::step(&mut restored, pick.clone()).unwrap();
    let start = s.events.len();
    s.respond(pick);
    assert_eq!(s.st.state_hash(), restored.state_hash());
    assert_eq!(replay.truth, s.events[start..]);
    assert!(s.find(P, Exile, "Test Archive Golem").is_some());
    assert!(s.find(P, Exile, "Test Archive Stone").is_some());
    assert!(s.find(Q, Graveyard, "Test Archive Elf").is_some());
    assert!(s.find(P, Graveyard, "Test Archive Elf").is_some());
    let cast = s
        .events
        .iter()
        .position(|e| matches!(e, Event::SpellCast { .. }))
        .unwrap();
    assert_eq!(
        s.events[..cast]
            .iter()
            .filter(|e| matches!(e, Event::ZoneChange { to: Exile, .. }))
            .count(),
        2
    );
    s.pass_all();
    assert_eq!(s.st.zones.hands[Q.index()].len(), 2);
}

// CR 601.2a, 118.9d. A spell in the graveyard can't be counted toward the
// additional cost of casting itself. It can be cast once another card exists.
#[test]
fn flashback_cannot_exile_the_spell_to_pay_for_itself() {
    let echo = "Name:Test Archive Echo\nManaCost:G\nTypes:Instant\nK:Flashback:G\n\
        A:SP$ GainLife | Cost$ G ExileFromGrave<1/Card> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let make = || {
        let mut sc = scenario(&[echo]);
        sc.card(P, Battlefield, "Forest");
        sc.card(P, Graveyard, "Test Archive Echo");
        sc
    };
    assert!(!Script::new(make().build()).can_cast_with("Test Archive Echo"));
    let mut sc = make();
    let id = sc.card(P, Graveyard, "Test Archive Stone");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Archive Echo").pay();
    assert_eq!(candidates(&s), [id]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P, Exile, "Test Archive Stone").is_some());
    assert!(s.find(P, Exile, "Test Archive Echo").is_none());
    s.pass_all();
    assert_eq!(s.st.player(P).life, 42);
    assert!(s.find(P, Exile, "Test Archive Echo").is_some());
}

// CR 602.2a–b, 113.6. "Another" excludes only this object. An ability on a
// card in the graveyard can be paid with another copy of that same card.
#[test]
fn another_is_relative_to_the_graveyard_source() {
    let spirit = "Name:Test Archive Spirit\nManaCost:G\nTypes:Creature Spirit\nPT:2/1\n\
        A:AB$ ChangeZone | Cost$ ExileFromGrave<1/Creature.Other/another creature card> | Origin$ Graveyard | Destination$ Hand | Defined$ Self | ActivationZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
    let make = || {
        let mut sc = scenario(&[spirit]);
        let first = sc.card(P, Graveyard, "Test Archive Spirit");
        (sc, first)
    };
    let (sc, id) = make();
    assert!(!can_activate(&Script::new(sc.build()), id));
    let (mut sc, id) = make();
    let other = sc.card(P, Graveyard, "Test Archive Spirit");
    let mut s = Script::new(sc.build());
    s.pick(
        "first spirit",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id),
    );
    assert_eq!(candidates(&s), [other]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(P, Hand, "Test Archive Spirit").is_some());
    assert!(s.find(P, Exile, "Test Archive Spirit").is_some());
}

// CR 601.2g–h. Tapping a permanent for mana can leave it available for
// exile. Sacrificing that permanent for mana cannot.
#[test]
fn exile_this_permanent_reserves_the_source_without_sacrificing_it() {
    for (mana_cost, can_pay) in [("T", true), ("Sac<1/CARDNAME>", false)] {
        let idol = format!(
            "Name:Test Archive Idol\nManaCost:1\nTypes:Artifact\n\
            A:AB$ Mana | Cost$ {mana_cost} | Produced$ G | SpellDescription$ Text.\n\
            A:AB$ Draw | Cost$ G Exile<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scenario(&[&idol]);
        let id = sc.card(P, Battlefield, "Test Archive Idol");
        let mut s = Script::new(sc.build());
        assert_eq!(can_activate(&s, id), can_pay);
        if can_pay {
            s.activate("Test Archive Idol").pay();
            assert!(s.find(P, Exile, "Test Archive Idol").is_some());
            assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
            s.pass_all();
            assert_eq!(s.st.zones.hands[P.index()].len(), 1);
        }
    }
}

// CR 118.3, 601.2g–h. Keep a matching permanent through mana payment.
// This is a choice the controller makes, not a target or a sacrifice.
#[test]
fn chosen_permanents_must_still_be_there_after_making_mana() {
    let rite = "Name:Test Archive Rite\nManaCost:G\nTypes:Sorcery\n\
        A:SP$ Draw | Cost$ G Exile<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let moss = "Name:Test Archive Moss\nManaCost:G\nTypes:Creature Plant\nPT:1/1\n\
        A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
    let make = || {
        let mut sc = scenario(&[rite, moss]);
        sc.card(P, Hand, "Test Archive Rite");
        sc.card(Q, Battlefield, "Test Archive Elf");
        sc.card(P, Battlefield, "Test Archive Moss");
        sc
    };
    assert!(!Script::new(make().build()).can_cast("Test Archive Rite"));
    let mut sc = make();
    sc.card(P, Battlefield, "Test Archive Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Rite").pay();
    assert_eq!(s.kind(), ChoiceKind::ExilePermanents);
    assert_eq!(
        candidates(&s),
        [s.find(P, Battlefield, "Test Archive Elf").unwrap()]
    );
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
    assert!(s.find(P, Graveyard, "Test Archive Moss").is_some());
    assert!(s.find(P, Exile, "Test Archive Elf").is_some());
    assert!(s.find(Q, Battlefield, "Test Archive Elf").is_some());
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
}

// CR 118.9d. Exile costs from different zones do not overwrite each other.
#[test]
fn additional_and_alternative_exile_costs_both_apply() {
    let rite = "Name:Test Archive Borrow\nManaCost:4 G\nTypes:Sorcery\n\
        S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ ExileFromHand<1/Card.Green+Other> | Description$ Text.\n\
        A:SP$ Draw | Cost$ 4 G ExileFromGrave<1/Artifact> | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[rite]);
    sc.card(P, Hand, "Test Archive Borrow");
    let hand = sc.card(P, Hand, "Test Archive Elf");
    let grave = sc.card(P, Graveyard, "Test Archive Stone");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Archive Borrow"));
    s.cast_with("Test Archive Borrow");
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    assert_eq!(candidates(&s), [hand]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(candidates(&s), [grave]);
    assert!(s.find(P, Hand, "Test Archive Elf").is_some());
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P, Exile, "Test Archive Elf").is_some());
    assert!(s.find(P, Exile, "Test Archive Stone").is_some());
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 2);
}

// CR 118.12. A triggered ability's payment is optional, uses the payer's
// cards, and isn't even offered if the required card is missing.
#[test]
fn optional_graveyard_payment_is_checked_at_resolution() {
    let egg = "Name:Test Archive Egg\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDraw | TriggerDescription$ Text.\n\
        SVar:TrigDraw:AB$ Draw | Cost$ ExileFromGrave<1/Creature> | Defined$ You | NumCards$ 1\nOracle:Text.";
    for pay in [None, Some(true), Some(false)] {
        let mut sc = scenario(&[egg]);
        sc.card(P, Hand, "Test Archive Egg");
        sc.card(Q, Graveyard, "Test Archive Elf");
        if pay.is_some() {
            sc.card(P, Graveyard, "Test Archive Golem");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Archive Egg").pass_all().pass_all();
        if let Some(accept) = pay {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            s.pick("answer", |_, o| {
                if accept {
                    *o == OptionDesc::Accept
                } else {
                    *o == OptionDesc::Decline
                }
            });
            if accept {
                assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
                s.respond(Response::Pick(vec![0]));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.zones.hands[P.index()].len(),
            usize::from(pay == Some(true))
        );
        assert_eq!(
            s.find(P, Exile, "Test Archive Golem").is_some(),
            pay == Some(true)
        );
    }
}

#[test]
fn unsupported_exile_costs_stay_blocked() {
    for bad in [
        "ExileFromGrave<1/Card.TopGraveyardCreature>",
        "ExileFromGrave<2/All>",
        "ExileFromGrave<X/Card>",
        "ExileFromGrave<1/Card> ExileFromGrave<1/Card>",
        "ExileFromGrave<0/Card>",
        "Discard<1/Card> ExileFromHand<1/Card>",
        "Exile<1/CARDNAME> Sac<1/CARDNAME>",
        "Exile<1/CARDNAME> Exile<1/CARDNAME>",
        "Exile<1/Creature> Sac<1/Creature>",
        "Exile<1/Creature.OppCtrl>",
        "Exile<1/Creature> Return<1/Creature>",
    ] {
        let card = format!(
            "Name:Test Archive Caution\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ {bad} | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text."
        );
        assert!(!forge_test_blockers(&card).is_empty(), "{bad}");
    }
}

// D-1660. This fixed graveyard payment is supported for mana
// abilities too. Mana appears only once the selected card leaves.
#[test]
fn activating_a_mana_ability_spends_a_card_from_its_controllers_graveyard() {
    use engine_core::mana::ManaType::Green;
    let rock = "Name:Test Archive Rock\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T ExileFromGrave<1/Card> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
    for n in [0, 2] {
        let mut sc = scenario(&[rock]);
        let src = sc.card(P, Battlefield, "Test Archive Rock");
        sc.card(Q, Graveyard, "Test Archive Elf");
        let ours = sc.cards(
            P,
            Graveyard,
            &["Test Archive Golem", "Test Archive Stone"][..n],
        );
        let mut s = Script::new(sc.build());
        if n == 0 {
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==src)));
            continue;
        }
        s.tap("Test Archive Rock", Green);
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(candidates(&s), ours);
        assert_eq!(s.st.player(P).mana_pool.total(), 0);
        s.respond(Response::Pick(vec![1]));
        assert!(s.st.object(src).tapped);
        assert!(s.find(P, Exile, "Test Archive Stone").is_some());
        assert!(s.find(P, Graveyard, "Test Archive Golem").is_some());
        assert!(s.find(Q, Graveyard, "Test Archive Elf").is_some());
        assert_eq!(s.st.player(P).mana_pool.amounts[Green.index()], 1);
    }
}

#[test]
fn a_mana_ability_cannot_silently_skip_a_card_payment() {
    for cost in [
        "ExileFromGrave<1/Creature>",
        "ExileFromHand<1/Card>",
        "Exile<1/CARDNAME>",
        "Exile<1/Artifact>",
        "Return<1/Creature>",
    ] {
        let card = format!(
            "Name:Test Archive Rock\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T {cost} | Produced$ G | SpellDescription$ Text.\nOracle:Text."
        );
        assert!(
            forge_test_blockers(&card).iter().any(|b| b == "Mana:cost"),
            "{cost}"
        );
    }
}

// CR 601.2f–h, 608.3. The explicit permanent spell describes the entire
// cost. The creature enters normally and keeps its graveyard ability.
#[test]
fn explicit_permanent_spell_pays_its_additional_cost() {
    let scout = "Name:Test Archive Scout\nManaCost:G\nTypes:Creature Scout\nPT:3/3\n\
        A:SP$ PermanentCreature | Cost$ G ExileFromGrave<1/Creature>\n\
        A:AB$ Draw | Cost$ ExileFromGrave<1/CARDNAME> | NumCards$ 1 | ActivationZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
    let make = || {
        let mut sc = scenario(&[scout]);
        sc.card(P, Hand, "Test Archive Scout");
        sc.card(P, Battlefield, "Forest");
        sc
    };
    assert!(!Script::new(make().build()).can_cast("Test Archive Scout"));
    let mut sc = make();
    sc.card(P, Graveyard, "Test Archive Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Scout").pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P, Exile, "Test Archive Elf").is_some());
    assert!(s.find(P, Battlefield, "Test Archive Scout").is_none());
    s.pass_all();
    assert!(s.find(P, Battlefield, "Test Archive Scout").is_some());
}

// CR 118.3. Tapping others for a permanent spell is possible only if
// they aren't used up by its mana payment, including for a noncreature.
#[test]
fn noncreature_spell_needs_the_printed_mana_and_the_extra_tap() {
    let door = "Name:Test Archive Door\nManaCost:G\nTypes:Artifact\n\
        A:SP$ PermanentNoncreature | Cost$ G tapXType<1/Land>\nOracle:Text.";
    let make = || {
        let mut sc = scenario(&[door]);
        sc.card(P, Hand, "Test Archive Door");
        sc.card(P, Battlefield, "Forest");
        sc
    };
    assert!(!Script::new(make().build()).can_cast("Test Archive Door"));
    let mut sc = make();
    sc.card(P, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Door").pay();
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(candidates(&s).len(), 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(P, Battlefield, "Test Archive Door").is_some());
    for bad in [
        door.replace("PermanentNoncreature", "PermanentCreature"),
        door.replace("Cost$ G", "Cost$ U"),
        door.replace("Cost$ G", "SetPower$ 5 | Cost$ G"),
        door.replace("Cost$ G", "Cost$ G | Cost$ G"),
        door.replace("Oracle:", "A:SP$ PermanentNoncreature | Cost$ G\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 107.3a, 118.4, 601.2b. Announce X first. Its maximum is the
// matching cards, even if there is no X in the printed mana cost.
#[test]
fn exiling_x_cards_bounds_the_announcement_and_sets_the_effect() {
    let burst = "Name:Test Archive Burst\nManaCost:G\nTypes:Instant\n\
        A:SP$ DealDamage | Cost$ G ExileFromGrave<X/Creature> | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    for x in 0..=2 {
        let mut sc = scenario(&[burst]);
        sc.card(P, Battlefield, "Forest");
        sc.card(P, Hand, "Test Archive Burst");
        sc.cards(
            P,
            Graveyard,
            &[
                "Test Archive Elf",
                "Test Archive Stone",
                "Test Archive Golem",
            ],
        );
        sc.card(Q, Graveyard, "Test Archive Elf");
        let mut s = Script::new(sc.build());
        s.cast("Test Archive Burst");
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.x(x).target_player(Q).pay();
        if x > 0 {
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(candidates(&s).len(), 2);
            s.respond(Response::Pick((0..x as usize).collect()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.graveyards[P.index()].len(), 3 - x as usize);
        s.pass_all();
        assert_eq!(s.st.player(Q).life, 40 - x as i32);
    }
    let bad = burst.replace("Count$xPaid", "Count$Valid Creature");
    assert!(!forge_test_blockers(&bad).is_empty());
}

// CR 118.1, 118.12. Paying by exiling the entire graveyard doesn't require
// a card in it. The choice whether to pay still belongs to the player.
#[test]
fn exile_all_needs_no_card_choice_even_when_empty() {
    let gift = "Name:Test Archive Gift\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDraw | TriggerDescription$ Text.\n\
        SVar:TrigDraw:AB$ Draw | Cost$ ExileFromGrave<1/All> | Defined$ You | NumCards$ 1\nOracle:Text.";
    for n in [0, 3] {
        let mut sc = scenario(&[gift]);
        sc.card(P, Hand, "Test Archive Gift");
        for _ in 0..n {
            sc.card(P, Graveyard, "Test Archive Golem");
        }
        sc.card(Q, Graveyard, "Test Archive Elf");
        let mut s = Script::new(sc.build());
        s.cast("Test Archive Gift").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("pay", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.graveyards[P.index()].is_empty());
        assert_eq!(s.st.zones.graveyards[Q.index()].len(), 1);
        assert_eq!(s.st.zones.hands[P.index()].len(), 1);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::ZoneChange {
                    from: Graveyard,
                    to: Exile,
                    ..
                }
            )),
            n
        );
    }
}

// CR 118.12. When paying to keep a spell, its controller uses their own
// graveyard. The counterspell's controller keeps theirs.
#[test]
fn unless_cost_exiles_the_payers_graveyard() {
    let counter = "Name:Test Archive Denial\nManaCost:G\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ ExileFromGrave<1/All> | SpellDescription$ Text.\nOracle:Text.";
    let cat = forge_test_catalog(&[counter], &[]);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Archive Denial").unwrap())),
        ["Counter target spell unless its controller exiles all cards from their graveyard."]
    );
    let mut sc = scenario(&[counter]);
    sc.card(P, Battlefield, "Forest");
    sc.card(Q, Battlefield, "Forest");
    sc.card(P, Hand, "Test Archive Elf");
    sc.card(Q, Hand, "Test Archive Denial");
    sc.card(P, Graveyard, "Test Archive Golem");
    sc.card(Q, Graveyard, "Test Archive Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Elf").pay().pass();
    s.cast("Test Archive Denial")
        .target("Test Archive Elf")
        .pay()
        .pass_all();
    assert_eq!(s.who(), P);
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(P, Exile, "Test Archive Golem").is_some());
    assert!(s.find(Q, Graveyard, "Test Archive Stone").is_some());
    s.pass_all();
    assert!(s.find(P, Battlefield, "Test Archive Elf").is_some());
}
