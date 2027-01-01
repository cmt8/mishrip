//! D-348. See docs/rules-notes/d348-matching-sacrifices.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);

const PACT: &str = "Name:Test Barter Shrine\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Start | TriggerDescription$ Text.\n\
 SVar:Start:DB$ Sacrifice | SacValid$ Creature,Artifact | Optional$ True | RememberSacrificed$ True | SubAbility$ Offers\n\
 SVar:Offers:DB$ RepeatEach | ConditionDefined$ Remembered | ConditionPresent$ Card | RepeatPlayers$ Opponent | RepeatSubAbility$ TheirOffer | SubAbility$ End\n\
 SVar:TheirOffer:DB$ Sacrifice | Optional$ True | Defined$ Player.IsRemembered | RememberSacrificed$ True | SacValid$ Permanent.sharesCardTypeWith RememberedCard | SubAbility$ Penalty\n\
 SVar:Penalty:DB$ LoseLife | LifeAmount$ 3 | Defined$ Player.IsRemembered | ConditionCheckSVar$ Answer | ConditionSVarCompare$ EQ0 | SubAbility$ Reward\n\
 SVar:Reward:DB$ Draw | Defined$ You | NumCards$ 2 | ConditionCheckSVar$ Answer | ConditionSVarCompare$ EQ0\n\
 SVar:Answer:Remembered$Valid Card.RememberedPlayerCtrl\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FOX: &str = "Name:Test Plain Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const GEM: &str = "Name:Test Plain Gem\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const ROBOT: &str =
    "Name:Test Clockwork Fox\nManaCost:3\nTypes:Artifact Creature Fox\nPT:2/2\nOracle:Text.";
const MIST: &str = "Name:Test Dark Fog\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Artifact | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const METAL: &str = "Name:Test Alloy\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Artifact | Description$ Text.\nOracle:Text.";
const LEASH: &str = "Name:Test Stolen Bond\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | GainControl$ You | Description$ Text.\nOracle:Text.";

fn setup(shrine: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[shrine, FOX, GEM, ROBOT, MIST, METAL, LEASH], &[]),
        348,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Barter Shrine");
    sc
}

fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s
}
fn choose(s: &mut Script, p: PlayerId, card: ObjectId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, p));
    s.pick("offer", |_, o| *o == OptionDesc::Card { card });
}
fn hand(s: &Script) -> usize {
    s.st.zones.list(Hand, A).len()
}

#[test]
fn no_offer_means_no_consequences() {
    for offered in [false, true] {
        let mut sc = setup(PACT);
        sc.card(B, Battlefield, "Test Plain Fox");
        if offered {
            sc.card(A, Battlefield, "Test Plain Fox");
        }
        let mut s = begin(sc);
        if offered {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        assert_eq!(hand(&s), 0);
        for p in [A, B, C, D] {
            assert_eq!(s.st.player(p).life, 40);
        }
    }
}

#[test]
fn one_type_is_enough_and_actual_sacrifices_are_counted_together() {
    let mut sc = setup(PACT);
    let first = sc.card(A, Battlefield, "Test Clockwork Fox");
    let gem = sc.card(B, Battlefield, "Test Plain Gem");
    let fox = sc.card(C, Battlefield, "Test Plain Fox");
    sc.card(D, Battlefield, "Test Dark Fog");
    let mut s = begin(sc);
    let source = s.find(A, Battlefield, "Test Barter Shrine").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("a creature or an artifact")
            && words.contains("loses 3 life and you draw two cards"),
        "{words}"
    );
    choose(&mut s, A, first);
    assert!(s.find(A, Exile, "Test Clockwork Fox").is_some());
    choose(&mut s, B, gem);
    assert!(s.st.objects.contains_key(&gem));
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        [(B, vec![gem])]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        choose(g, C, fox);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(hand(g), 2);
        for p in [A, B, C] {
            assert_eq!(g.st.player(p).life, 40);
        }
        assert_eq!(g.st.player(D).life, 37);
        assert!(g.find(B, Exile, "Test Plain Gem").is_some());
        assert!(g.find(C, Graveyard, "Test Plain Fox").is_some());
    }
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_match_cannot_expand_the_original_types() {
    let mut sc = setup(PACT);
    let first = sc.card(A, Battlefield, "Test Plain Fox");
    let robot = sc.card(B, Battlefield, "Test Clockwork Fox");
    sc.card(C, Battlefield, "Test Plain Gem");
    sc.card(D, Battlefield, "Test Plain Fox");
    let mut s = begin(sc);
    choose(&mut s, A, first);
    choose(&mut s, B, robot);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, D));
    s.respond(Response::Pick(vec![]));
    assert_eq!(hand(&s), 4);
    assert_eq!(s.st.player(B).life, 40);
    for p in [C, D] {
        assert_eq!(s.st.player(p).life, 37);
    }
    let last_loss = s
        .events
        .iter()
        .rposition(|e| matches!(e, Event::LifeChanged { .. }))
        .unwrap();
    let draw = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Drew { .. }))
        .unwrap();
    assert!(last_loss < draw);
}

#[test]
fn card_types_and_controllers_use_the_last_battlefield_view() {
    let mut sc = setup(PACT);
    sc.card(A, Battlefield, "Test Alloy");
    let first = sc.card(A, Battlefield, "Test Plain Fox");
    let gem = sc.card(B, Battlefield, "Test Plain Gem");
    let stolen = sc.card(D, Battlefield, "Test Plain Fox");
    let aura = sc.card(C, Battlefield, "Test Stolen Bond");
    sc.attach(aura, stolen);
    let mut s = begin(sc);
    choose(&mut s, A, first);
    choose(&mut s, B, gem);
    choose(&mut s, C, stolen);
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(s.st.player(D).life, 37);
    assert_eq!(hand(&s), 2);
    assert!(s.find(D, Graveyard, "Test Plain Fox").is_some());
}

#[test]
fn mismatched_memory_and_unread_fields_stay_blocked() {
    for (before, after) in [
        ("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        ("Player.IsRemembered", "Opponent"),
        ("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        ("RememberedPlayerCtrl", "RememberedPlayerOwn"),
        ("Optional$ True", "Optional$ False"),
        ("NumCards$ 2", "NumCards$ X"),
        ("sharesCardTypeWith", "sharesCreatureTypeWith"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("ConditionSVarCompare$ EQ0", "ConditionSVarCompare$ GT0"),
        ("LifeAmount$ 3", "LifeAmount$ 3 | UnlessCost$ 1"),
        ("Creature,Artifact", "Creature,Instant"),
    ] {
        let card = PACT.replace(before, after);
        assert!(!forge_test_blockers(&card).is_empty(), "{after}");
    }
}
