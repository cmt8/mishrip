//! D-1233. Invented scripts. See docs/rules-notes/d1233-land-origins.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LIST: &str = "Ante,Command,Exile,Graveyard,Library";
const WATCH: &str = "Name:Test Trail Beacon\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ LandPlayed | ValidCard$ Land.YouCtrl | Origin$ Ante,Command,Exile,Graveyard,Library | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.\n\
 T:Mode$ LandPlayed | ValidCard$ Land.YouCtrl+YouDontOwn | Origin$ Hand | TriggerZones$ Battlefield | Execute$ Mend | Secondary$ True | TriggerDescription$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromYourHand | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Mend | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Mend:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const MAP: &str = "Name:Test Trail Map\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Land.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\n\
 S:Mode$ Continuous | Affected$ Instant.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const AIR: &str = "Name:Test Trail Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SCOUT: &str = "Name:Test Trail Detour\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | ValidTgts$ Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:Offer:DB$ Effect | StaticAbilities$ Allow | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Allow:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Exile the top card of target opponent's library. Until end of turn, you may play that card.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, MAP, AIR, SCOUT], &[]),
        1233,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Trail Beacon", "Test Trail Map"]);
    sc
}

#[test]
fn only_the_actual_matching_land_play_triggers_once() {
    for from in [Hand, Graveyard] {
        let mut sc = setup(WATCH);
        let land = sc.card(A, from, "Island");
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, "Test Trail Beacon").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("play a land from anywhere other than your hand")
                && text.contains("cast a spell from anywhere other than your hand"),
            "{text}"
        );
        s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: land });
        let triggers = usize::from(from == Graveyard);
        assert_eq!(s.st.stack.len(), triggers);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==src)),
            triggers
        );
        if triggers > 0 {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pass_all();
            saved.pass_all();
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn one_ability_watches_the_origin_of_a_spell_too() {
    let mut sc = setup(WATCH);
    sc.card(A, Hand, "Test Trail Breeze");
    let mut s = Script::new(sc.build());
    s.cast("Test Trail Breeze");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Trail Breeze");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn playing_an_opponents_card_checks_its_owner_independently() {
    for (property, expected) in [("YouDontOwn", true), ("YouOwn", false)] {
        let watch = WATCH
            .replace(LIST, "Graveyard,Library")
            .replace("Origin$ Hand", "Origin$ Exile")
            .replace("YouDontOwn", property);
        let mut sc = setup(&watch);
        sc.card(A, Hand, "Test Trail Detour");
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, "Test Trail Beacon").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            !text.contains("play a land from anywhere other than your hand"),
            "{text}"
        );
        s.cast("Test Trail Detour").target_player(B).pass_all();
        let land = s.find(B, Exile, "Forest").unwrap();
        s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: land });
        assert_eq!(s.st.stack.len(), usize::from(expected));
    }
}

#[test]
fn duplicate_and_unsupported_origins_and_ownership_conflicts_are_rejected() {
    for list in [
        "Ante",
        "Hand,Stack",
        "Graveyard,Graveyard",
        "Library,Battlefield",
        "Exile,",
        "Library,Other",
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(LIST, list)).is_empty(),
            "{list}"
        );
    }
    for invalid in [
        WATCH.replace("YouDontOwn", "YouOwn+YouDontOwn"),
        WATCH.replace("Origin$ Hand", "Origin$ Exile"),
        WATCH.replace(LIST, "Any"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
