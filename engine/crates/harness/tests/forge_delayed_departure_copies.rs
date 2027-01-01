//! D-2323. CR 603.7, 608.2h, 707.2. See docs/rules-notes/d2323-delayed-departure-copies.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Divide Seed";
const SEED:&str="Name:Test Divide Seed
ManaCost:X G
Types:Creature Plant
PT:0/0
K:etbCounter:P1P1:X
SVar:X:Count$xPaid
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+counters_GE2_P1P1 | TriggerZones$ Battlefield | Execute$ Wait | TriggerDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Player | RememberObjects$ TriggeredCardLKICopy | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ CopyPermanent | Defined$ DelayTriggerRememberedLKI | WithCountersType$ P1P1 | WithCountersAmount$ Half
SVar:Half:TriggerRemembered$CardCounters.P1P1/HalfDown
Oracle:Text.";
const HOST: &str = "Test Divide Key";
const KEY:&str="Name:Test Divide Key
ManaCost:1 G
Types:Artifact
T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Card.Self,Artifact.Other | TriggerZones$ Battlefield | Execute$ Wait | TriggerDescription$ Text.
SVar:Wait:AB$ DelayedTrigger | Cost$ 2 | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Player | RememberObjects$ TriggeredCardLKICopy | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopyPermanent | Defined$ DelayTriggerRememberedLKI
A:AB$ Draw | Cost$ 2 Sac<1/CARDNAME> | SpellDescription$ Text.
Oracle:Text.";
const CAB: &str = "Name:Test Divide Box\nManaCost:3\nTypes:Artifact Creature Construct\nPT:1/2\nA:AB$ Draw | Cost$ Sac<1/CARDNAME> | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Divide Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Divide Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Divide Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | AddKeywords$ Flying | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Divide Storm\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Divide Double\nManaCost:2\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup(card: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, CAB, KILL, LIFT, DOUBLE, COPY, STORM], &[]),
        2323,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
