//! D-2315. CR 614.12, 707.9e–f. See docs/rules-notes/d2315-conditional-copy.md.
use card_model::{CardType, CounterKind::PlusOne, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Winter Echo";
const ECHO:&str="Name:Test Winter Echo
ManaCost:0
Types:Legendary Snow Creature Shapeshifter
PT:0/0
K:Changeling
K:ETBReplacement:Copy:Model:Optional
SVar:Model:DB$ Clone | Choices$ Permanent.Other+YouCtrl | AddTypes$ Legendary & Snow | SubAbility$ Set | AddKeywords$ Changeling | SpellDescription$ Text.
SVar:Set:DB$ Effect | RememberObjects$ Self | ReplacementEffects$ Replace
SVar:Replace:Event$ Moved | ValidCard$ Creature.IsRemembered | Destination$ Battlefield | ReplaceWith$ Grow | ReplacementResult$ Updated | Description$ Text.
SVar:Grow:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ 2 | SubAbility$ End
SVar:End:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile
Oracle:Test if it's a creature, it enters with two additional counters and has changeling.";
const PLAIN: &str = "Name:Test Wild Echo\nManaCost:0\nTypes:Creature Illusion\nPT:2/2\nK:ETBReplacement:Copy:Model:Optional\nSVar:Model:DB$ Clone | Choices$ Creature.Other | NonLegendary$ True | SpellDescription$ Text.\nOracle:Text.";
const CREATURE: &str = "Name:Test Quiet Goat\nManaCost:0\nTypes:Creature Goat\nPT:1/2\nK:etbCounter:P1P1:1\nOracle:Text.";
const ART: &str = "Name:Test Stone Shell\nManaCost:0\nTypes:Artifact\nA:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Creature | Power$ 2 | Toughness$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Stone Spring\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact.YouCtrl | AddType$ Creature | SetPower$ 2 | SetToughness$ 2 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Green Wind\nManaCost:1\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Grow | Description$ Text.\nSVar:Grow:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ECHO, PLAIN, CREATURE, ART, WAKE, DOUBLE], &[]),
        2315,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.cards(A, Hand, &[NAME, "Test Wild Echo"]);
    sc
}
fn pick(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn creature_gets_copiable_keyword_and_separate_bonus_counters() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, "Test Quiet Goat");
    sc.counters(own, PlusOne, 7);
    let other = sc.card(B, Battlefield, "Test Quiet Goat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("legendary and snow") && text.contains("and has changeling"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert!(!s.has(|_, o| *o == OptionDesc::Card { card: other }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pick(g, own);
        let id = g.find(A, Battlefield, NAME).unwrap();
        let c = chars(&g.st, id);
        assert!(c.supertypes.contains(&Supertype::Legendary));
        assert!(c.supertypes.contains(&Supertype::Snow));
        assert!(c.has(Keyword::Changeling) && c.has_subtype("Dragon"));
        assert_eq!(g.st.object(id).counters_of(PlusOne), 3);
        g.cast("Test Wild Echo").pass_all();
        pick(g, id);
        let second = g.find(A, Battlefield, "Test Wild Echo").unwrap();
        let c = chars(&g.st, second);
        assert!(c.has(Keyword::Changeling) && c.has_subtype("Dragon"));
        assert_eq!(c.supertypes, vec![Supertype::Snow]);
        assert_eq!(g.st.object(second).counters_of(PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn check_the_prospective_copy_and_apply_counter_replacements() {
    for ongoing in [false, true] {
        let mut sc = scene();
        let stone = sc.card(A, Battlefield, "Test Stone Shell");
        if ongoing {
            sc.card(A, Battlefield, "Test Stone Spring");
        }
        sc.card(A, Battlefield, "Test Green Wind");
        let mut s = Script::new(sc.build());
        if !ongoing {
            s.activate("Test Stone Shell").pass_all();
        }
        assert!(chars(&s.st, stone).is(CardType::Creature));
        s.cast(NAME).pass_all();
        pick(&mut s, stone);
        let id = s.find(A, Battlefield, NAME).unwrap();
        let c = chars(&s.st, id);
        assert!(c.supertypes.contains(&Supertype::Snow));
        assert!(c.supertypes.contains(&Supertype::Legendary));
        assert_eq!(c.is(CardType::Creature), ongoing);
        assert_eq!(c.has(Keyword::Changeling), ongoing);
        assert_eq!(
            s.st.object(id).counters_of(PlusOne),
            if ongoing { 4 } else { 0 }
        );
    }
}
#[test]
fn decline_keeps_original_characteristics_and_no_counters() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Quiet Goat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn partial_chains_and_unconditional_keywords_remain_blocked() {
    for bad in [
        ECHO.replace("Creature.IsRemembered", "Card.IsRemembered"),
        ECHO.replace("ReplacedCard", "Self"),
        ECHO.replace("CounterNum$ 2", "CounterNum$ 0"),
        ECHO.replace("Origin$ Command", "Origin$ Graveyard"),
        ECHO.replace("if it's a creature,", "if it's a permanent,"),
        ECHO.replace("AddKeywords$ Changeling", "AddKeywords$ Flying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
