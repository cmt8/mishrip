//! D-1572. See docs/rules-notes/d1572-mana-after-cleanup.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, mana::ManaType, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Pocket Sun";
const SUN: &str = "Name:Test Pocket Sun\nManaCost:0\nTypes:Sorcery\nK:Flashback:0\n\
A:SP$ Dig | DestinationZone$ Exile | DigNum$ 2 | ChangeNum$ All | RememberChanged$ True | SubAbility$ Allow | SpellDescription$ Text.\n\
SVar:Allow:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Open | SubAbility$ Clear | ForgetOnMoved$ Exile\n\
SVar:Open:Mode$ Continuous | MayPlay$ True | Affected$ Card.nonLand+IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Pay\n\
SVar:Pay:DB$ Mana | Produced$ Any | Amount$ 3 | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromYourHand | ConditionCompare$ EQ1\nOracle:Text.";
const FISH: &str = "Name:Test Pocket Fish\nManaCost:U U\nTypes:Creature Fish\nPT:1/1\nOracle:";
const FREE: &str = "Name:Test Pocket Feather\nManaCost:0\nTypes:Artifact\nOracle:";
const COPY: &str = "Name:Test Pocket Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SUN, FISH, FREE, COPY], &[]),
        1572,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
#[test]
fn a_single_color_choice_can_fund_the_spell_but_does_not_permit_a_land() {
    let mut sc = scene();
    let source = sc.card(A, Hand, SOURCE);
    sc.cards(A, Library, &["Test Pocket Fish", "Forest"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("from your hand") && text.contains("any one color"),
        "{text}"
    );
    s.cast(SOURCE).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    assert_eq!(s.options().len(), 5);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("blue", |_, o| {
            matches!(
                o,
                OptionDesc::Mana {
                    mana: ManaType::Blue
                }
            )
        });
        assert_eq!(g.st.player(A).mana_pool.amounts[ManaType::Blue.index()], 3);
        assert!(g.find(A, Exile, "Forest").is_some());
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        g.cast("Test Pocket Fish").pay().pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[ManaType::Blue.index()], 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn flashback_and_spell_copies_offer_the_cards_but_do_not_add_mana() {
    for copy in [false, true] {
        let mut sc = scene();
        sc.card(A, if copy { Hand } else { Graveyard }, SOURCE);
        sc.card(A, Hand, "Test Pocket Echo");
        sc.cards(A, Library, &["Test Pocket Feather"; 4]);
        let mut s = Script::new(sc.build());
        if copy {
            s.cast(SOURCE)
                .cast("Test Pocket Echo")
                .target(SOURCE)
                .pass_all()
                .pass_all();
        } else {
            s.cast_with(SOURCE).pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        assert_eq!(
            s.st.zones
                .exile
                .iter()
                .filter(|&&id| s.name(id) == "Test Pocket Feather")
                .count(),
            2
        );
        if copy {
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseColor);
            s.pick("green", |_, o| {
                matches!(
                    o,
                    OptionDesc::Mana {
                        mana: ManaType::Green
                    }
                )
            });
        }
        assert_eq!(s.options().iter().filter(|o|matches!(o,OptionDesc::CastSpell{card} if s.name(*card)=="Test Pocket Feather")).count(),if copy{4}else{2});
    }
}
#[test]
fn later_readers_and_variable_amounts_are_not_independent() {
    for bad in [SUN.replace("Amount$ 3","Amount$ X\nSVar:X:Count$RememberedSize"),SUN.replace("Defined$ Self","Defined$ Remembered"), SUN.replace("Amount$ 3","Amount$ 0"), SUN.replace("Compare$ EQ1","Compare$ EQ1 | SubAbility$ Read\nSVar:Read:DB$ Draw | NumCards$ X\nSVar:X:Count$RememberedSize")]{
 assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
 }
}
