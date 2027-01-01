//! D-1736. Public departures and private per-owner library positions.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SWEEP: &str = "Name:Test Quiet Current\nManaCost:2\nTypes:Sorcery\nK:Miracle:1\n\
A:SP$ ChangeZoneAll | Origin$ Battlefield | ChangeType$ Creature | Destination$ Library | LibraryPosition$ -1 | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test River Post\nManaCost:0\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Quiet Current";
const FOX: &str = "Test Mist Fox";
const ELK: &str = "Test Mist Elk";
const OWL: &str = "Test Mist Owl";
const RAT: &str = "Test Mist Rat";
fn scene(top: bool) -> Scenario {
    let names = [FOX, ELK, OWL, RAT];
    let critters = names.map(|name| {
        format!(
            "Name:{name}\nManaCost:3\nTypes:Legendary Creature Beast\nPT:2/2\n{}Oracle:Text.",
            if name == OWL { "K:Mutate:1\n" } else { "" }
        )
    });
    let sweep = SWEEP.replace(
        "Position$ -1",
        if top { "Position$ 0" } else { "Position$ -1" },
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &sweep,
                DRAW,
                &critters[0],
                &critters[1],
                &critters[2],
                &critters[3],
            ],
            &[],
        ),
        1736,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc
}
fn order(s: &mut Script, p: PlayerId, names: &[&str]) {
    assert_eq!(s.who(), p);
    assert_eq!(s.options().len(), names.len());
    let ids: Vec<_> = names
        .iter()
        .map(|name| s.find(p, Library, name).unwrap())
        .collect();
    let indices = ids
        .iter()
        .map(|&card| {
            s.options()
                .iter()
                .position(|opt| *opt == OptionDesc::Card { card })
                .unwrap()
        })
        .collect();
    s.respond(Response::Order(indices));
}

#[test]
fn opposite_controllers_do_not_change_who_orders_each_end_privately() {
    for top in [false, true] {
        let mut sc = scene(top);
        let borrowed = sc.card(B, Battlefield, RAT);
        sc.st.objects.get_mut(&borrowed).unwrap().controller = A;
        sc.cards(A, Battlefield, &[FOX, ELK]);
        sc.card(B, Battlefield, OWL);
        let spell = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("all creatures") && text.contains("owners' libraries"),
            "{text}"
        );
        s.cast(NAME).pay().pass_all();
        let kind = if top {
            ChoiceKind::OrderAtDepth
        } else {
            ChoiceKind::OrderBottom
        };
        assert_eq!(s.kind(), kind);
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.st.zones.battlefield.len(), 2);
        let state = s.st;
        let run = |pick: [&str; 2]| {
            let mut g = Script::new(load_json(&save_json(&state)).unwrap());
            order(&mut g, A, &pick);
            assert_eq!(g.kind(), kind);
            assert!(player_view(&g.st, A).decision.is_none());
            order(&mut g, B, &[OWL, RAT]);
            assert!(g.st.stack.is_empty());
            for (p, names) in [(A, pick), (B, [OWL, RAT])] {
                let lib = &g.st.zones.libraries[p.index()];
                assert_eq!(lib.len(), 8);
                let from = if top { 7 } else { 1 };
                for (i, name) in names.into_iter().enumerate() {
                    assert_eq!(Some(lib[from - i]), g.find(p, Library, name));
                }
            }
            EventView::new(&state, Seat::Spectator).redact(&g.events)
        };
        assert_eq!(run([FOX, ELK]), run([ELK, FOX]));
    }
}

#[test]
fn miracle_sweep_excludes_redirected_commander_and_disappearing_token() {
    let mut sc = scene(false);
    sc.commander(B, Battlefield, FOX);
    sc.card(B, Battlefield, ELK);
    let token = sc.card(B, Battlefield, RAT);
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(A, Library, NAME);
    sc.card(A, Hand, "Test River Post");
    let mut s = Script::new(sc.build());
    s.cast("Test River Post").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
    s.pick("show", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    s.pick("redirect", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Command, FOX).is_some());
    assert!(s.find(B, Library, RAT).is_none());
    assert_eq!(
        Some(s.st.zones.libraries[B.index()][0]),
        s.find(B, Library, ELK)
    );
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn a_separate_creature_can_go_between_two_mutated_components() {
    let mut sc = scene(false);
    sc.card(A, Battlefield, "Forest");
    let fox = sc.card(A, Battlefield, FOX);
    sc.card(A, Battlefield, ELK);
    sc.cards(A, Hand, &[OWL, NAME]);
    let mut s = Script::new(sc.build());
    s.cast_with(OWL)
        .target_object(fox)
        .pay()
        .pass_all()
        .pick("below", |_, o| *o == OptionDesc::Mutate { above: false });
    s.cast(NAME).pay().pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::OrderMeld { zone: Library, .. }
    ));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    order(&mut s, A, &[OWL, ELK, FOX]);
    for (i, name) in [FOX, ELK, OWL].into_iter().enumerate() {
        assert_eq!(
            Some(s.st.zones.libraries[A.index()][i]),
            s.find(A, Library, name)
        );
    }
}

#[test]
fn shuffle_random_or_unknown_positions_are_separate_semantics() {
    for bad in [
        "Shuffle$ True",
        "LibraryPosition$ -2",
        "LibraryPosition$ -1 | RandomOrder$ True",
    ] {
        let changed = SWEEP.replace("LibraryPosition$ -1", bad);
        assert!(!forge_test_blockers(&changed).is_empty(), "{bad}");
    }
}
