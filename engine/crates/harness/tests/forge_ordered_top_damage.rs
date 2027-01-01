//! D-2728. CR 608.2b,f, 400.7, 401.5, 120.8 and 514.2.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view,
    stack::Target::{self, Object, Player},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Falling Motes";
const SCRIPT:&str="Name:Test Falling Motes
ManaCost:0
Types:Sorcery
A:SP$ RepeatEach | ValidTgts$ Any | TargetMin$ 0 | TargetMax$ Many | RepeatSubAbility$ Take | RepeatTargeted$ True | SubAbility$ Permit | SpellDescription$ Text.
SVar:Take:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | ImprintRevealed$ True | Reveal$ True | SubAbility$ Hit
SVar:Hit:DB$ DealDamage | Defined$ Remembered | NumDmg$ MV | SubAbility$ End
SVar:End:DB$ Cleanup | ClearImprinted$ True
SVar:Permit:DB$ Effect | StaticAbilities$ Rule | Duration$ UntilTheEndOfYourNextTurn | RememberObjects$ ValidExile Card.ExiledWithSource | ForgetOnMoved$ Exile
SVar:Rule:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.
SVar:Many:SVar$Seats/Plus.Things
SVar:Seats:PlayerCountPlayers$Amount
SVar:Things:Count$Valid Creature,Planeswalker
SVar:MV:Imprinted$CardManaCost
Oracle:Pick target creatures, planeswalkers, and/or players.";
const FOX: &str = "Name:Test Mote Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/5\nOracle:Text.";
const OWL: &str = "Name:Test Mote Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/5\nOracle:Text.";
const GUARD: &str = "Name:Test Mote Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Sweep\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OPEN: &str = "Name:Test Public Index\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Card.TopLibrary | AffectedZone$ Library | MayLookAt$ Player | Description$ Text.\nOracle:Text.";
const BATTLE: &str = "Name:Test Mote Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Mote Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(SCRIPT), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCRIPT, FOX, OWL, GUARD, KILL, OPEN, BATTLE], &[]),
        2728,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, NAME);
    sc.library(B, "Forest", 6);
    sc.library(C, "Forest", 6);
    sc
}
fn announce(s: &mut Script, selected: &[Target]) {
    let indices = selected
        .iter()
        .map(|&target| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Target { target })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(indices)).pay();
}
#[test]
fn no_targets_or_empty_library() {
    for targets in [vec![], vec![Player(C), Player(A), Player(B)]] {
        let mut sc = scene();
        if targets.is_empty() {
            sc.card(A, Library, "Test Mote Fox");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        announce(&mut s, &targets);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.player(A).life, 40);
    }
}

