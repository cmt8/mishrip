//! D-964. See docs/rules-notes/d964-excluded-nonland.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Sunrise Market";
const SOURCE: &str = "Name:Test Sunrise Market\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Sort | TriggerDescription$ Text.\n\
 SVar:Sort:DB$ DigUntil | Defined$ Player | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Judge\n\
 SVar:Judge:DB$ ChoosePlayer | Defined$ You | Choices$ Opponent | ChoiceTitle$ Pick a judge | SubAbility$ Exclude\n\
 SVar:Exclude:DB$ ChooseCard | Defined$ ChosenPlayer | Amount$ 1 | Mandatory$ True | Choices$ Card.IsRemembered+nonLand | ChoiceZone$ Exile | ChoiceTitle$ Pick an exclusion | SubAbility$ Bid\n\
 SVar:Bid:DB$ Play | Defined$ Remembered.!ChosenCard | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ 2 | SubAbility$ Close\n\
 SVar:Close:DB$ Cleanup | ClearRemembered$ True\nOracle:You may cast spells from among the other cards exiled this way.";
const CAT: &str = "Test Morning Cat";
const SPELL: &str = "Test Morning Brew";
const STOP: &str = "Test Morning Bell";
const GATE: &str = "Test Market Gate";
const CAT_DEF: &str = "Name:Test Morning Cat\nManaCost:7 W\nTypes:Creature Cat\nPT:4/4\nOracle:";
const BREW: &str = "Name:Test Morning Brew\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Morning Bell\nManaCost:3 U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Market Gate\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Gate Light\nManaCost:2 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Market Map\nManaCost:1 U\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Market Song\nManaCost:5 R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
fn setup(players: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SOURCE, CAT_DEF, BREW, BELL, LAND, BOTH], &[]),
        964,
    );
    sc.card(A, Battlefield, NAME);
    sc.turn(PlayerId(players - 1), Step::End);
    sc
}
fn upkeep(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    s
}
fn choose(s: &mut Script, name: &str) {
    s.pick(
        name,
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
    );
}

#[test]
fn cr_608_2d_an_opponent_excludes_one_nonland_then_the_controller_can_cast_only_two() {
    let mut sc = setup(4);
    sc.cards(A, Library, &["Island", CAT, "Forest"]);
    sc.card(B, Library, SPELL);
    sc.card(C, Library, "Test Market Map");
    sc.cards(D, Library, &[STOP, GATE]);
    sc.card(C, Exile, CAT);
    let mut s = upkeep(sc);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("An opponent chooses a nonland") && text.contains("up to two spells"),
        "{text}"
    );
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 3);
    s.pick("judge", |_, o| *o == OptionDesc::Player { player: C });
    assert_eq!(s.kind(), ChoiceKind::ExcludeFromCast);
    let view = player_view(&s.st, C);
    assert!(decision_prompt(&view, s.decision()).contains("exclude"));
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.who(), C);
    assert_eq!(s.options().len(), 4);
    // A counter isn't castable yet, but can still be excluded.
    assert!(s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==STOP)));
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        choose(g, "Test Market Map");
        assert_eq!(g.who(), A);
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(g.options().len(), 3); // Cat, Brew and Gate's spell face.
        assert!(!g.has(|x,o|matches!(o,OptionDesc::CastFace{card,..}|OptionDesc::Card{card} if x.name(*card)=="Test Market Map")));
        choose(g, SPELL);
        choose(g, STOP);
        g.target(SPELL);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 2);
        assert!(g.find(A, Exile, CAT).is_some());
        assert!(g.find(A, Library, "Island").is_some());
        assert!(g.find(C, Exile, "Test Market Map").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 40);
        assert!(g.find(B, Graveyard, SPELL).is_some());
        assert!(g.find(D, Graveyard, STOP).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_712_8c_skipped_land_can_supply_a_spell_face_even_when_the_only_nonland_is_excluded() {
    let mut sc = setup(2);
    sc.card(A, Library, GATE);
    sc.card(B, Library, CAT);
    let mut s = upkeep(sc);
    assert_eq!(s.options().len(), 1);
    s.pick("cast the back", |_, o| {
        matches!(o, OptionDesc::CastFace { face: 1, .. })
    });
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(B, Exile, CAT).is_some());
}

#[test]
fn cr_608_2g_decline_after_an_opponent_excludes_one_of_two_identical_cards() {
    let mut sc = setup(2);
    sc.card(A, Library, CAT);
    sc.card(B, Library, CAT);
    let mut s = upkeep(sc);
    assert_eq!(s.who(), B);
    let own = s.find(B, Exile, CAT).unwrap();
    s.pick("their copy", |_, o| *o == OptionDesc::Card { card: own });
    assert_eq!(
        s.options(),
        [OptionDesc::Card {
            card: s.find(A, Exile, CAT).unwrap()
        }]
    );
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast(CAT) && !s.can_cast_with(CAT));
}

#[test]
fn cr_608_2f_empty_libraries_or_only_lands_leave_no_required_choice() {
    let mut sc = setup(2);
    sc.library(B, "Forest", 2);
    let s = upkeep(sc);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Exile, B).len(), 2);
}

#[test]
fn block_inexact_exclusion_choices_and_cast_permissions() {
    for bad in [
        SOURCE.replace("Choices$ Opponent", "Choices$ Player"),
        SOURCE.replace("Defined$ ChosenPlayer", "Defined$ You"),
        SOURCE.replace("Mandatory$ True", "Mandatory$ False"),
        SOURCE.replace("ChoiceZone$ Exile", "ChoiceZone$ Hand"),
        SOURCE.replace("Card.IsRemembered+nonLand", "Card.IsRemembered"),
        SOURCE.replace("Remembered.!ChosenCard", "Remembered"),
        SOURCE.replace("Amount$ 2", "Amount$ 0"),
        SOURCE.replace("Amount$ 2", "Amount$ X"),
        SOURCE.replace("Optional$ True", "Optional$ False"),
        SOURCE.replace("other cards", "other nonland cards"),
        SOURCE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
