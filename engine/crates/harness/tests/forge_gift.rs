//! D-329. Invented scripts. See docs/rules-notes/d329-gift.md.
use card_model::{Gift, Keyword, OptionalCostKind, describe};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers, player_view, players, step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GIFT: &str = "SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card";
const TOKEN: &str = "SVar:GiftAbility:DB$ Token | TokenScript$ u_1_1_fish | TokenOwner$ Promised | TokenTapped$ True | LockTokenScript$ True | GiftDescription$ a tapped Fish";
const FISH: (&str, &str) = (
    "u_1_1_fish",
    "Name:Test Silver Fish\nManaCost:no cost\nColors:blue\nTypes:Creature Fish\nPT:1/1\nOracle:",
);
const BAT: &str = "Name:Test Hollow Bat\nManaCost:B\nTypes:Creature Bat\nPT:1/1\nOracle:";
const BOX: &str = "Name:Test Empty Box\nManaCost:1\nTypes:Artifact\nOracle:";
const SHIELD: &str = "Name:Test Cloak\nManaCost:U\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Banish\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "A:SP$ Pump | Defined$ You & Valid Permanent.YouCtrl | KW$ Hexproof | SubAbility$ Hard | SpellDescription$ Text.\n\
    SVar:Hard:DB$ PumpAll | ValidCards$ Permanent.YouCtrl | KW$ Indestructible | ConditionPresent$ Card.Self+PromisedGift | ConditionZone$ Stack | ConditionCompare$ EQ1";
const BOUNCE: &str = "A:SP$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Hand | TargetMin$ M | TargetMax$ M | SubAbility$ Return | SpellDescription$ Text.\n\
    SVar:Return:DB$ ChangeZone | ValidTgts$ Permanent.nonLand+OppCtrl | Origin$ Battlefield | Destination$ Hand | TargetMin$ N | TargetMax$ N\n\
    SVar:M:Count$PromisedGift.0.1\nSVar:N:Count$PromisedGift.1.0";
const NAME: &str = "Test Ribbon";

fn spell(gift: &str, body: &str) -> String {
    let oracle = if body.contains("ValidTgts$ Creature.YouCtrl") {
        "As an additional cost to cast this spell, discard a card. Target player draws two cards. If the gift was promised, target creature you control gets +3/+0 until end of turn."
    } else {
        "Text."
    };
    format!("Name:{NAME}\nManaCost:U\nTypes:Instant\nK:Gift\n{gift}\n{body}\nOracle:{oracle}")
}

fn setup(gift: &str, body: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[&spell(gift, body), BAT, BOX, SHIELD, MIRROR, DENY, REMOVE],
            &[FISH],
        ),
        329,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, NAME);
    sc
}

fn promise(s: &mut Script, p: PlayerId) {
    assert!(matches!(s.kind(), ChoiceKind::Gift(_)));
    s.pick("promise", |_, o| *o == OptionDesc::Player { player: p });
}

