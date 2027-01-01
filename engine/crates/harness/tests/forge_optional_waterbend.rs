//! D-1224. See docs/rules-notes/d1224-optional-waterbend.md.
use card_model::{OptionalCostKind::Waterbend, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, events::TapCause,
    mana::ManaType::Blue, players::max_hand_size, step, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Spring Melt";
const MELT: &str = "Name:Test Spring Melt\nManaCost:1 U\nTypes:Sorcery\n\
S:Mode$ OptionalCost | ValidSA$ Spell | Cost$ Waterbend<2> | EffectZone$ All | ValidCard$ Card.Self | Description$ Text.\n\
A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Library | ChangeType$ Card.YouOwn | Shuffle$ True | ConditionCheckSVar$ Paid | SubAbility$ Read | SpellDescription$ Text.\n\
SVar:Read:DB$ Draw | NumCards$ N | SubAbility$ Open\n\
SVar:Open:DB$ Effect | Duration$ Permanent | StaticAbilities$ Size | ConditionCheckSVar$ Paid | SubAbility$ Leave\n\
SVar:Size:Mode$ Continuous | Affected$ You | SetMaxHandSize$ Unlimited | Description$ Text.\n\
SVar:Leave:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\n\
SVar:Paid:Count$OptionalGenericCostPaid.1.0\nSVar:N:Count$OptionalGenericCostPaid.3.1\n\
Oracle:You may waterbend {2} as an additional cost. If paid, shuffle your graveyard into your library. Draw cards.";
const FOX: &str = "Name:Test Frost Fox\nManaCost:U\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const BELL: &str = "Name:Test Ice Bell\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const GEM: &str = "Name:Test Frost Gem\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Frost Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FOX, BELL, GEM, COPY], &[]),
        1224,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc
}
fn choose(s: &mut Script, paid: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Waterbend));
    s.pick("waterbend cost", |_, o| {
        if paid {
            matches!(o, OptionDesc::PayCost {cost} if cost.waterbend)
        } else {
            matches!(o, OptionDesc::Decline)
        }
    });
}
fn bend(s: &mut Script, source: ObjectId) {
    s.pick("waterbend", |_, o| *o == OptionDesc::Waterbend { source });
}

