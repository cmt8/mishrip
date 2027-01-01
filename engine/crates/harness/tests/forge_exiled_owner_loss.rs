//! D-1229. One random card per opposing graveyard. Count completed spells.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, step, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Echo Chest";
const CHEST:&str = "Name:Test Echo Chest
ManaCost:4
Types:Artifact
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gather | TriggerDescription$ Text.
SVar:Gather:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Find | SubAbility$ Banish
SVar:Find:DB$ ChooseCard | Defined$ You | ChoiceZone$ Graveyard | Choices$ Card.ControlledBy Remembered | Mandatory$ True | AtRandom$ True | RememberChosen$ True
SVar:Banish:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card.IsRemembered | RememberChanged$ True | SubAbility$ Try
SVar:Try:DB$ Play | Valid$ Card.IsRemembered+nonLand | ValidZone$ Exile | ValidSA$ Spell | Controller$ You | Amount$ All | Optional$ True | WithoutManaCost$ True | ImprintPlayed$ True | SubAbility$ Count
SVar:Count:DB$ RepeatEach | RepeatPlayers$ ImprintedOwner | RepeatSubAbility$ Pay | SubAbility$ Clear
SVar:Pay:DB$ LoseLife | Defined$ Remembered | LifeAmount$ Value
SVar:Value:Count$ValidAll Card.IsImprinted+OwnedBy Remembered$CardManaCost
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True | ClearChosenCard$ True
Oracle:Cast any number of spells at no mana cost. Each player who owns a spell you cast this way loses life.";
const CHEAP: &str = "Name:Test Copper Tune\nManaCost:2 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const MODAL: &str = "Name:Test Bronze Tune\nManaCost:2\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Silver Tune\nManaCost:5 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const COST: &str = "Name:Test Gold Tune\nManaCost:4\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 4 Sac<1/Creature> | LifeAmount$ 4\nOracle:Text.";
const PRIOR: &str = "Name:Test Gravel Tune\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";

fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[CHEST, CHEAP, MODAL, COST, PRIOR], &[]),
        seed,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, NAME);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn resolve(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
}
fn cast(s: &mut Script, name: &str) {
    s.pick(
        "exiled card",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
    );
}
#[test]
fn charge_only_owners_of_completed_spells_at_the_end_of_the_offer() {
    let mut sc = scene(1229);
    sc.card(A, Hand, "Test Gravel Tune");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Graveyard, "Test Copper Tune");
    sc.card(C, Graveyard, "Test Bronze Tune");
    sc.card(D, Graveyard, "Forest");
    let previous = sc.card(C, Exile, "Test Copper Tune");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    for phrase in [
        "at random",
        "each opponent",
        "graveyard",
        "any number of spells",
        "owner loses life",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.cast("Test Gravel Tune").pay().pass_all();
    resolve(&mut s);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 3);
    s.cast_face("Test Silver Tune");
    assert_eq!(s.st.player(C).life, 40);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![99])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        cast(g, "Test Copper Tune");
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.player(A).life, 41);
        assert_eq!(g.st.player(B).life, 37);
        assert_eq!(g.st.player(C).life, 34);
        assert_eq!(g.st.player(D).life, 40);
        assert_eq!(g.find(C, Exile, "Test Copper Tune"), Some(previous));
        assert!(g.find(D, Exile, "Forest").is_some());
        assert!(g.find(A, Graveyard, "Test Gravel Tune").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 44);
        assert!(g.find(B, Graveyard, "Test Copper Tune").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 50);
        assert!(g.find(C, Graveyard, "Test Bronze Tune").is_some());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn stopping_is_legal_before_or_after_one_cast() {
    for one in [false, true] {
        let mut sc = scene(1229);
        sc.card(B, Graveyard, "Test Copper Tune");
        sc.card(C, Graveyard, "Test Bronze Tune");
        sc.card(D, Graveyard, "Test Gold Tune");
        let mut s = Script::new(sc.build());
        resolve(&mut s);
        assert_eq!(s.options().len(), 3);
        if one {
            cast(&mut s, "Test Copper Tune");
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.stack.len(), usize::from(one));
        assert_eq!(s.st.player(B).life, if one { 37 } else { 40 });
        assert_eq!(s.st.player(C).life, 40);
        assert_eq!(s.st.player(D).life, 40);
        assert!(s.find(C, Exile, "Test Bronze Tune").is_some());
        assert!(s.find(D, Exile, "Test Gold Tune").is_some());
    }
}
#[test]
fn sample_one_from_each_nonempty_graveyard_and_reproduce_the_choice() {
    let mut hits = [false; 2];
    for seed in 0..12 {
        let mut sc = scene(seed);
        sc.cards(B, Graveyard, &["Test Bronze Tune", "Test Copper Tune"]);
        sc.card(D, Graveyard, "Test Gold Tune");
        let mut s = Script::new(sc.build());
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.graveyards[B.index()].len(), 1);
            assert_eq!(g.st.zones.exile.len(), 2);
            hits[usize::from(g.find(B, Exile, "Test Bronze Tune").is_some())] = true;
            g.respond(Response::Pick(vec![]));
            assert_eq!(g.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    assert_eq!(hits, [true, true]);
}
#[test]
fn reject_other_players_areas_and_unrelated_spell_counts() {
    for bad in [
        CHEST.replace("AtRandom$ True", "AtRandom$ False"),
        CHEST.replace("ChoiceZone$ Graveyard", "ChoiceZone$ Hand"),
        CHEST.replace("Player.Opponent", "Player"),
        CHEST.replace("Controller$ You", "Controller$ Remembered"),
        CHEST.replace("Amount$ All", "Amount$ 1"),
        CHEST.replace("ImprintedOwner", "ImprintedController"),
        CHEST.replace("CardManaCost", "CardPower"),
        CHEST.replace("cast this way", "cast last turn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
