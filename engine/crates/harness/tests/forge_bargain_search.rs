//! D-513. See docs/rules-notes/d513-bargain-search.md.
mod knowledge;
use card_model::{CardDefId, FaceDown, OptionalCostKind};
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    seat_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quiet Trade";
const TRADE: &str = "Name:Test Quiet Trade\nManaCost:0\nTypes:Sorcery\nK:Bargain\n\
A:SP$ ChangeZone | ChangeNum$ 1 | ChangeType$ Card | Mandatory$ True | SubAbility$ Attempt | Origin$ Library | Destination$ Exile | ExileFaceDown$ True | RememberChanged$ True | SpellDescription$ Text.\n\
SVar:Attempt:DB$ Play | Defined$ Remembered | ValidSA$ Spell.cmcLE4 | Condition$ Bargain | ImprintPlayed$ True | Controller$ You | WithoutManaCost$ True | Optional$ True | Amount$ All | SubAbility$ Fallback\n\
SVar:Fallback:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ Remembered | Hidden$ True | ConditionDefined$ Imprinted | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Text.";
const TOKEN: &str =
    "Name:Test White Elk\nManaCost:no cost\nColors:white\nTypes:Creature Elk\nPT:1/1\nOracle:";
const MAKE: &str = "Name:Test Elk Call\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_white_elk | TokenAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHARM: &str = "Name:Test Amulet\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BOON: &str = "Name:Test Quiet Blessing\nManaCost:1\nTypes:Enchantment\nOracle:";
const ELF: &str = "Name:Test Quiet Elf\nManaCost:G\nTypes:Creature Elf\nPT:1/2\nOracle:";
const FEE: &str = "Name:Test Paid Deal\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 3 G Discard<1/Card> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Even Deal\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test Heavy Deal\nManaCost:4 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPLIT: &str = "Name:Test West\nManaCost:4 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\n\
AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test East\nManaCost:1 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Echo Trade\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scenario(trade: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[trade, MAKE, CHARM, BOON, ELF, SMALL, BIG, FEE, SPLIT, ECHO],
            &[("test_white_elk", TOKEN)],
        ),
        513,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn bargain(s: &mut Script) {
    s.cast(NAME);
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::Bargain)
    );
    s.pick("bargain", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
}
fn pick(s: &mut Script, name: &str) {
    s.pick(
        "card",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
fn find(s: &mut Script, name: &str) {
    bargain(s);
    pick(s, "Test Amulet");
    assert_eq!(s.st.stack[0].optional, Some(OptionalCostKind::Bargain));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(player_view(&s.st, B).decision.is_none());
    pick(s, name);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
}
#[test]
fn cr_702_166a_reserve_the_permanent_and_choose_a_single_sacrifice() {
    let mut sc = scenario(TRADE);
    sc.cards(
        A,
        Battlefield,
        &["Test Amulet", "Test Quiet Blessing", "Test Quiet Elf"],
    );
    sc.card(B, Battlefield, "Test Amulet");
    sc.card(A, Hand, "Test Elk Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Elk Call").pass_all();
    bargain(&mut s);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 3);
    pick(&mut s, "Test White Elk");
    assert_eq!(s.st.stack[0].optional, Some(OptionalCostKind::Bargain));
    let mut sc = scenario(&TRADE.replace("ManaCost:0", "ManaCost:G"));
    sc.card(A, Battlefield, "Test Amulet");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.st.stack[0].optional, None);
    assert!(s.find(A, Graveyard, "Test Amulet").is_some());
}
#[test]
fn cr_406_3_private_even_if_the_card_cannot_be_cast() {
    let mut before = None;
    for name in ["Test Even Deal", "Test Heavy Deal", "Test Paid Deal"] {
        let mut sc = scenario(TRADE);
        sc.card(A, Battlefield, "Test Amulet");
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let actual = start.object(top).card;
        let mut s = Script::new(start.clone());
        find(&mut s, name);
        assert_eq!(s.options().len(), usize::from(name == "Test Even Deal"));
        let id = s.st.zones.exile[0];
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Exiled));
        assert_eq!(player_view(&s.st, A).exile[0].underneath, Some(actual));
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut events = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = events.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(view.decision.is_none() && view.exile[0].underneath.is_none());
            assert!(seen.iter().any(|e|matches!(e,Event::MovedUnseen{old:HIDDEN,new,from:Library,to:Exile,..}if *new==id)));
            reports.push((view, seen));
        }
        if let Some(last) = before {
            assert_eq!(last, reports);
        }
        before = Some(reports);
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Hand, name).is_some());
        assert!(s.st.zones.exile.is_empty());
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn cr_608_2g_finish_search_and_shuffle_before_casting_the_spell() {
    let mut sc = scenario(TRADE);
    sc.card(A, Battlefield, "Test Amulet");
    sc.card(A, Library, "Test Even Deal");
    let mut s = Script::new(sc.build());
    find(&mut s, "Test Even Deal");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert_eq!(g.st.player(A).life, 20);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
        assert!(g.find(A, Graveyard, "Test Even Deal").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_709_3_mana_value_is_the_spell_face() {
    let mut sc = scenario(TRADE);
    sc.card(A, Battlefield, "Test Amulet");
    sc.card(A, Library, "Test West // Test East");
    let mut s = Script::new(sc.build());
    find(&mut s, "Test West // Test East");
    assert!(
        matches!(s.options(), [OptionDesc::CastFace { face: 2, .. }]),
        "{:?}",
        s.options()
    );
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 25);
}
#[test]
fn cr_702_166b_no_bargain_still_searches_and_returns_to_hand() {
    let mut sc = scenario(TRADE);
    sc.card(A, Battlefield, "Test Amulet");
    sc.card(A, Library, "Test Even Deal");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pick("skip", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    pick(&mut s, "Test Even Deal");
    assert!(s.find(A, Hand, "Test Even Deal").is_some());
    assert!(s.find(A, Battlefield, "Test Amulet").is_some());
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn cr_707_10_copy_inherits_the_bargain_but_searches_separately() {
    let mut sc = scenario(TRADE);
    sc.card(A, Battlefield, "Test Amulet");
    sc.card(A, Hand, "Test Echo Trade");
    sc.cards(A, Library, &["Test Even Deal"; 2]);
    let mut s = Script::new(sc.build());
    bargain(&mut s);
    pick(&mut s, "Test Amulet");
    s.cast("Test Echo Trade").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    for n in 1..=2 {
        s.pass_all();
        pick(&mut s, "Test Even Deal");
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), n);
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.zones.hands[0].len(), 2);
}
#[test]
fn reject_broken_bargain_links() {
    for bad in [
        TRADE.replace("K:Bargain\n", ""),
        TRADE.replace("Condition$ Bargain", "Condition$ Kicked"),
        TRADE.replace("True | Amount$ All", "True | Amount$ 1"),
        TRADE.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        TRADE.replace("ImprintPlayed$ True", "ImprintPlayed$ False"),
        TRADE.replace("Hidden$ True", "Hidden$ False"),
        TRADE.replace("Spell.cmcLE4", "Spell.cmcGT4"),
        TRADE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
