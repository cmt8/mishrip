//! D-2445. CR 106.1b, 400.7, 607.2a, 608.2b–d, 609.3–4, 702.8a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    players, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Mirror Clerk";
const CLERK:&str="Name:Trial Mirror Clerk
ManaCost:0
Types:Creature Wizard
PT:1/3
K:Firebending:1
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ First | TriggerDescription$ Text.
SVar:First:DB$ ChangeZone | ValidTgts$ Opponent | Origin$ Battlefield | Destination$ Exile | Mandatory$ True | DefinedPlayer$ Targeted | ChangeType$ Creature.!token | ChangeNum$ 1 | Chooser$ Targeted | Hidden$ True | SubAbility$ Second
SVar:Second:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Chooser$ Targeted | ChangeType$ Card.nonLand | ChangeNum$ 1 | Mandatory$ True | DefinedPlayer$ Targeted | Hidden$ True
S:Mode$ Continuous | AffectedZone$ Exile | EffectZone$ Battlefield | Condition$ PlayerTurn | Affected$ Card.ExiledWithSource | MayPlay$ True | MayPlayIgnoreType$ True | MayPlayWithFlash$ True | Description$ Text.
Oracle:During your turn, you may cast those cards as though they had flash.";
const BIRD: &str =
    "Name:Trial Reed Bird\nManaCost:R\nTypes:Creature Bird\nPT:2/1\nK:Hexproof\nOracle:Text.";
const DRAKE: &str =
    "Name:Trial Reed Drake\nManaCost:G G\nTypes:Creature Drake\nPT:2/3\nOracle:Text.";
const SPELL: &str = "Name:Trial Reeds\nManaCost:C\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Trial Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Trial Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Trial Guard\nManaCost:R\nTypes:Creature Warrior\nPT:2/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Trial Sands\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";

fn scene(mana: usize) -> Scenario {
    assert_eq!(forge_test_blockers(CLERK), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CLERK, BIRD, DRAKE, SPELL, BREAK, TAKE, MODAL], &[]),
        2445,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc
}
fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Player(B)
        }]
    );
    s.target_player(B);
    s
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::CastSpell { card: id })
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseCards));
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    s.pick("exile", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn opponent_chooses_from_live_public_pools_and_both_links_survive_restore() {
    let mut sc = scene(2);
    let bird = sc.card(A, Battlefield, "Trial Reed Bird");
    sc.st.objects.get_mut(&bird).unwrap().controller = B;
    let other = sc.card(B, Battlefield, "Trial Reed Drake");
    let token = sc.card(B, Battlefield, "Trial Reed Bird");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(B, Battlefield, "Forest");
    let spell = sc.card(B, Graveyard, "Trial Reeds");
    let spare = sc.card(B, Graveyard, "Trial Snap");
    sc.card(B, Graveyard, "Swamp");
    sc.card(A, Graveyard, "Trial Borrow");
    let unrelated = sc.card(B, Exile, "Trial Reed Drake");
    let mut s = enter(sc);
    s.pass_all();
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: bird },
            OptionDesc::Card { card: other }
        ]
    );
    choose(&mut s, bird);
    let exile = s.find(A, Exile, "Trial Reed Bird").unwrap();
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: spell },
            OptionDesc::Card { card: spare }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, spell);
        let sorcery = g.find(B, Exile, "Trial Reeds").unwrap();
        assert!(offered(g, exile) && offered(g, sorcery) && !offered(g, unrelated));
        assert!(!players::may_play_from(&g.st, B, sorcery));
        let source = g.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(g.st.card_def(source)).join(" ").to_lowercase();
        for phrase in [
            "target opponent",
            "nontoken",
            "nonland",
            "during your turn",
            "flash",
            "any type",
        ] {
            assert!(words.contains(phrase), "{words}");
        }
        g.cast("Trial Reed Bird").pay();
        assert!(offered(g, sorcery), "sorcery at instant timing");
        g.cast("Trial Reeds").pay().pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.find(A, Battlefield, "Trial Reed Bird").is_some());
        assert!(g.find(B, Graveyard, "Trial Reeds").is_some());
        assert!(!g.can_cast("Trial Reeds"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn missing_one_choice_does_not_cancel_the_other_or_make_it_free() {
    for creature in [false, true] {
        let mut sc = scene(0);
        let (zone, name) = if creature {
            (Battlefield, "Trial Reed Bird")
        } else {
            (Graveyard, "Trial Reeds")
        };
        sc.card(B, zone, name);
        let mut s = enter(sc);
        s.pass_all();
        let card = s.find(B, Exile, name).unwrap();
        assert!(players::may_play_from(&s.st, A, card));
        assert!(!offered(&s, card));
        assert_eq!(s.st.zones.exile.len(), 1);
    }
}

#[test]
fn an_identical_permanent_cannot_use_the_departed_sources_links() {
    for early in [true, false] {
        let mut sc = scene(2);
        sc.card(B, Battlefield, "Trial Reed Drake");
        sc.card(A, Hand, "Trial Snap");
        let duplicate = sc.card(A, Battlefield, NAME);
        let mut s = enter(sc);
        let source =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| id != duplicate && s.name(id) == NAME)
                .unwrap();
        if !early {
            s.pass_all();
            assert!(s.can_cast("Trial Reed Drake"));
        }
        s.cast("Trial Snap").target_object(source).pass_all();
        if early {
            s.pass_all();
        }
        assert!(s.find(B, Exile, "Trial Reed Drake").is_some());
        assert_eq!(s.find(A, Battlefield, NAME), Some(duplicate));
        assert!(!s.can_cast("Trial Reed Drake"));
    }
}

#[test]
fn the_controller_and_turn_are_rechecked_and_no_land_face_is_playable() {
    let mut sc = scene(1);
    sc.card(B, Battlefield, "Trial Guard");
    sc.card(B, Battlefield, "Swamp");
    sc.card(B, Hand, "Trial Borrow");
    let mut s = enter(sc);
    s.pass_all();
    let card = s.find(B, Exile, "Trial Guard").unwrap();
    assert!(offered(&s, card));
    assert!(!players::may_play_face_from(&s.st, A, card, 1));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    s.pass().cast("Trial Borrow").target(NAME).pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(controller_of(&s.st, source), B);
    for p in [A, B] {
        assert!(!players::may_play_from(&s.st, p, card));
    }
    for _ in 0..20 {
        if s.st.turn.active == B && s.who() == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(offered(&s, card));
    assert!(!players::may_play_from(&s.st, A, card));
    assert!(!players::may_play_face_from(&s.st, B, card, 1));
}
#[test]
fn reject_changed_choosers_quantities_and_one_sided_permissions() {
    for bad in [
        CLERK.replace("Opponent", "Player"),
        CLERK.replacen("Chooser$ Targeted", "Chooser$ You", 1),
        CLERK.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        CLERK.replace("Card.nonLand", "Card"),
        CLERK.replace("Condition$ PlayerTurn", "Condition$ NotPlayerTurn"),
        CLERK.replace("MayPlayWithFlash$ True", "MayPlayWithFlash$ False"),
        CLERK.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreColor$ True"),
        CLERK.replace("Mandatory$ True", "Mandatory$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
