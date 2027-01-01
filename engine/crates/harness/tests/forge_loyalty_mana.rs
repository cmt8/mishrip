//! D-500. See docs/rules-notes/d500-loyalty-mana.md.
use card_model::{AbilityDef, CounterKind, Timing};
use engine_core::mana::ManaType::{Blue, Colorless, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Copper Guide";
const WALKER: &str = "Name:Test Copper Guide\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:2\n\
A:AB$ Mana | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | Produced$ C | Amount$ 3 | SpellDescription$ Text.\nOracle:[0]: Add {C}{C}{C}.";
const BELL: &str = "Name:Test Bell\nManaCost:3\nTypes:Artifact\nOracle:";
const REPLY: &str = "Name:Test Reply\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(walker: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[walker, BELL, REPLY], &[]),
        500,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_605_1a_activate_then_respond_before_mana_is_added() {
    let mut sc = scene(WALKER);
    sc.card(A, Hand, "Test Bell");
    sc.card(B, Hand, "Test Reply");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    let def = s.st.card_def(source);
    assert!(def.abilities.iter().any(|a| matches!(
        a,
        AbilityDef::Activated {
            timing: Timing::Loyalty,
            ..
        }
    )));
    assert!(!s.can_cast("Test Bell"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source:id,..}if *id==source)));
    s.activate(NAME).pass();
    assert_eq!(s.who(), B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.cast("Test Reply").pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 3);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source)));
    s.cast("Test Bell").pass_all();
    assert!(s.find(A, Battlefield, "Test Bell").is_some());
}
#[test]
fn cr_606_4_pay_loyalty_then_choose_color_only_as_it_resolves() {
    let walker = WALKER
        .replace("AddCounter<0", "SubCounter<2")
        .replace("Produced$ C", "Produced$ Any")
        .replace(
            "[0]: Add {C}{C}{C}.",
            "[-2]: Add three mana of any one color.",
        );
    let mut s = Script::new(scene(&walker).build());
    s.cast(NAME).pass_all().activate(NAME);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.pass_all();
    assert!(s.has(|_, o| *o == OptionDesc::Mana { mana: Red }));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("blue", |_, o| *o == OptionDesc::Mana { mana: Blue });
        assert_eq!(g.st.player(A).mana_pool.amounts[Blue.index()], 3);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn accompanying_loyalty_search_remembers_only_the_chosen_cards() {
    let walker=WALKER.replace("Oracle:","A:AB$ ChangeZone | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | Origin$ Library | Destination$ Exile | ChangeType$ Card.nonLand+Colorless | ChangeNum$ X | RememberChanged$ True | SubAbility$ Allow | SpellDescription$ Text.\n\
SVar:Allow:DB$ Effect | StaticAbilities$ Free | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Done\n\
SVar:Free:Mode$ Continuous | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | MayPlay$ True | MayPlayWithoutManaCost$ True | Description$ Text.\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
SVar:X:Count$ValidLibrary Card.YouOwn+nonLand+Colorless\nOracle:");
    let mut sc = scene(&walker);
    sc.cards(A, Library, &["Test Bell", "Test Bell"]);
    let prior = sc.card(A, Exile, "Test Bell");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.pick("search",|_,o|matches!(o,OptionDesc::ActivateAbility{source:id,ability}if *id==source&&ability.index==2));
    assert_eq!(s.st.object(source).counters_of(CounterKind::LOYALTY), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..}if *card==prior)));
    s.cast_with("Test Bell").pass_all();
    assert!(s.find(A, Battlefield, "Test Bell").is_some());
}
