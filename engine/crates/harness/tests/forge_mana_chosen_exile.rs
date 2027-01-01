//! D-2109. See docs/rules-notes/d2109-mana-chosen-exile.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    events::{Event, Until},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunrise Guide";
const WING: &str = "Test Swift Gull";
const GUIDE: &str = "Name:Test Sunrise Guide\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ Mana | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Produced$ U | Amount$ 2 | SubAbility$ Reveal | SpellDescription$ Text.\n\
 SVar:Reveal:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Decide\n\
 SVar:Decide:DB$ ChooseCard | Choices$ Card.IsRemembered | ChoiceZone$ Exile | Mandatory$ True | ForgetOtherRemembered$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | RememberObjects$ ChosenCard | StaticAbilities$ Permit | ForgetOnMoved$ Exile | SubAbility$ Done\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.ChosenCard | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Done:DB$ Cleanup | ClearChosenCard$ True\n\
 A:AB$ CopyPermanent | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature.YouCtrl | AddKeywords$ Haste | AtEOTTrig$ Sacrifice | SpellDescription$ Text.\n\
 A:AB$ DealDamage | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | NumDmg$ 3 | TargetMin$ 0 | TargetMax$ 3 | DividedAsYouChoose$ 3 | ValidTgts$ Creature,Planeswalker | SpellDescription$ Text.\nOracle:Copy target creature you control.";
const GULL: &str = "Name:Test Swift Gull\nManaCost:1 U\nTypes:Creature Bird\nPT:2/2\nOracle:";
const FOG: &str = "Name:Test Red Wall\nManaCost:R\nTypes:Creature Wall\nPT:1/4\nOracle:";
fn start(top: &[&str], index: u16) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUIDE, GULL, FOG], &[]),
        2109,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, WING);
    sc.card(A, Exile, WING);
    sc.cards(A, Library, top);
    sc.library(B, "Island", 5);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.pick("activate loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source:id,ability} if *id==source && ability.index==index));
    s
}
#[test]
fn loyalty_uses_the_stack_and_the_card_choice_is_mandatory() {
    let mut s = start(&[WING, "Island"], 1);
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("choose one of those cards") && text.contains("that card"),
        "{text}"
    );
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s.pass();
    assert_eq!(s.who(), B);
    s.pass();
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: A,
            zone: Exile
        }
    );
    assert_eq!(s.options().len(), 2);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick(
            "choose bird",
            |s, o| matches!(o,OptionDesc::Card{card}if s.name(*card)==WING),
        );
        assert_eq!(
            g.count(
                |e| matches!(e,Event::MayPlay{cards,until:Until::EndOfTurn,..}if cards.len()==1)
            ),
            1
        );
        assert_eq!(
            g.options()
                .iter()
                .filter(|o| matches!(o, OptionDesc::CastSpell { .. }))
                .count(),
            1
        );
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        g.cast(WING).pay().pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        assert!(g.find(A, Exile, WING).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn short_library_does_not_give_an_unpayable_cast_or_an_earlier_exile() {
    for top in [&[][..], &["Test Red Wall"][..], &["Forest"][..]] {
        let mut s = start(top, 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).mana_pool.total(), 2);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::CastSpell { .. })));
        if top == ["Forest"] {
            s.pick("play the chosen land", |_, o| {
                matches!(o, OptionDesc::PlayLand { .. })
            });
            assert!(s.find(A, Battlefield, "Forest").is_some());
        }
    }
}
#[test]
fn copied_creature_has_haste_and_its_own_sacrifice_trigger() {
    let mut s = start(&["Island"], 2);
    let original = s.find(A, Battlefield, WING).unwrap();
    s.target_object(original).pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != original && s.name(id) == WING)
        .unwrap();
    assert!(chars(&s.st, copy).has(Keyword::Haste));
    assert!(s.st.delayed.is_empty());
    s.pass_all().pass_all();
    assert!(!s.st.objects.contains_key(&copy));
    assert!(s.st.objects.contains_key(&original));
}
#[test]
fn no_targets_is_legal_for_the_damage_ability() {
    let mut s = start(&[], 3);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, WING).is_some());
}
#[test]
fn reject_unsupported_choices_or_duration() {
    for bad in [
        GUIDE.replace("Mandatory$ True", "Mandatory$ False"),
        GUIDE.replace("Card.ChosenCard", "Card"),
        GUIDE.replace("ForgetOnMoved$ Exile", "ExileOnMoved$ Exile"),
        GUIDE.replace("ChoiceZone$ Exile", "ChoiceZone$ Graveyard"),
        GUIDE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
