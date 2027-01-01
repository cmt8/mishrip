//! D-2122. See docs/rules-notes/d2122-reflexive-discard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Book Beast";
const SAGA:&str="Name:Test Book Beast
ManaCost:0
Types:Enchantment Creature Saga Beast
PT:3/3
K:Chapter:1:Flare
SVar:Flare:DB$ Discard | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | NumCards$ 2 | SubAbility$ Burn
SVar:Burn:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | Execute$ Hurt | RememberObjects$ Remembered | TriggerDescription$ Text. | SubAbility$ End
SVar:Hurt:DB$ DamageAll | NumDmg$ X | ValidPlayers$ Player.Opponent
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:X:TriggerRemembered$CardManaCost
Oracle:Text.";
const SPLIT: &str = "Name:Test Leaves\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Roots\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CARD: &str = "Test Leaves // Test Roots";
const BOX: &str = "Name:Test Green Box\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Hide | Optional$ True | Description$ Text.\nSVar:Hide:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
const ASH: &str = "Name:Test Ash Trail\nManaCost:1\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const REMOVE: &str = "Name:Test Blank Page\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    assert!(
        forge_test_blockers(SAGA).is_empty(),
        "{:?}",
        forge_test_blockers(SAGA)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SAGA, SPLIT, BOX, ASH, REMOVE], &[]),
        2122,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn discard(s: &mut Script) {
    s.cast(NAME).pass_all().pass_all();
    if s.kind() == ChoiceKind::Discard {
        s.pick(
            "discard",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==CARD),
        );
    }
}
#[test]
fn the_discarded_amount_survives_the_saga_and_the_discarded_card() {
    for exile in [false, true] {
        let mut sc = setup();
        sc.cards(A, Hand, &[CARD, "Test Blank Page"]);
        if exile {
            sc.card(B, Battlefield, "Test Ash Trail");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("When you discard a card this way")
                && text.contains("that card's mana value"),
            "{text}"
        );
        discard(&mut s);
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
        assert_eq!(s.st.stack.len(), 1);
        let at = if exile { Exile } else { Graveyard };
        assert!(s.find(A, at, NAME).is_some());
        let id = s.find(A, at, CARD).unwrap();
        assert_eq!(s.st.stack[0].facts.amount, 4);
        if !exile {
            s.cast("Test Blank Page").target_object(id).pass_all();
        }
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40);
            for opponent in [B, C] {
                assert_eq!(g.st.player(opponent).life, 36);
            }
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn the_draw_still_happens_without_a_discard_but_the_trigger_does_not() {
    let mut s = Script::new(setup().build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn an_unrevealed_discard_drawn_again_is_still_a_discard_but_has_no_defined_value() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Green Box");
    let id = sc.card(A, Hand, CARD);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    discard(&mut s);
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick("hide", |_, o| *o == OptionDesc::Card { card: id });
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 0);
    assert!(s.find(A, Hand, CARD).is_some());
    let seen = EventView::new(&start, Seat::Player(B)).redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::Discarded {
            player: A,
            card: HIDDEN
        }
    )));
    s.pass_all();
    for player in [B, C] {
        assert_eq!(s.st.player(player).life, 40);
    }
}
#[test]
fn reject_other_discard_amounts_conditions_or_sources() {
    for text in [
        SAGA.replace("Mode$ TgtChoose", "Mode$ TgtChoose | NumCards$ 2"),
        SAGA.replace("ConditionCompare$ GE1", "ConditionCompare$ EQ0"),
        SAGA.replace("RememberDiscarded$ True | ", ""),
        SAGA.replace(
            "TriggerRemembered$CardManaCost",
            "TriggerRemembered$CardToughness",
        ),
        SAGA.replace("RememberObjects$ Remembered", "RememberObjects$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// D-1524. Count only discards that were identifiable nonlands.
const JAM: &str = "Name:Test Cold Reader\nManaCost:0\nTypes:Creature Spirit\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ 2 | SubAbility$ Throw\n\
 SVar:Throw:DB$ Discard | Mode$ TgtChoose | NumCards$ 2 | RememberDiscarded$ True | SubAbility$ After\n\
 SVar:After:DB$ ImmediateTrigger | ConditionDefined$ Remembered | RememberObjects$ RememberedCard | ConditionPresent$ Card.nonLand | Execute$ Freeze | SubAbility$ Clean | TriggerDescription$ Text.\n\
 SVar:Freeze:DB$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ X | SubAbility$ Halt\n\
 SVar:Halt:DB$ PutCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ 1\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nSVar:X:TriggerRemembered$Valid Card.nonLand\nOracle:Text.";
const PUP: &str = "Name:Test Pup\nManaCost:1\nTypes:Creature Dog\nPT:2/2\nOracle:";
const VANISH: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn frost(n: usize, replacement: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[JAM, PUP, BOX, ASH, VANISH], &[]),
        1524,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.card(A, Hand, "Test Cold Reader");
    sc.card(B, Hand, "Test Vanish");
    for _ in 0..n {
        sc.card(A, Hand, "Test Pup");
    }
    if let Some(name) = replacement {
        sc.card(
            if name == "Test Green Box" { A } else { B },
            Battlefield,
            name,
        );
    }
    let tapped = sc.card(B, Battlefield, "Test Pup");
    sc.tapped(tapped);
    sc.card(A, Battlefield, "Test Pup");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Cold Reader").unwrap())).join(" ");
    assert!(
        text.contains("you discard one or more nonland cards this way")
            && text.contains("up to that many target creatures")
            && text.contains("stun counter"),
        "{text}"
    );
    s.cast("Test Cold Reader").pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    if s.kind() == ChoiceKind::Discard {
        let mut picks = s
            .options()
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match o {
                OptionDesc::Card { card } => Some((s.name(*card) != "Test Pup", i)),
                _ => None,
            })
            .collect::<Vec<_>>();
        picks.sort();
        s.respond(engine_core::Response::Pick(
            picks.into_iter().take(2).map(|(_, i)| i).collect(),
        ))
        .keep_graveyard_order();
    }
    s
}
#[test]
fn a_nonland_discard_group_is_one_trigger_and_can_target_zero_creatures() {
    use engine_core::{Primitive, Response};
    for n in 0..=2 {
        let mut s = frost(n, None);
        if n > 0 {
            assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: n });
            let h = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick((0..=n).collect())).is_err());
            assert_eq!(h, s.st.state_hash());
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn tap_then_stun_the_remaining_targets_even_if_already_tapped() {
    use engine_core::{Response, stack::Target};
    let mut s = frost(2, Some("Test Ash Trail"));
    assert_eq!(s.st.zones.exile.len(), 2);
    let mine = s.find(A, Battlefield, "Test Pup").unwrap();
    let theirs = s.find(B, Battlefield, "Test Pup").unwrap();
    let mut r = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut r] {
        let picks = [mine, theirs].map(|id| {
            g.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(id),
                    }
                })
                .unwrap()
        });
        g.respond(Response::Pick(picks.to_vec()))
            .pass()
            .cast("Test Vanish")
            .target_object(mine)
            .pass_all()
            .pass_all();
        assert!(g.st.stack.is_empty());
        assert!(g.st.object(theirs).tapped);
        assert_eq!(
            g.st.object(theirs)
                .counters_of(card_model::CounterKind::STUN),
            1
        );
        let returned = g.find(A, Hand, "Test Pup").unwrap();
        assert_eq!(
            g.st.object(returned)
                .counters_of(card_model::CounterKind::STUN),
            0
        );
    }
    assert_eq!(s.st.state_hash(), r.st.state_hash());
}
#[test]
fn an_unknown_discard_is_not_treated_as_a_nonland() {
    let mut s = frost(1, Some("Test Green Box"));
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick(
        "hide",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Pup"),
    );
    if s.kind() == ChoiceKind::DiscardOnTop {
        s.pick("discard normally", |_, o| *o == OptionDesc::Decline);
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn only_the_linked_nonland_count_and_counters_are_supported() {
    assert!(
        forge_test_blockers(JAM).is_empty(),
        "{:?}",
        forge_test_blockers(JAM)
    );
    for bad in [
        JAM.replace("Valid Card.nonLand", "Valid Card"),
        JAM.replace("TargetMin$ 0", "TargetMin$ 1"),
        JAM.replace("CounterNum$ 1", "CounterNum$ 2"),
        JAM.replace("ConditionPresent$ Card.nonLand", "ConditionPresent$ Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn normal_nonland_discards_tap_the_chosen_creature_only() {
    let mut s = frost(1, None);
    let reader = s.find(A, Battlefield, "Test Cold Reader").unwrap();
    let other = s.find(A, Battlefield, "Test Pup").unwrap();
    s.target_object(reader).pass_all();
    assert!(s.st.object(reader).tapped);
    assert_eq!(
        s.st.object(reader)
            .counters_of(card_model::CounterKind::STUN),
        1
    );
    assert!(!s.st.object(other).tapped);
    assert_eq!(
        s.st.object(other)
            .counters_of(card_model::CounterKind::STUN),
        0
    );
}

// D-1541. A voluntary discard of exactly two while a sorcery resolves.
const BLAST_NAME: &str = "Test Volcanic Reading";
const BLAST: &str="Name:Test Volcanic Reading
ManaCost:0
Types:Sorcery
A:SP$ Draw | NumCards$ 2 | SubAbility$ Pay | SpellDescription$ Text.
SVar:Pay:DB$ ImmediateTrigger | UnlessCost$ Discard<2/Card> | UnlessPayer$ You | RememberDiscarded$ True | RememberObjects$ Remembered | SubAbility$ End | UnlessSwitched$ True | Execute$ Burn | TriggerDescription$ Text.
SVar:Burn:DB$ DamageAll | ValidCards$ Creature | NumDmg$ N
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:N:TriggerRemembered$GreatestCardManaCost
Oracle:Text.";
const READER: &str =
    "Name:Test Late Reader\nManaCost:0\nTypes:Creature Owl\nPT:2/7\nK:Flash\nOracle:Text.";
const LOCK: &str = "Name:Test Sealed Page\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
fn blast_setup() -> Scenario {
    assert!(
        forge_test_blockers(BLAST).is_empty(),
        "{:?}",
        forge_test_blockers(BLAST)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BLAST, READER, LOCK, SPLIT, BOX, ASH, REMOVE], &[]),
        1541,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
    }
    sc.card(A, Hand, BLAST_NAME);
    sc
}
fn pay_pair(s: &mut Script) {
    s.cast(BLAST_NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    if s.kind() == ChoiceKind::Discard {
        let indices=s.decision().options.iter().enumerate().filter_map(|(i,o)|
            matches!(o,OptionDesc::Card{card} if matches!(s.name(*card).as_str(),CARD|"Test Green Box")).then_some(i)
        ).collect::<Vec<_>>();
        assert_eq!(indices.len(), 2);
        s.respond(engine_core::Response::Pick(indices))
            .keep_graveyard_order();
    }
}
#[test]
fn discard_two_freezes_the_larger_value_then_hits_creatures_present_at_resolution() {
    for exile in [false, true] {
        let mut sc = blast_setup();
        let owl = sc.card(B, Battlefield, "Test Late Reader");
        if exile {
            sc.card(B, Battlefield, "Test Ash Trail");
        }
        sc.card(A, Hand, "Test Green Box");
        sc.card(A, Hand, CARD);
        sc.card(A, Hand, "Test Late Reader");
        sc.card(A, Hand, "Test Blank Page");
        let mut s = Script::new(sc.build());
        pay_pair(&mut s);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.amount, 4);
        assert_eq!(s.st.object(owl).damage_marked, 0);
        let at = if exile { Exile } else { Graveyard };
        assert!(s.find(A, at, "Test Green Box").is_some());
        let page = s.find(A, at, CARD).unwrap();
        if !exile {
            s.cast("Test Blank Page").target_object(page).pass_all();
        }
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.cast("Test Late Reader").pass_all().pass_all();
            let mine = g.find(A, Battlefield, "Test Late Reader").unwrap();
            assert_eq!(g.st.object(mine).damage_marked, 4);
            assert_eq!(g.st.object(owl).damage_marked, 4);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn paying_two_lands_still_triggers_and_declining_keeps_both_draws() {
    for pay in [true, false] {
        let mut s = Script::new(blast_setup().build());
        s.cast(BLAST_NAME).pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
        s.pick("may", |_, o| {
            *o == if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        if s.kind() == ChoiceKind::Discard {
            s.respond(engine_core::Response::Pick(vec![0, 1]));
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), if pay { 0 } else { 2 });
        assert_eq!(s.st.stack.len(), usize::from(pay));
        if pay {
            assert_eq!(s.st.stack[0].facts.amount, 0);
            s.pass_all();
        }
    }
}
#[test]
fn fewer_than_two_cards_after_prevented_draws_cannot_pay() {
    let mut sc = blast_setup();
    sc.card(C, Battlefield, "Test Sealed Page");
    sc.card(A, Hand, CARD);
    let mut s = Script::new(sc.build());
    s.cast(BLAST_NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, CARD).is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn describe_optional_pair_then_a_separate_damage_trigger() {
    let s = Script::new(blast_setup().build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, BLAST_NAME).unwrap())).join(" ");
    assert!(
        text.contains("When you do")
            && text.contains("highest mana value")
            && text.contains("each creature"),
        "{text}"
    );
}
#[test]
fn incompatible_immediate_discard_fields_stay_blocked() {
    for (from, to) in [
        ("Discard<2/Card>", "Discard<1/Card>"),
        ("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        ("Remembered |", "Self |"),
        ("GreatestCardManaCost", "CardManaCost"),
        ("ValidCards$ Creature", "ValidCards$ Creature.OppCtrl"),
        ("UnlessSwitched$ True", "UnlessSwitched$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("NumCards$ 2", "NumCards$ 2 | Defined$ Opponent"),
    ] {
        let other = BLAST.replace(from, to);
        assert!(!forge_test_blockers(&other).is_empty(), "{other}");
    }
}

#[test]
fn a_hidden_discard_does_not_supply_the_higher_value() {
    let mut sc = blast_setup();
    sc.card(A, Battlefield, "Test Green Box");
    let high = sc.card(A, Hand, CARD);
    sc.card(A, Hand, "Test Green Box");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    pay_pair(&mut s);
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick("hide", |_, o| *o == OptionDesc::Card { card: high });
    if s.kind() == ChoiceKind::DiscardOnTop {
        s.pick("discard normally", |_, o| *o == OptionDesc::Decline);
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 2);
    let seen = EventView::new(&start, Seat::Player(B)).redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::Discarded {
            player: A,
            card: HIDDEN
        }
    )));
    assert!(s.find(A, Library, CARD).is_some());
    assert!(s.find(A, Graveyard, "Test Green Box").is_some());
}

// D-2352. Draw, then optionally discard one. The condition and the
// amount look at different characteristics of that single discard.
const GUIDE:&str="Name:Test Book Guide
ManaCost:2 U R
Types:Legendary Planeswalker Jace
Loyalty:5
A:AB$ Draw | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SubAbility$ Discard | SpellDescription$ Text.
SVar:Discard:DB$ Discard | Defined$ You | Mode$ TgtChoose | Optional$ True | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Check
SVar:Check:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand | ConditionCompare$ EQ1 | Execute$ Burn | RememberObjects$ Remembered | SubAbility$ End | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | NumDmg$ X | ValidTgts$ Creature,Planeswalker
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:X:TriggerRemembered$CardManaCost
Oracle:[-2]: Draw a card, then you may discard a card. When you discard a nonland card this way, deal damage equal to its mana value to target creature or planeswalker.";
const GUIDE_NAME: &str = "Test Book Guide";

fn guide() -> Scenario {
    assert!(
        forge_test_blockers(GUIDE).is_empty(),
        "{:?}",
        forge_test_blockers(GUIDE)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, PUP, BOX, ASH, SPLIT, REMOVE], &[]),
        2352,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    let guide = sc.card(A, Battlefield, GUIDE_NAME);
    sc.counters(guide, card_model::CounterKind::LOYALTY, 2);
    sc
}
fn open_guide(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let guide = s.find(A, Battlefield, GUIDE_NAME).unwrap();
    let text = rules_text(s.st.card_def(guide)).join(" ");
    assert!(
        text.contains("may discard a card")
            && text.contains("When you discard a nonland card this way")
            && text.contains("that card's mana value"),
        "{text}"
    );
    s.activate(GUIDE_NAME);
    assert!(s.find(A, Battlefield, GUIDE_NAME).is_none());
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(engine_core::player_view(&s.st, B).decision.is_none());
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 1 }
    );
    s
}
#[test]
fn a_nonland_offers_a_later_target_even_after_the_planeswalker_leaves() {
    for exile in [false, true] {
        let mut sc = guide();
        let walker = sc.card(B, Battlefield, GUIDE_NAME);
        sc.counters(walker, card_model::CounterKind::LOYALTY, 5);
        let split = sc.card(A, Hand, CARD);
        sc.card(A, Hand, "Test Blank Page");
        if exile {
            sc.card(B, Battlefield, "Test Ash Trail");
        }
        let mut s = open_guide(sc);
        s.pick("discard", |_, o| *o == OptionDesc::Card { card: split })
            .target_object(walker);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.amount, 4);
        if !exile {
            let page = s.find(A, Graveyard, CARD).unwrap();
            s.cast("Test Blank Page").target_object(page).pass_all();
        }
        assert!(s.find(A, Exile, CARD).is_some());
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pass_all();
            assert_eq!(
                g.st.object(walker)
                    .counters_of(card_model::CounterKind::LOYALTY),
                1
            );
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}

