//! D-195. CR 121.2, 504.1, 601.2b–f, 608.2b,h.
//! Invented scripts. See docs/rules-notes/d195-draws-and-hand-counts.md.
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

const READ: &str = "Name:Test Mist Read\nManaCost:0\nTypes:Instant\n\
    A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const GIFT: &str = "Name:Test Mist Gift\nManaCost:0\nTypes:Instant\n\
    A:SP$ Draw | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Target player draws a card.";
const HERO: &str =
    "Name:Test Mist Hero\nManaCost:1\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";

fn scene(cards: &[&str]) -> Scenario {
    let mut scripts = vec![READ, GIFT, HERO];
    scripts.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        195,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 15);
    }
    sc
}

fn watcher(first: &str) -> String {
    format!(
        "Name:Test Mist Watch\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ Drawn | ValidCard$ Card.OppOwn | FirstCardInDrawStep$ {first} | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text."
    )
}

#[test]
fn cr_504_1_the_first_draw_of_the_draw_step_is_not_the_first_draw_of_the_turn() {
    for first in [true, false] {
        let watch = watcher(if first { "True" } else { "False" });
        let mut sc = scene(&[&watch]);
        sc.turn(Q, Step::Upkeep);
        sc.card(P, Zone::Battlefield, "Test Mist Watch");
        sc.cards(Q, Zone::Hand, &["Test Mist Read"; 2]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Read").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!first));
        if !first {
            s.pass_all();
        }
        assert_eq!(s.st.player(Q).drawn_this_turn, 1);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.player(Q).drawn_this_turn, 2);
        assert_eq!(s.st.stack.len(), usize::from(first));
        if first {
            s.pass_all();
        }
        assert_eq!(s.st.player(P).life, 41);
        let mut restored = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut restored] {
            game.cast("Test Mist Read").pay().pass_all();
            assert_eq!(game.st.stack.len(), usize::from(!first));
            if !first {
                game.pass_all();
            }
            assert_eq!(game.st.player(P).life, if first { 41 } else { 42 });
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn cr_121_2_other_players_draw_steps_and_cards_put_into_the_hand() {
    let put = "Name:Test Mist Return\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
    for first in [false, true] {
        let watch = watcher(if first { "True" } else { "False" });
        let mut sc = scene(&[&watch, put]);
        sc.turn(P, Step::Draw);
        sc.card(P, Zone::Battlefield, "Test Mist Watch");
        sc.card(P, Zone::Hand, "Test Mist Gift");
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Gift").target_player(Q).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!first));
        let mut sc = scene(&[&watch, put]);
        sc.turn(Q, Step::Draw);
        sc.card(P, Zone::Battlefield, "Test Mist Watch");
        let id = sc.card(Q, Zone::Graveyard, "Test Mist Hero");
        sc.cards(Q, Zone::Hand, &["Test Mist Return", "Test Mist Read"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Return")
            .target_object(id)
            .pay()
            .pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Mist Read").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(first));
    }
}

const RITUAL: &str = "Name:Test Mist Ritual\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Y GE1.2.1 | Choices$ Heat,Gift | AdditionalDescription$ If you control a commander as you cast this spell, you may choose both.\n\
    SVar:Heat:DB$ Mana | Defined$ You | ValidTgts$ Opponent | Produced$ R | Amount$ N | SpellDescription$ Text.\n\
    SVar:Gift:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\n\
    SVar:Y:Count$Valid Card.IsCommander+YouCtrl\nSVar:N:TargetedPlayer$CardsInHand\n\
    Oracle:Choose one. If you control a commander as you cast this spell, you may choose both instead.\\n• Add {R} for each card in target opponent's hand.\\n• You gain 3 life.";

#[test]
fn cr_601_2b_608_2h_the_target_supplies_the_count_but_the_caster_gets_the_mana() {
    for leader in [false, true] {
        let mut sc = scene(&[RITUAL]);
        if leader {
            sc.commander(P, Zone::Battlefield, "Test Mist Hero");
        }
        sc.card(P, Zone::Hand, "Test Mist Ritual");
        sc.cards(Q, Zone::Hand, &["Forest", "Forest", "Test Mist Gift"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Ritual");
        assert_eq!(s.kind(), ChoiceKind::ChooseModes);
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: 1,
                max: if leader { 2 } else { 1 }
            }
        );
        s.respond(Response::Pick(if leader { vec![0, 1] } else { vec![0] }));
        assert_eq!(s.options().len(), 1);
        s.target_player(Q).pay().pass();
        s.cast("Test Mist Gift")
            .target_player(P)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(P).mana_pool.amounts[ManaType::Red.index()], 2);
        assert_eq!(s.st.player(Q).mana_pool.amounts[ManaType::Red.index()], 0);
        assert_eq!(s.st.player(P).life, if leader { 43 } else { 40 });
    }
}

#[test]
fn targeted_hand_count_on_a_trigger_and_draw() {
    let scroll = "Name:Test Mist Scroll\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | ValidTgts$ Opponent | Defined$ You | LifeAmount$ N\nSVar:N:TargetedPlayer$CardsInHand\nOracle:Text.";
    let read = "Name:Test Mist Copy\nManaCost:0\nTypes:Instant\n\
        A:SP$ Draw | Defined$ You | ValidTgts$ Player | NumCards$ X | SpellDescription$ Text.\n\
        SVar:X:TargetedPlayer$CardsInHand\nOracle:Text.";
    let mut sc = scene(&[scroll, read]);
    sc.cards(P, Zone::Hand, &["Test Mist Scroll", "Test Mist Copy"]);
    sc.cards(Q, Zone::Hand, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Scroll")
        .pay()
        .pass_all()
        .target_player(Q)
        .pass_all();
    assert_eq!(s.st.player(P).life, 43);
    assert_eq!(s.st.player(Q).life, 40);
    s.cast("Test Mist Copy").target_player(Q).pay().pass_all();
    assert_eq!(s.st.player(P).drawn_this_turn, 3);
    assert_eq!(s.st.player(Q).drawn_this_turn, 0);
}

#[test]
fn cr_602_2b_inline_reduction_counts_only_your_legendary_creatures() {
    let leaf = "Name:Test Mist Leaf\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mill | Cost$ 2 U Discard<1/CARDNAME> | ActivationZone$ Hand | NumCards$ 1 | Defined$ You | ReduceCost$ Count$Valid Creature.Legendary+YouCtrl | SpellDescription$ Text.\nOracle:Text.";
    for own in [false, true] {
        let mut sc = scene(&[leaf]);
        sc.cards(P, Zone::Battlefield, &["Island"; 2]);
        sc.card(if own { P } else { Q }, Zone::Battlefield, "Test Mist Hero");
        let id = sc.card(P, Zone::Hand, "Test Mist Leaf");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { source,.. } if *source == id)),
            own
        );
        if own {
            s.activate("Test Mist Leaf").pay().pass_all();
            assert_eq!(s.st.zones.list(Zone::Graveyard, P).len(), 2);
        }
    }
}

#[test]
fn reject_partial_matches_and_conflicting_targets() {
    for bad in [
        watcher("maybe"),
        JOINT.replace("CombatDamage$ True", "CombatDamage$ False"),
        JOINT.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        JOINT.replace("NumCards$ X", "NumCards$ X | OptionalDecider$ You"),
        watcher("False | Number$ 2"),
        RITUAL.replace("Defined$ You", "Defined$ Player"),
        RITUAL.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        RITUAL.replace("ValidTgts$ Opponent", "ValidTgts$ Opponent | TargetMin$ 0"),
        RITUAL.replace("TargetedPlayer$CardsInHand", "Count$CardsInYourHand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

const JOINT: &str = "Name:Test Mist Mission\nManaCost:1\nTypes:Creature Scout\nPT:2/2\n\
    T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ BothDraw | TriggerDescription$ Text.\n\
    SVar:BothDraw:DB$ Draw | Defined$ You & TriggeredTarget | NumCards$ X\n\
    SVar:X:TriggerCount$DamageAmount\nOracle:Text.";

#[test]
fn cr_121_2_you_and_that_player_draw_the_actual_damage_in_apnap_order() {
    let r = PlayerId(2);
    let watch = watcher("False");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[JOINT, &watch], &[]),
        195,
    );
    for p in [P, Q, r] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(r, Step::BeginningOfCombat);
    sc.cards(
        r,
        Zone::Battlefield,
        &["Test Mist Mission", "Test Mist Watch"],
    );
    let mut s = Script::new(sc.build());
    let cat = &s.st.catalog;
    let desc =
        card_model::describe::rules_text(cat.get(cat.find("Test Mist Mission").unwrap())).join(" ");
    assert!(desc.contains("you and that player each draw"), "{desc}");
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: P, .. })
    });
    for _ in 0..8 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority => s.pass_all(),
            kind => panic!("unexpected {kind:?}"),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(P).life, 38);
    s.pass_all();
    let order: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(order, [r, r, P, P]);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(r).life, 42);
}

