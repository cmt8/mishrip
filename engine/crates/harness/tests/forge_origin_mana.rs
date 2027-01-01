//! D-1655. Mana restricted to casting spells from specific zones.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, mana::ManaType::Blue, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Copper Guide\nManaCost:2\nTypes:Creature Human\nPT:1/1\n\
 S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Artifact.TopLibrary+YouCtrl+nonLand | AffectedZone$ Library | MayPlay$ True | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Artifact.YouCtrl | AddAbility$ Bank | Description$ Text.\n\
 SVar:Bank:AB$ Mana | Cost$ T | Produced$ U | RestrictValid$ Spell.!wasCastFromYourHand | SpellDescription$ Text.\nOracle:Text.";
const RELIC: &str = "Name:Test Sea Relic\nManaCost:U\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ U | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Deep Well\nManaCost:3\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ Spell.wasCastFromYourGraveyard | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Lost Wind\nManaCost:1\nTypes:Instant\nK:Flashback:1\n\
 A:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const LENS: &str = "Name:Test Cloudy Lens\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Find\n\
 SVar:Find:DB$ Dig | Defined$ Player.Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Permit | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn scene(well: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, RELIC, WIND, LENS, well], &[]),
        1655,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn granted_mana_can_fund_top_card_but_neither_hand_nor_activation() {
    let mut sc = scene(WELL);
    let guide = sc.card(A, Battlefield, "Test Copper Guide");
    let source = sc.card(A, Battlefield, "Test Sea Relic");
    let top = sc.card(A, Library, "Test Sea Relic");
    let hand = sc.card(A, Hand, "Test Sea Relic");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(guide)).join(" ");
    assert!(words.contains("anywhere other than your hand"), "{words}");
    for bank in [false, true] {
        if bank {
            s.tap("Test Sea Relic", Blue);
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
        }
        assert!(s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==top)));
        assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==hand)));
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
        );
    }
    s.cast("Test Sea Relic").pay().pass_all();
    assert!(s.st.player(A).restricted_mana.is_empty());
    assert!(s.find(A, Hand, "Test Sea Relic").is_some());
}

#[test]
fn flashback_and_ordinary_spell_use_the_same_origin_rule() {
    for (filter, grave, exile) in [
        ("Spell.wasCastFromYourGraveyard", true, false),
        ("Spell.wasCastFromExile", false, true),
        (
            "Spell.wasCastFromExile,Spell.wasCastFromYourGraveyard",
            true,
            true,
        ),
        ("Spell.!wasCastFromYourHand", true, true),
    ] {
        let mut sc = scene(&WELL.replace("Spell.wasCastFromYourGraveyard", filter));
        sc.turn(A, Step::PostcombatMain);
        sc.cards(A, Battlefield, &["Test Cloudy Lens", "Test Deep Well"]);
        sc.card(A, Graveyard, "Test Lost Wind");
        sc.card(B, Library, "Test Lost Wind");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert!(s.find(B, Exile, "Test Lost Wind").is_some());
        assert_eq!(s.can_cast_with("Test Lost Wind"), grave);
        assert_eq!(s.can_cast("Test Lost Wind"), exile);
        if exile {
            s.cast("Test Lost Wind").pay().pass_all();
            assert!(s.find(B, Graveyard, "Test Lost Wind").is_some());
        } else {
            s.cast_with("Test Lost Wind").pay().pass_all();
            assert!(s.find(A, Exile, "Test Lost Wind").is_some());
        }
        assert_eq!(s.st.player(A).life, 43);
    }
}

#[test]
fn extra_filters_are_not_dropped() {
    for filter in [
        "Spell.wasCastFromGraveyard+withFlashback",
        "Spell.wasCastFromExile,Card.wasCastFromYourGraveyard",
        "Spell.!wasCastFromYourHand,Spell.wasCastFromExile",
        "Spell.wasCastFromExile+Creature",
    ] {
        let blockers = forge_test_blockers(&WELL.replace("Spell.wasCastFromYourGraveyard", filter));
        assert!(!blockers.is_empty(), "{filter}");
    }
}
