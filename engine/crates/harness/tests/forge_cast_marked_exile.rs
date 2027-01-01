//! D-1244. See docs/rules-notes/d1244-cast-marked-exile.md.
use card_model::{CounterKind, CounterName, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Burnished Clerk";
const CLERK: &str = r#"Name:Test Burnished Clerk
ManaCost:4 G
Types:Legendary Planeswalker Clerk
Loyalty:5
T:Mode$ SpellCast | ValidCard$ Card.YouDontOwn | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ GainLife | LifeAmount$ 2
A:AB$ Draw | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | NumCards$ 1 | Defined$ You | SubAbility$ File | SpellDescription$ Text.
SVar:File:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant.OppCtrl,Sorcery.OppCtrl | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | WithCountersType$ INDEX
SVar:Seats:PlayerCountOpponents$Amount
A:AB$ Play | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | ValidZone$ Exile | Valid$ Card.counters_GE1_INDEX | ValidSA$ Spell | Amount$ 1 | WithoutManaCost$ True | Controller$ You | Optional$ True | SpellDescription$ Text.
Oracle:Text."#;
const GIFT: &str = "Name:Test Silver Gift\nManaCost:8 B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WISH: &str = "Name:Test Silver Wish\nManaCost:7 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Gift Debt\nManaCost:8 G\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 8 G Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOVE: &str = "Name:Test Silver Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Grey Owl\nManaCost:9\nTypes:Creature Bird\nPT:4/7\nOracle:";
const TWIN: &str = "Name:Test Paper Seal\nManaCost:7\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Paper Jewel\nManaCost:6 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const G: &str = "Test Silver Gift";
const W: &str = "Test Silver Wish";

fn index() -> CounterKind {
    CounterKind::Named(CounterName::new("index").unwrap())
}
fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CLERK, GIFT, WISH, MOVE, OWL, TAX, TWIN], &[]),
        1244,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let clerk = sc.card(A, Battlefield, NAME);
    sc.counters(clerk, CounterKind::LOYALTY, 5);
    (sc, clerk)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
fn file(sc: &mut Scenario, p: PlayerId, card: &str) -> ObjectId {
    let id = sc.card(p, Exile, card);
    sc.counters(id, index(), 2);
    id
}
fn offer(s: &mut Script, clerk: ObjectId) {
    let slot = s
        .options()
        .iter()
        .rposition(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==clerk))
        .unwrap();
    s.respond(Response::Pick(vec![slot])).pay().pass_all();
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
}

#[test]
fn up_to_one_instant_or_sorcery_per_opponent_then_mark_each_exile_object() {
    let (mut sc, clerk) = setup();
    sc.card(A, Graveyard, W);
    let first = sc.card(B, Graveyard, W);
    let second = sc.card(B, Graveyard, G);
    sc.card(C, Graveyard, "Test Grey Owl");
    let last = sc.card(C, Graveyard, G);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(clerk)).join(" ");
    assert!(
        text.contains("for each opponent")
            && text.contains("and put an index counter on it")
            && text.contains("without paying"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.options(), [target(first), target(second)]);
    s.target_object(first);
    assert_eq!(s.options(), [target(last)]);
    s.target_object(last).pay().pass_all();
    assert_eq!(s.st.object(clerk).counters_of(CounterKind::LOYALTY), 7);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert_eq!(s.st.zones.exile.len(), 2);
    for id in &s.st.zones.exile {
        assert_eq!(s.st.object(*id).counters_of(index()), 1);
    }
    assert_eq!(s.find(B, Graveyard, G), Some(second));
}

#[test]
fn an_empty_target_set_and_an_illegal_one_have_different_draw_results() {
    for picked in [0, 1, 2] {
        let (mut sc, _) = setup();
        let first = sc.card(B, Graveyard, G);
        let second = sc.card(C, Graveyard, W);
        sc.card(B, Hand, "Test Silver Dust");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        for (i, id) in [first, second].into_iter().enumerate() {
            if i < picked {
                s.target_object(id);
            } else {
                s.respond(Response::Pick(vec![]));
            }
        }
        s.pay();
        if picked > 0 {
            s.pass()
                .cast("Test Silver Dust")
                .target_object(first)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(picked != 1));
        assert_eq!(
            s.st.zones
                .exile
                .iter()
                .filter(|&&id| s.st.object(id).counters_of(index()) > 0)
                .count(),
            usize::from(picked == 2)
        );
    }
}

#[test]
fn a_public_mark_is_sufficient_and_casting_clears_it_and_checks_ownership() {
    for player in [A, B] {
        let (mut sc, clerk) = setup();
        let other = if player == A { B } else { A };
        let gift = file(&mut sc, player, G);
        let owl = file(&mut sc, other, "Test Grey Owl");
        file(&mut sc, B, "Forest");
        file(&mut sc, C, "Test Gift Debt");
        let hidden = file(&mut sc, C, W);
        sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Hideaway);
        sc.card(B, Exile, W);
        let wrong = sc.card(A, Exile, G);
        sc.counters(wrong, CounterKind::STUN, 1);
        let mut s = Script::new(sc.build());
        offer(&mut s, clerk);
        assert_eq!(s.options().len(), 2);
        for card in [gift, owl] {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("marked spell", |_, o| *o == OptionDesc::Card { card: gift })
                .pay();
            let spell = &g.st.stack[0];
            assert_eq!(spell.controller, A);
            assert_eq!(g.st.object(spell.id).owner, player);
            assert_eq!(g.st.object(spell.id).counters_of(index()), 0);
            assert_eq!(g.st.stack.len(), if player == B { 2 } else { 1 });
            if player == B {
                g.pass_all();
                assert_eq!(g.st.player(A).life, 42);
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, if player == B { 45 } else { 43 });
            assert!(g.find(player, Graveyard, G).is_some());
            assert_eq!(g.st.object(owl).counters_of(index()), 2);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_marker_identifies_the_card_before_choosing_a_spell_face() {
    let (mut sc, clerk) = setup();
    file(&mut sc, B, "Test Paper Seal");
    let mut s = Script::new(sc.build());
    offer(&mut s, clerk);
    assert_eq!(s.options().len(), 2);
    s.cast_face("Test Paper Jewel").pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert!(s.find(B, Graveyard, "Test Paper Seal").is_some());
}

#[test]
fn declining_a_cast_leaves_the_mark_untouched() {
    let (mut sc, clerk) = setup();
    let gift = file(&mut sc, B, G);
    let mut s = Script::new(sc.build());
    offer(&mut s, clerk);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.object(gift).counters_of(index()), 2);
    assert_eq!(s.st.object(clerk).counters_of(CounterKind::LOYALTY), 2);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
}

#[test]
fn unsupported_mark_conditions_and_permissions_stay_blocked() {
    for bad in [
        CLERK.replace("GE1_INDEX", "GE2_INDEX"),
        CLERK.replace("GE1_INDEX", "GE1_INDEX+Red"),
        CLERK.replace("GE1_INDEX", "GE1_ANY"),
        CLERK.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        CLERK.replace(
            "WithCountersType$ INDEX",
            "WithCountersType$ INDEX | WithCountersAmount$ X",
        ),
        CLERK.replace("Optional$ True", "Optional$ False"),
        CLERK.replace("Amount$ 1 | Without", "Amount$ 2 | Without"),
        CLERK.replace("WithoutManaCost$ True | ", ""),
        CLERK.replace("Controller$ You", "Controller$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