#[test]
fn declined_land_and_hidden_discards_do_not_trigger_but_a_zero_value_nonland_does() {
    for choice in [None, Some("Island"), Some(CARD), Some("Test Blank Page")] {
        let mut sc = guide();
        let pup = sc.card(B, Battlefield, "Test Pup");
        if choice == Some(CARD) {
            sc.card(A, Battlefield, "Test Green Box");
        }
        sc.cards(A, Hand, &[CARD, "Test Blank Page"]);
        let mut s = open_guide(sc);
        if let Some(name) = choice {
            let card = s.find(A, Hand, name).unwrap();
            s.pick("discard", |_, o| *o == OptionDesc::Card { card });
            if name == CARD {
                assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
                s.pick("hide", |_, o| *o == OptionDesc::Card { card });
            } else if name == "Test Blank Page" {
                s.target_object(pup);
                assert_eq!(s.st.stack[0].facts.amount, 0);
                s.pass_all();
            }
        } else {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(pup).zone, Battlefield);
    }
}

#[test]
fn an_absent_target_does_not_prevent_the_draw_or_discard() {
    let mut sc = guide();
    let split = sc.card(A, Hand, CARD);
    let mut s = open_guide(sc);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: split });
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, CARD).is_some());
    assert!(s.find(A, Hand, "Island").is_some());
}

#[test]
fn unsupported_optional_discard_quantities_and_unrelated_values_stay_blocked() {
    for bad in [
        GUIDE.replace(
            "Optional$ True | NumCards$ 1",
            "Optional$ True | NumCards$ 2",
        ),
        GUIDE.replace("Card.nonLand", "Card"),
        GUIDE.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ2"),
        GUIDE.replace(
            "TriggerRemembered$CardManaCost",
            "TriggerRemembered$CardPower",
        ),
        GUIDE.replace("you may discard a card", "discard a card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