#[test]
fn only_the_extra_generic_mana_can_be_paid_by_direct_taps() {
    let mut sc = setup(MELT, 2);
    let fox = sc.card(A, Battlefield, "Test Frost Fox");
    sc.sick(fox);
    let bell = sc.card(A, Battlefield, "Test Ice Bell");
    let gem = sc.card(A, Battlefield, "Test Frost Gem");
    let other = sc.card(B, Battlefield, "Test Ice Bell");
    sc.card(A, Graveyard, "Test Ice Bell");
    sc.card(B, Graveyard, "Test Frost Gem");
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("waterbend {2}")
            && text.contains("3 if the waterbend cost was paid")
            && text.contains("no maximum hand size"),
        "{text}"
    );
    s.cast(NAME);
    choose(&mut s, true);
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Waterbend { .. }))
    );
    s.tap("Island", Blue).tap("Island", Blue);
    assert!(
        !s.options()
            .contains(&OptionDesc::Waterbend { source: other })
    );
    bend(&mut s, fox);
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::TapForMana { .. }))
    );
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![99])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        bend(g, bell);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(!g.st.object(gem).tapped);
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        assert_eq!(g.st.stack[0].optional, Some(Waterbend));
        assert_eq!(
            g.count(|e| matches!(e,Event::Tapped{object: id,cause: TapCause::Cost} if *id==bell)),
            1
        );
        g.pass_all();
        assert_eq!(g.st.zones.hands[0].len(), 3);
        assert!(g.find(A, Exile, NAME).is_some());
        assert!(g.find(A, Graveyard, "Test Ice Bell").is_none());
        assert!(g.find(B, Graveyard, "Test Frost Gem").is_some());
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert_eq!(max_hand_size(&g.st, A), None);
        assert_eq!(max_hand_size(&g.st, B), Some(7));
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn spells_paid_entirely_with_mana_and_their_copies_remember_the_choice() {
    for paid in [false, true] {
        let mut sc = setup(MELT, 4);
        sc.card(A, Hand, "Test Frost Echo");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        choose(&mut s, paid);
        s.pay()
            .cast("Test Frost Echo")
            .target(NAME)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        assert!(
            s.st.stack
                .iter()
                .all(|so| so.optional == paid.then_some(Waterbend))
        );
        s.pass_all().pass_all();
        assert_eq!(s.st.zones.hands[0].len(), if paid { 6 } else { 2 });
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { .. })),
            if paid { 2 } else { 0 }
        );
        assert!(s.find(A, Exile, NAME).is_some());
        while s.st.turn.active == A {
            s.pass_all();
        }
        assert_eq!(max_hand_size(&s.st, A), if paid { None } else { Some(7) });
    }
}
#[test]
fn convoke_and_waterbend_have_independent_generic_payment_limits() {
    let combined = MELT.replace("Types:Sorcery", "Types:Sorcery\nK:Convoke");
    for direct_first in [false, true] {
        let mut sc = setup(&combined, 1);
        let fox = sc.card(A, Battlefield, "Test Frost Fox");
        let bells = sc.cards(A, Battlefield, &["Test Ice Bell"; 2]);
        let mut s = Script::new(sc.build());
        s.tap("Island", Blue).cast(NAME);
        choose(&mut s, true);
        // Using the only convoker to waterbend would leave
        // the last generic mana of the ordinary price unpaid.
        assert!(!s.options().contains(&OptionDesc::Waterbend { source: fox }));
        if direct_first {
            bend(&mut s, bells[0]);
        }
        s.pick(
            "convoke",
            |_, o| matches!(o,OptionDesc::TapToPay{source,mana:None} if *source==fox),
        );
        if !direct_first {
            bend(&mut s, bells[0]);
        }
        bend(&mut s, bells[1]);
        assert_eq!(s.st.stack[0].convokers.len(), 1);
        assert_eq!(s.st.stack[0].convokers[0].0, fox);
        s.pass_all();
        assert_eq!(s.st.zones.hands[0].len(), 3);
    }
    let mut sc = setup(&combined, 1);
    let fox = sc.card(A, Battlefield, "Test Frost Fox");
    let bells = sc.cards(A, Battlefield, &["Test Ice Bell"; 2]);
    let second = sc.card(A, Battlefield, "Test Frost Fox");
    let mut s = Script::new(sc.build());
    s.tap("Island", Blue).cast(NAME);
    choose(&mut s, true);
    assert!(s.options().contains(&OptionDesc::TapToPay {
        source: fox,
        mana: None
    }));
    bend(&mut s, fox);
    bend(&mut s, bells[0]);
    assert!(
        !s.options()
            .contains(&OptionDesc::Waterbend { source: bells[1] })
    );
    s.pick(
        "convoke",
        |_, o| matches!(o,OptionDesc::TapToPay{source,mana:None} if *source==second),
    );
    assert_eq!(s.st.stack[0].convokers.len(), 1);
    assert_eq!(s.st.stack[0].convokers[0].0, second);
}

#[test]
fn mana_sources_are_counted_once_and_discounts_apply_once_to_the_total() {
    let mut sc = setup(MELT, 1);
    sc.card(A, Battlefield, "Test Frost Gem");
    sc.card(A, Battlefield, "Test Ice Bell");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
    let discount = "Name:Test Permit\nManaCost:0\nTypes:Enchantment\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MELT, BELL, discount], &[]),
        1224,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Test Permit", "Island"]);
    let bells = sc.cards(A, Battlefield, &["Test Ice Bell"; 2]);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    choose(&mut s, true);
    s.tap("Island", Blue);
    bend(&mut s, bells[0]);
    bend(&mut s, bells[1]);
    s.pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
}

#[test]
fn unfamiliar_payment_fields_and_unlinked_branches_fail_closed() {
    for (from, to) in [
        ("Waterbend<2>", "Waterbend<X>"),
        ("Waterbend<2>", "Waterbend<0>"),
        ("Waterbend<2>", "Waterbend<2> PayLife<1>"),
        ("Card.Self", "Card.YouOwn"),
        ("ValidSA$ Spell", "ValidSA$ Activated"),
        ("EffectZone$ All", "EffectZone$ Stack"),
        ("EffectZone$ All", "EffectZone$ All | Activator$ Opponent"),
        (
            "OptionalGenericCostPaid.3.1",
            "OptionalGenericCostPaid.3.1.0",
        ),
        ("Shuffle$ True", "Shuffle$ True | UseAllOriginZones$ False"),
        ("Shuffle$ True", "Shuffle$ True | Defined$ Opponent"),
    ] {
        let bad = MELT.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    let unlinked = MELT
        .lines()
        .filter(|line| !line.starts_with("S:"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!forge_test_blockers(&unlinked).is_empty());
}
