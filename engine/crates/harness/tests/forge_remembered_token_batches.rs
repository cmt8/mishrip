//! D-2325. CR 111.2, 614.6, 704.4. See docs/rules-notes/d2325-remembered-token-batches.md.
use card_model::{CounterKind, Keyword, describe::rules_text_in};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grove Bell";
const BELL:&str="Name:Test Grove Bell
ManaCost:2 G
Types:Enchantment
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Reach | Description$ Text.
A:AB$ Token | Cost$ Sac<1/CARDNAME> | TokenAmount$ 3 | TokenScript$ test_grove_owl | TokenPower$ X | TokenToughness$ X | RememberTokens$ True | TokenTapped$ True | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ PutCounter | Defined$ Remembered | CounterType$ Reach | CounterNum$ 1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$LifeYouGainedThisTurn
Oracle:Text.";
const OWL: &str =
    "Name:Test Grove Owl\nManaCost:no cost\nColors:green\nTypes:Creature Bird\nPT:*/*\nOracle:";
const FROG: &str = "Name:Test Grove Frog\nManaCost:G\nTypes:Creature Frog\nPT:1/1\nOracle:";
const GAIN: &str = "Name:Test Grove Sun\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Grove Shade\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Grove Brood\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn scene(bell: &str, owl: &str, double: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[bell, FROG, GAIN, LOSE, DOUBLE],
            &[("test_grove_owl", owl)],
        ),
        2325,
    );
    sc.turn(A, Step::PostcombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    if double {
        sc.card(A, Battlefield, "Test Grove Brood");
    }
    sc.cards(A, Hand, &["Test Grove Sun", "Test Grove Shade"]);
    let frog = sc.card(A, Battlefield, "Test Grove Frog");
    (Script::new(sc.build()), frog)
}
fn check(g: &Script, frog: ObjectId, count: usize, size: i32) {
    let reach = CounterKind::of_keyword(Keyword::Reach).unwrap();
    assert!(!chars(&g.st, frog).has(Keyword::Reach));
    let group: Vec<_> =
        g.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| g.st.object(id).is_token)
            .collect();
    assert_eq!(group.len(), count);
    for id in group {
        let c = chars(&g.st, id);
        assert_eq!((c.power, c.toughness), (Some(size), Some(size)));
        assert!(g.st.object(id).tapped && c.has(Keyword::Reach));
        assert_eq!(g.st.object(id).counters_of(reach), 1);
    }
}
#[test]
fn all_resulting_tokens_get_counters_and_keep_the_size_determined_at_resolution() {
    for double in [false, true] {
        let (mut s, frog) = scene(BELL, OWL, double);
        let id = s.find(A, Battlefield, NAME).unwrap();
        let catalog = &s.st.catalog;
        let text = rules_text_in(s.st.card_def(id), &|key| {
            catalog.find(key).map(|id| catalog.get(id))
        })
        .join(" ");
        assert!(
            text.contains("X/X") && text.contains("reach counter"),
            "{text}"
        );
        assert!(chars(&s.st, frog).has(Keyword::Reach));
        s.activate(NAME);
        assert!(!chars(&s.st, frog).has(Keyword::Reach));
        // Both life changes resolve in response to activation.
        s.cast("Test Grove Sun")
            .pass_all()
            .cast("Test Grove Shade")
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            check(g, frog, if double { 6 } else { 3 }, 3);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn zero_toughness_tokens_get_the_counters_before_dying() {
    let (mut g, _) = scene(BELL, OWL, false);
    g.activate(NAME).pass_all();
    let reach = CounterKind::of_keyword(Keyword::Reach).unwrap();
    let created: Vec<_> = g
        .events
        .iter()
        .filter_map(|e| {
            if let Event::TokenCreated { object, .. } = e {
                Some(object)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(created.len(), 3);
    for id in created {
        assert!(g.events.iter().any(
            |e| matches!(e, Event::CountersPut{object,kind,n:1} if object==id && *kind==reach)
        ));
        assert!(!g.st.objects.contains_key(id));
    }
}
#[test]
fn fixed_size_tapped_tokens_follow_the_same_path() {
    // Outside combat an attacking instruction still creates the tokens.
    for attacking in ["", "TokenAttacking$ True | "] {
        let (mut s, frog) = scene(
            &BELL.replace("TokenPower$ X | TokenToughness$ X | ", attacking),
            &OWL.replace("*/*", "2/2"),
            false,
        );
        s.activate(NAME).pass_all();
        check(&s, frog, 3, 2);
    }
}