// D-633. Resolve against the hand at the time of the instruction.
const BOX:&str="Name:Test Mist Box
ManaCost:2
Types:Artifact
T:Mode$ Phase | Phase$ Draw | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Put | TriggerDescription$ Text.
SVar:Put:DB$ ChangeZoneAll | DefinedPlayer$ TriggeredPlayer | Defined$ TriggeredPlayer | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Read
SVar:Read:DB$ Draw | NumCards$ Number | Defined$ TriggeredPlayer | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Number:Remembered$Amount
Oracle:At the beginning of each player's draw step, that player puts the cards in their hand on the bottom of their library in any order, then draws that many cards.";
const FAN:&str="Name:Test Mist Fan
ManaCost:2
Types:Artifact
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Put | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Put:DB$ ChangeZoneAll | ChangeType$ Card.YouOwn | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | RememberChanged$ True | SubAbility$ Read
SVar:Read:DB$ Draw | NumCards$ Number | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Number:Remembered$Amount
Oracle:Whenever you cast a spell, put the cards in your hand on the bottom of your library in any order, then draw that many cards.";

#[test]
fn draw_step_card_is_included_in_the_private_order_then_redraw() {
    let mut sc = scene(&[BOX]);
    sc.turn(Q, Step::Upkeep);
    let id = sc.card(P, Zone::Battlefield, "Test Mist Box");
    sc.cards(Q, Zone::Hand, &["Test Mist Gift", "Island"]);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("then draws that many cards"), "{text}");
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.player(Q).drawn_this_turn, 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (Q, ChoiceKind::OrderBottom));
    assert_eq!(s.options().len(), 3);
    let hidden = engine_core::player_view(&s.st, P);
    assert!(hidden.decision.is_none() && hidden.revealed.is_empty());
    assert!(hidden.players[1].hand.is_none());
    let ordered = vec![1, 2, 0];
    let expected: Vec<_> = ordered
        .iter()
        .rev()
        .map(|&i| match s.options()[i] {
            OptionDesc::Card { card } => s.name(card),
            _ => panic!(),
        })
        .collect();
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        let before = game.st.state_hash();
        assert!(engine_core::step(&mut game.st, Response::Order(vec![0, 0, 2])).is_err());
        assert_eq!(before, game.st.state_hash());
        game.respond(Response::Order(ordered.clone()));
        assert_eq!(
            game.st.zones.libraries[1][..3]
                .iter()
                .map(|id| game.name(*id))
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(game.st.player(Q).drawn_this_turn, 4);
        assert_eq!(game.st.zones.hands[1].len(), 3);
        assert!(game.st.zones.hands[0].is_empty());
        assert_eq!(
            game.count(|e| matches!(e, Event::Shuffled { .. } | Event::Discarded { .. })),
            0
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cast_trigger_skips_empty_hands_and_ignores_a_commander_moved_instead() {
    for commander in [None, Some(true), Some(false)] {
        let mut sc = scene(&[FAN]);
        sc.turn(P, Step::PrecombatMain);
        sc.card(P, Zone::Battlefield, "Test Mist Fan");
        sc.card(P, Zone::Hand, "Test Mist Read");
        if commander.is_some() {
            sc.commander(P, Zone::Hand, "Test Mist Hero");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Read").pay().pass_all();
        if let Some(redirect) = commander {
            assert_eq!((s.who(), s.kind()), (P, ChoiceKind::ChooseReplacement));
            s.pick("commander", |_, o| {
                *o == if redirect {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(
                s.find(P, Zone::Command, "Test Mist Hero").is_some(),
                redirect
            );
        }
        let n = u32::from(commander == Some(false));
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(P).drawn_this_turn, n);
        s.pass_all();
        assert_eq!(s.st.player(P).drawn_this_turn, n + 1);
    }
}
#[test]
fn reject_mismatched_players_counts_positions_and_extra_actions_on_redraw() {
    for bad in [
        BOX.replace("LibraryPosition$ -1", "LibraryPosition$ 0"),
        BOX.replace("DefinedPlayer$ TriggeredPlayer", "DefinedPlayer$ You"),
        BOX.replace("Number | Defined$ TriggeredPlayer", "Number | Defined$ You"),
        FAN.replace("Remembered$Amount", "Count$Valid Creature"),
        FAN.replace("Card.YouOwn", "Card.OppOwn"),
        FAN.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Read",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