#[test]
fn cr_702_174a_choose_an_opponent_without_targeting_and_publish_on_the_stack() {
    for paid in [false, true] {
        let mut sc = setup(GIFT, VEIL);
        let cloak = sc.card(C, Battlefield, "Test Cloak");
        let mut s = Script::new(sc.build());
        assert!(players::has_hexproof(&s.st, C));
        let land = s.find(A, Battlefield, "Island").unwrap();
        let def = s.st.card_def(s.find(A, Hand, NAME).unwrap());
        let text = describe::rules_text(def).join(" ");
        assert!(
            text.contains("Gift a card")
                && text.contains("indestructible")
                && text.contains("wasn't promised"),
            "{text}"
        );
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::Gift(Gift::Card));
        assert_eq!(
            s.options(),
            &[
                OptionDesc::Player { player: B },
                OptionDesc::Player { player: C },
                OptionDesc::Decline
            ]
        );
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(
            harness::text::decision_prompt(&player_view(&s.st, A), s.decision())
                .contains("opponent a card")
        );
        let mut replay = load_json(&save_json(&s.st)).unwrap();
        let r = Response::Pick(vec![if paid { 1 } else { 2 }]);
        step(&mut replay, r.clone()).unwrap();
        s.respond(r);
        assert_eq!(save_json(&s.st), save_json(&replay));
        s.pay();
        let decision = player_view(&s.st, B).stack[0].optional;
        assert_eq!(decision, paid.then_some(OptionalCostKind::Gift(C.0)));
        if let Some(kind) = decision {
            assert_eq!(kind.stack_label(), "gift promised to P2");
        }
        assert!(s.st.zones.hands[C.index()].is_empty());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.zones.hands[C.index()].len(), usize::from(paid));
        assert!(players::has_hexproof(&s.st, A));
        assert!(layers::chars(&s.st, land).has(Keyword::Hexproof));
        assert_eq!(
            layers::chars(&s.st, land).has(Keyword::Indestructible),
            paid
        );
        assert!(!layers::chars(&s.st, cloak).has(Keyword::Indestructible));
    }
}

#[test]
fn cr_601_2b_promise_is_the_only_way_to_cast_with_other_targets() {
    let mut sc = setup(TOKEN, BOUNCE);
    sc.card(A, Battlefield, "Test Hollow Bat");
    sc.card(B, Battlefield, "Island");
    let s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    let mut sc = setup(TOKEN, BOUNCE);
    sc.card(B, Battlefield, "Test Empty Box");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(!s.options().contains(&OptionDesc::Decline));
    promise(&mut s, C);
    s.target("Test Empty Box").pay().pass_all();
    assert!(s.find(B, Hand, "Test Empty Box").is_some());
    let token = s.find(C, Battlefield, "Test Silver Fish").unwrap();
    assert_eq!(s.st.object(token).owner, C);
    assert_eq!(layers::chars(&s.st, token).controller, C);
    assert!(s.st.object(token).tapped);
}

#[test]
fn cr_608_2b_a_countered_or_fizzled_spell_gives_nothing() {
    for stop in [true, false] {
        let mut sc = setup(TOKEN, BOUNCE);
        sc.card(B, Battlefield, "Test Hollow Bat");
        sc.cards(A, Hand, &["Test Banish", "Test Stop"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        promise(&mut s, C);
        s.target("Test Hollow Bat").pay();
        if stop {
            s.cast("Test Stop").target(NAME).pass_all();
        } else {
            s.cast("Test Banish")
                .target("Test Hollow Bat")
                .pass_all()
                .pass_all();
        }
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert!(s.find(C, Battlefield, "Test Silver Fish").is_none());
    }
}

#[test]
fn cr_707_10_copy_preserves_the_promise_and_uses_the_chosen_branch() {
    let mut sc = setup(
        GIFT,
        "A:SP$ GainLife | LifeAmount$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ GainLife | LifeAmount$ 5 | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ0",
    );
    sc.card(A, Hand, "Test Twin");
    let mut s = Script::new(sc.build());
    let life = s.st.player(A).life;
    s.cast(NAME);
    promise(&mut s, B);
    s.pay().cast("Test Twin").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|o| o.optional == Some(OptionalCostKind::Gift(B.0)))
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
    assert_eq!(s.st.player(A).life, life + 2);
}

#[test]
fn cr_702_174b_giving_precedes_the_other_instructions() {
    let mut sc = setup(
        TOKEN,
        "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
    );
    sc.card(A, Battlefield, "Test Hollow Bat");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    promise(&mut s, C);
    s.pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::TokenCreated { .. })),
        1
    );
    assert!(s.find(C, Battlefield, "Test Silver Fish").is_none());
    assert!(s.find(A, Graveyard, "Test Hollow Bat").is_some());
}