fn end(g: &mut Script, p: PlayerId) {
    for _ in 0..60 {
        match g.kind() {
            ChoiceKind::Priority if g.st.turn.step == Step::End && g.st.turn.active == p => return,
            ChoiceKind::Priority => g.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing end step");
}
fn tokens(g: &Script) -> Vec<ObjectId> {
    g.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| g.st.object(id).is_token)
        .collect()
}
fn pay(g: &mut Script, yes: bool) {
    assert_eq!(g.kind(), ChoiceKind::PayUnlessCost);
    g.pick("payment", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn cast_for_five_then_split_twice_even_after_returning_the_card_to_hand() {
    let mut sc = setup(SEED, 6);
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Divide Cut",
            "Test Divide Cut",
            "Test Divide Cut",
            "Test Divide Lift",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(5).pay().pass_all();
    let seed = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(seed).counters_of(CounterKind::PlusOne), 5);
    let text = rules_text(s.st.card_def(seed)).join(" ");
    assert!(
        text.contains("next end step") && text.contains("half as many +1/+1 counters"),
        "{text}"
    );
    s.cast("Test Divide Cut").target_object(seed).pass_all();
    s.cast("Test Divide Lift")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    assert_eq!(s.st.delayed.len(), 1);
    let json = save_json(&s.st);
    assert!(json.contains("\"subject_lki\""));
    let mut saved = Script::new(load_json(&json).unwrap());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    for g in [&mut s, &mut saved] {
        for (player, n) in [(A, 2), (B, 1)] {
            end(g, player);
            assert_eq!(g.st.stack.len(), 1);
            assert!(g.st.delayed.is_empty());
            g.pass_all();
            let ids = tokens(g);
            assert_eq!(ids.len(), 1);
            let id = ids[0];
            assert_eq!(chars(&g.st, id).name, NAME);
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), n);
            if player == B {
                g.pass();
            }
            g.cast("Test Divide Cut").target_object(id).pass_all();
            assert_eq!(g.st.stack.len(), usize::from(n > 1));
            if n > 1 {
                g.pass_all();
            }
            assert_eq!(g.st.delayed.len(), usize::from(n > 1));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn entry_replacements_apply_after_halving() {
    let mut sc = setup(SEED, 0);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::PlusOne, 5);
    sc.card(A, Battlefield, "Test Divide Double");
    sc.card(A, Hand, "Test Divide Cut");
    let mut g = Script::new(sc.build());
    g.cast("Test Divide Cut")
        .target_object(id)
        .pass_all()
        .pass_all();
    end(&mut g, A);
    g.pass_all();
    // Order the printed X = 0 replacement and the doubling effect.
    assert_eq!(g.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(g.options().len(), 2);
    for first in [0, 1] {
        let mut s = Script::new(load_json(&save_json(&g.st)).unwrap());
        s.respond(Response::Pick(vec![first]));
        assert_eq!(
            s.st.object(tokens(&s)[0]).counters_of(CounterKind::PlusOne),
            4
        );
    }
}
#[test]
fn sacrificing_the_source_needs_a_second_separate_payment() {
    for (mana, accept) in [(2, false), (4, false), (4, true)] {
        let mut sc = setup(KEY, mana);
        sc.card(A, Battlefield, HOST);
        let mut g = Script::new(sc.build());
        g.activate(HOST).pay();
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        if mana > 2 {
            pay(&mut g, accept);
        }
        assert_eq!(g.st.delayed.len(), usize::from(accept));
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        end(&mut g, A);
        g.pass_all();
        assert_eq!(tokens(&g).len(), usize::from(accept));
        if accept {
            assert_eq!(chars(&g.st, tokens(&g)[0]).name, HOST);
        }
    }
}
#[test]
fn copy_the_other_artifact_without_its_counters() {
    let mut sc = setup(KEY, 2);
    sc.card(A, Battlefield, HOST);
    let other = sc.card(A, Battlefield, "Test Divide Box");
    sc.counters(other, CounterKind::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.activate("Test Divide Box").pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, true);
        g.pass_all();
        end(g, A);
        g.pass_all();
        let copy = tokens(g)[0];
        let c = chars(&g.st, copy);
        assert_eq!(c.name, "Test Divide Box");
        assert_eq!(c.power, Some(1));
        assert_eq!(g.st.object(copy).counters_of(CounterKind::PlusOne), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_expired_token_retains_its_copiable_exception() {
    let mut sc = setup(KEY, 2);
    sc.card(A, Battlefield, HOST);
    let other = sc.card(B, Battlefield, "Test Divide Box");
    sc.card(A, Hand, "Test Divide Mirror");
    let mut g = Script::new(sc.build());
    g.cast("Test Divide Mirror").target_object(other).pass_all();
    let model = tokens(&g)[0];
    assert!(chars(&g.st, model).has(card_model::Keyword::Flying));
    g.activate("Test Divide Box").pass_all();
    assert!(!g.st.objects.contains_key(&model));
    pay(&mut g, true);
    g.pass_all();
    end(&mut g, A);
    g.pass_all();
    let copy = tokens(&g)[0];
    assert_ne!(copy, model);
    let c = chars(&g.st, copy);
    assert!(c.has(card_model::Keyword::Flying));
    assert_eq!(c.name, "Test Divide Box");
}

#[test]
fn simultaneous_deaths_remember_distinct_counter_counts() {
    let mut sc = setup(SEED, 0);
    for count in [3, 7] {
        let id = sc.card(A, Battlefield, NAME);
        sc.counters(id, CounterKind::PlusOne, count);
    }
    sc.card(A, Hand, "Test Divide Storm");
    let mut g = Script::new(sc.build());
    g.cast("Test Divide Storm").pass_all();
    if g.kind() == ChoiceKind::OrderGraveyard {
        g.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
    g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    assert_eq!(g.st.delayed.len(), 2);
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
    g.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    let mut counts: Vec<_> = tokens(&g)
        .into_iter()
        .map(|id| g.st.object(id).counters_of(CounterKind::PlusOne))
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, [1, 3]);
}

#[test]
fn unrelated_timing_or_changes_to_the_model_remain_blocked() {
    for (from, to) in [
        ("P1P1/HalfDown", "P1P1/HalfUp"),
        ("P1P1/HalfDown", "SHIELD/HalfDown"),
        (" | WithCountersType$ P1P1", ""),
        (" | WithCountersAmount$ Half", ""),
        ("End of Turn", "Upkeep"),
        ("ValidPlayer$ Player", "ValidPlayer$ You"),
        ("DB$ CopyPermanent", "DB$ CopyPermanent | NumCopies$ 2"),
        ("DelayTriggerRememberedLKI", "Self"),
        (
            "Origin$ Battlefield | Destination$ Graveyard",
            "Origin$ Any | Destination$ Battlefield",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SEED.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