fn check_group(s: &Script, expected: &[Target]) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::NextDamageTarget));
    assert_eq!(s.options().len(), expected.len());
    assert!(
        expected
            .iter()
            .all(|&target| s.options().contains(&OptionDesc::Target { target }))
    );
}
#[test]
fn finish_one_players_group_before_the_next_and_reveal_each_new_top() {
    for reveal in [false, true] {
        let mut sc = scene();
        if reveal {
            sc.card(A, Battlefield, "Test Public Index");
        }
        let fox = sc.card(A, Battlefield, "Test Mote Fox");
        let guard = sc.card(A, Battlefield, "Test Mote Guard");
        sc.counters(guard, CounterKind::LOYALTY, 6);
        let owl = sc.card(B, Battlefield, "Test Mote Owl");
        let deck = sc.cards(
            A,
            Library,
            &[
                "Test Mote Fox",
                "Test Mote Owl",
                "Forest",
                "Test Mote Fox",
                "Test Mote Guard",
                "Test Mote Owl",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        announce(
            &mut s,
            &[
                Player(C),
                Player(B),
                Object(owl),
                Object(guard),
                Player(A),
                Object(fox),
            ],
        );
        s.pass_all();
        check_group(&s, &[Object(guard), Player(A), Object(fox)]);
        for (i, id) in [(0, deck[5]), (1, deck[4])] {
            if i == 1 {
                s.target_object(fox);
            }
            assert_eq!(s.st.object(fox).damage_marked, i * 2);
            for p in [A, B, C] {
                assert_eq!(
                    player_view(&s.st, p).players[0]
                        .library_top
                        .as_ref()
                        .map(|o| o.id),
                    reveal.then_some(id)
                );
            }
        }
        check_group(&s, &[Object(guard), Player(A)]);
        let hash = s.st.state_hash();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(hash, s.st.state_hash());
        s.target_player(A);
        assert_eq!(s.st.player(A).life, 37);
        assert_eq!(s.st.object(guard).counters_of(CounterKind::LOYALTY), 5);
        check_group(&s, &[Player(B), Object(owl)]);
        s.target_player(B);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.object(owl).damage_marked, 2);
        assert_eq!(s.st.player(C).life, 39);
        assert_eq!(s.st.zones.exile.len(), 6);
        assert!(!s.can_cast("Test Mote Fox"));
        assert!(s.has(|s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Forest")));
        s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        assert!(s.can_cast("Test Mote Fox"));
        assert!(!s.can_cast("Test Mote Owl"));
        s.cast("Test Mote Fox").pay().pass_all();
        assert_eq!(s.st.zones.exile.len(), 4);
    }
}
#[test]
fn illegal_targets_use_no_cards_and_a_battle_is_not_a_target() {
    for other in [false, true] {
        let mut sc = scene();
        let siege = sc.card(B, Battlefield, "Test Mote Siege");
        sc.counters(siege, CounterKind::DEFENSE, 5);
        let fox = sc.card(B, Battlefield, "Test Mote Fox");
        sc.card(B, Hand, "Test Sweep");
        sc.cards(A, Library, &["Test Mote Fox", "Test Mote Owl"]);
        let mut s = Script::new(sc.build());
        s.pick("protector", |_, o| *o == OptionDesc::Player { player: C });
        s.cast(NAME);
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Object(siege)
        }));
        let mut targets = vec![Object(fox)];
        if other {
            targets.push(Player(C));
        }
        announce(&mut s, &targets);
        s.pass()
            .cast("Test Sweep")
            .target_object(fox)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.exile.len(), usize::from(other));
        assert_eq!(s.st.player(C).life, if other { 38 } else { 40 });
    }
}
#[test]
fn permission_through_next_turn_only_and_no_unrelated_exiles() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Exile, "Test Mote Owl");
    sc.library(A, "Forest", 8);
    sc.card(A, Library, "Test Mote Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    announce(&mut s, &[Player(B), Player(C)]);
    s.pass_all();
    assert!(s.can_cast("Test Mote Fox"));
    for expect in [true, false] {
        let now = s.st.turn.turn_number;
        for _ in 0..128 {
            if s.st.turn.turn_number != now
                && s.st.turn.active == A
                && s.st.turn.step == Step::PrecombatMain
                && s.kind() == ChoiceKind::Priority
            {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]))
                }
                x => panic!("{x:?}"),
            };
        }
        assert_eq!(s.st.turn.active, A);
        assert_ne!(s.st.turn.turn_number, now);
        assert_eq!(s.can_cast("Test Mote Fox"), expect);
        assert!(!s.can_cast("Test Mote Owl"));
    }
}
#[test]
fn reject_wider_targets_and_unlinked_payoffs() {
    for (from, to) in [
        (
            "target creatures, planeswalkers, and/or players",
            "any target",
        ),
        ("Imprinted$CardManaCost", "Count$Valid Creature"),
        ("Valid Creature,Planeswalker", "Valid Permanent"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("Defined$ Remembered", "Defined$ You"),
        ("UntilTheEndOfYourNextTurn", "EndOfTurn"),
        (
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SCRIPT.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