#[test]
fn cr_601_2c_insufficient_targets_block_only_the_more_demanding_branch() {
    let mut sc = setup(
        GIFT,
        "A:SP$ Destroy | ValidTgts$ Artifact | TargetMin$ Slots | TargetMax$ Slots | SpellDescription$ Text.\nSVar:Slots:Count$PromisedGift.2.1",
    );
    sc.card(A, Battlefield, "Test Empty Box");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target("Test Empty Box").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Empty Box").is_some());
    assert!(s.st.zones.hands[C.index()].is_empty());
}

#[test]
fn wrong_gift_owners_payments_counts_and_conditions_are_blocked() {
    let script = spell(GIFT, VEIL);
    for bad in [
        script.replace("Defined$ Promised", "Defined$ You"),
        script.replace("Draw |", "Draw | NumCards$ 3 |"),
        script.replace("Instant", "Enchantment"),
        script.replace("K:Gift", "K:Gift\nK:Gift"),
        script.replace("ConditionZone$ Stack", "ConditionZone$ Battlefield"),
        script.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ2"),
        script.replace(
            "ConditionCompare$ EQ1",
            "ConditionCompare$ EQ1 | ConditionCompare$ EQ0",
        ),
        spell(TOKEN, BOUNCE).replace("TokenTapped$ True", "TokenTapped$ False"),
        spell(TOKEN, BOUNCE).replace("TokenOwner$ Promised", "TokenOwner$ You"),
        spell(TOKEN, BOUNCE).replace("PromisedGift.1.0", "PromisedGift.0.0"),
        spell(TOKEN, BOUNCE).replace("Destination$ Hand", "Destination$ Hand | BadTag$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_603_7_delayed_return_is_created_only_without_the_promise() {
    use engine_core::{Primitive, zones::Zone::Exile};
    let effect = "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.!token | RememberChanged$ True | SubAbility$ Wait | SpellDescription$ Text.\n\
        SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Home | RememberObjects$ RememberedLKI | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ0 | ConditionZone$ Stack | SubAbility$ Clear | TriggerDescription$ Text.\n\
        SVar:Home:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI | WithCountersType$ P1P1\n\
        SVar:Clear:DB$ Cleanup | ClearRemembered$ True";
    for paid in [true, false] {
        let mut sc = setup(TOKEN, effect);
        let bat = sc.card(B, Battlefield, "Test Hollow Bat");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if paid {
            promise(&mut s, C);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        s.target_object(bat).pay().pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(!paid));
        let turn = s.st.turn.turn_number;
        for _ in 0..100 {
            if s.st.turn.turn_number != turn {
                break;
            }
            let Primitive::PickN { min, .. } = s.decision().prim else {
                panic!("unexpected choice")
            };
            s.respond(Response::Pick((0..min).collect()));
        }
        assert_ne!(s.st.turn.turn_number, turn);
        if paid {
            assert!(s.find(B, Exile, "Test Hollow Bat").is_some());
        } else {
            let returned = s.find(B, Battlefield, "Test Hollow Bat").unwrap();
            assert_ne!(bat, returned);
            assert_eq!(
                s.st.object(returned)
                    .counters_of(card_model::CounterKind::PlusOne),
                1
            );
        }
    }
}

#[test]
fn cr_118_8_other_additional_costs_still_apply() {
    let effect = "A:SP$ Draw | Cost$ U Discard<1/Card> | NumCards$ 2 | ValidTgts$ Player | SubAbility$ Larger | SpellDescription$ Text.\n\
        SVar:Larger:DB$ Pump | ValidTgts$ Creature.YouCtrl | TargetMin$ Slots | TargetMax$ Slots | NumAtt$ +3\n\
        SVar:Slots:Count$PromisedGift.1.0";
    let mut sc = setup(TOKEN, effect);
    sc.card(A, Battlefield, "Test Hollow Bat");
    let s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    let mut sc = setup(TOKEN, effect);
    let bat = sc.card(A, Battlefield, "Test Hollow Bat");
    sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    promise(&mut s, B);
    s.target_player(C).target_object(bat).pay();
    if s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(A, Graveyard, "Forest").is_some());
    s.pass_all();
    assert_eq!(s.st.zones.hands[C.index()].len(), 2);
    assert_eq!(layers::chars(&s.st, bat).power, Some(4));
    assert!(s.find(B, Battlefield, "Test Silver Fish").is_some());
}

// D-690. See docs/rules-notes/d690-gift-turn.md.
const HOLIDAY: &str = "SVar:GiftAbility:DB$ AddTurn | Defined$ Promised | NumTurns$ 1 | GiftDescription$ an extra turn";
const HARBOR: &str = "A:SP$ Token | TokenAmount$ 2 | TokenScript$ u_1_1_fish | TokenOwner$ You | SubAbility$ Hide | SpellDescription$ Text.\n\
 SVar:Hide:DB$ Phases | Defined$ Valid Permanent.YouCtrl | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ1 | SubAbility$ Stay\n\
 SVar:Stay:DB$ Effect | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ1 | Duration$ UntilYourNextTurn | StaticAbilities$ Wait | SubAbility$ Guard\n\
 SVar:Guard:DB$ Pump | Defined$ You | Duration$ UntilYourNextTurn | KW$ Protection from everything | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ1 | SubAbility$ Out\n\
 SVar:Wait:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\n\
 SVar:Out:DB$ ChangeZone | Origin$ Stack | Destination$ Exile";

#[test]
fn promised_turn_precedes_normal_play_and_keeps_the_caster_protected() {
    use engine_core::zones::Zone::{Exile, PhasedOut};
    let bad = forge_test_blockers(&spell(HOLIDAY, VEIL));
    assert!(bad.is_empty(), "{bad:?}");
    for paid in [true, false] {
        let mut s = Script::new(setup(HOLIDAY, HARBOR).build());
        let text = describe::rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(text.contains("Gift an extra turn"), "{text}");
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::Gift(Gift::ExtraTurn));
        if paid {
            promise(&mut s, C);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        s.pay();
        assert!(s.st.turn.extra_turns.is_empty());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.find(A, Exile, NAME).is_some());
            assert_eq!(g.st.turn.extra_turns.len(), usize::from(paid));
            assert_eq!(g.st.zones.phased_out.len(), if paid { 3 } else { 0 });
            assert!(
                g.find(
                    A,
                    if paid { PhasedOut } else { Battlefield },
                    "Test Silver Fish"
                )
                .is_some()
            );
            assert_eq!(players::can_gain_life(&g.st, A), !paid);
            assert_eq!(players::can_lose_life(&g.st, A), !paid);
            assert_eq!(
                players::protections(&g.st, A).contains(&card_model::Quality::Everything),
                paid
            );
            if paid {
                for p in [C, B, C, A] {
                    let before = g.st.turn.turn_number;
                    for _ in 0..160 {
                        if g.st.turn.turn_number != before {
                            break;
                        }
                        g.pass();
                    }
                    assert_eq!(g.st.turn.active, p);
                    assert_eq!(players::can_lose_life(&g.st, A), p == A);
                    assert_eq!(g.find(A, Battlefield, "Test Silver Fish").is_some(), p == A);
                }
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn countering_a_turn_gift_prevents_both_the_turn_and_the_remaining_effect() {
    let mut sc = setup(HOLIDAY, HARBOR);
    sc.card(A, Hand, "Test Stop");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    promise(&mut s, B);
    s.pay().cast("Test Stop").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.turn.extra_turns.is_empty());
    assert!(s.find(A, Battlefield, "Test Silver Fish").is_none());
    for bad in [
        HOLIDAY.replace("Promised", "You"),
        HOLIDAY.replace("NumTurns$ 1", "NumTurns$ 2"),
        HOLIDAY.replace("an extra turn", "a card"),
    ] {
        assert!(!forge_test_blockers(&spell(&bad, VEIL)).is_empty(), "{bad}");
    }
}
